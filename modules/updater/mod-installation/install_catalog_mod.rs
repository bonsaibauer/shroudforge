use crate::download_mod_package::download_catalog_version_into;
use crate::mod_installation::catalog::{
    catalog_project_for_mod, forget_catalog_install, remember_catalog_install,
    resolve_catalog_project_reference, resolve_catalog_version,
};
use crate::provider_config::CatalogProviderConfig;
use crate::replace_installed_mod::replace_catalog_mod_with_runtime_dependencies;
use shroudforge_package::package_lookup::find_mod_package;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn install_catalog_content(
    root: &Path,
    provider: &CatalogProviderConfig,
    project_id: &str,
    selected_version_id: Option<&str>,
    update_mod_id: Option<&str>,
    queue_item_id: &str,
    content_type: &str,
    optional_mods: Option<&[String]>,
) -> Result<Vec<String>, String> {
    match content_type {
        "mod" => install_mod_from_catalog(
            root,
            provider,
            project_id,
            selected_version_id,
            update_mod_id,
            queue_item_id,
        ),
        "modpack" if update_mod_id.is_none() => install_modpack_from_catalog(
            root,
            provider,
            project_id,
            selected_version_id,
            queue_item_id,
            optional_mods,
        ),
        "schematic" if update_mod_id.is_none() => {
            crate::install_catalog_schematic::install_schematic_from_catalog(
                root,
                provider,
                project_id,
                selected_version_id,
                queue_item_id,
            )
        }
        "modpack" | "schematic" => Err("only mod projects can be updated".into()),
        _ => Err("unsupported ShroudEdit content type for installation".into()),
    }
}

pub fn install_modpack_from_catalog(
    root: &Path,
    provider: &CatalogProviderConfig,
    project_id: &str,
    selected_version_id: Option<&str>,
    queue_item_id: &str,
    optional_mods: Option<&[String]>,
) -> Result<Vec<String>, String> {
    crate::install_modpack::install_modpack_from_catalog(
        root,
        provider,
        project_id,
        selected_version_id,
        queue_item_id,
        optional_mods,
    )
}
pub struct ServerModPackage {
    pub manifest: shroudforge_package::ModManifest,
    pub project: String,
    pub version: String,
    pub id: String,
    pub folder: PathBuf,
    pub replacing: Option<PathBuf>,
}

/// Uses the existing dependency resolver and verified archive staging. The
/// transfer caller chooses when to commit the reviewed files to the server.
pub fn with_server_catalog_packages<T>(
    root: &Path,
    provider: &CatalogProviderConfig,
    project: &str,
    version: Option<&str>,
    updating: Option<&str>,
    game_version: Option<&str>,
    read: impl FnOnce(Vec<ServerModPackage>) -> Result<T, String>,
) -> Result<T, String> {
    crate::prepare_mod_install_queue_item(
        root,
        project,
        project,
        serde_json::to_value(provider).map_err(|error| error.to_string())?,
        version,
        "mod",
        None,
    )?;
    let prepared = prepare_mod_from_catalog(root, provider, project, version, updating, "")?;
    let mut packages = Vec::new();
    for (project, version, id) in &prepared.packages {
        let folder = prepared.stage.0.join(id);
        let manifest = shroudforge_package::config::read_manifest_path(root, &folder)?;
        if !manifest.target.supports_process(true)
            || manifest
                .environment
                .is_some_and(|env| !env.process_target().supports_process(true))
        {
            return Err(format!(
                "Mod '{}' does not support dedicated servers",
                manifest.name
            ));
        }
        if let Some(game_version) = game_version
            && !manifest.game_versions.is_empty()
            && !manifest
                .game_versions
                .iter()
                .any(|version| version == game_version)
        {
            return Err(format!(
                "Mod '{}' does not support game version {game_version}",
                manifest.name
            ));
        }
        let replacing = if updating == Some(id.as_str()) {
            find_mod_package(root, id)
        } else {
            None
        };
        crate::replace_installed_mod::preserve_package_configuration(
            root,
            replacing.as_deref(),
            &folder,
        )?;
        packages.push(ServerModPackage {
            manifest,
            project: project.clone(),
            version: version.clone(),
            id: id.clone(),
            folder,
            replacing,
        });
    }
    read(packages)
}

pub(crate) struct PreparedModInstall {
    stage: crate::install_modpack::TemporaryPath,
    packages: Vec<(String, String, String)>,
    update_mod_id: Option<String>,
}

impl PreparedModInstall {
    pub(crate) fn needs_game_exit(&self, root: &Path) -> Result<bool, String> {
        let paths = self
            .update_mod_id
            .iter()
            .filter_map(|id| find_mod_package(root, id))
            .collect::<Vec<_>>();
        packages_need_game_exit(root, &paths)
    }

    pub(crate) fn install(&self, root: &Path) -> Result<Vec<String>, String> {
        if self.needs_game_exit(root)? {
            return Err("UPDATE_WAITING_FOR_GAME".into());
        }
        let packages = self
            .packages
            .iter()
            .map(|(_, _, id)| self.stage.0.join(id))
            .collect::<Vec<_>>();
        verify_installed_mod_dependencies(root, &packages)?;
        let mut installed = Vec::new();
        let result = (|| {
            // Dependencies are committed before the primary package. All new packages stay disabled.
            for (project, version, id) in self.packages.iter().rev() {
                crate::check_update_cancelled(root)?;
                let staged = self.stage.0.join(id);
                if self.update_mod_id.as_deref() == Some(id) {
                    let destination =
                        find_mod_package(root, id).ok_or("update target disappeared")?;
                    crate::replace_installed_mod::preserve_package_configuration(
                        root,
                        Some(&destination),
                        &staged,
                    )?;
                    replace_catalog_mod_with_runtime_dependencies(
                        root,
                        id,
                        &staged,
                        &destination,
                        project,
                        version,
                        &[],
                    )?;
                } else {
                    if find_mod_package(root, id).is_some() {
                        return Err(format!("Mod '{id}' is already installed"));
                    }
                    crate::replace_installed_mod::preserve_package_configuration(
                        root, None, &staged,
                    )?;
                    let destination = shroudforge_loader_config::paths::mods_dir(root).join(id);
                    crate::stage_mod_in_storage::stage_mod_in_storage(root, &staged, id)?
                        .commit(&destination)?;
                    installed.push(id.clone());
                    remember_catalog_install(root, project, version, id, &destination)?;
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            let mut errors = Vec::new();
            for id in &installed {
                let path = shroudforge_loader_config::paths::mods_dir(root).join(id);
                match move_directory_to_recycle_bin(root, &path, "Failed mod installation") {
                    Ok(()) => {
                        if let Err(error) = forget_catalog_install(root, id) {
                            errors.push(error);
                        }
                    }
                    Err(error) => errors.push(error),
                }
            }
            return Err(if errors.is_empty() {
                error
            } else {
                format!("{error}. Cleanup also reported: {}", errors.join("; "))
            });
        }
        Ok(self.packages.iter().map(|(_, _, id)| id.clone()).collect())
    }
}

pub fn install_mod_from_catalog(
    root: &Path,
    provider: &CatalogProviderConfig,
    project_id: &str,
    selected_version_id: Option<&str>,
    update_mod_id: Option<&str>,
    queue_item_id: &str,
) -> Result<Vec<String>, String> {
    let prepared = prepare_mod_from_catalog(
        root,
        provider,
        project_id,
        selected_version_id,
        update_mod_id,
        queue_item_id,
    )?;
    while prepared.needs_game_exit(root)? {
        crate::set_active_queue_item_state(root, queue_item_id, "waitingForGame", None)?;
        crate::check_update_cancelled(root)?;
        std::thread::sleep(Duration::from_secs(1));
    }
    prepared.install(root)
}

pub(crate) fn prepare_mod_from_catalog(
    root: &Path,
    provider: &CatalogProviderConfig,
    project_id: &str,
    selected_version_id: Option<&str>,
    update_mod_id: Option<&str>,
    queue_item_id: &str,
) -> Result<PreparedModInstall, String> {
    if provider.kind != "shroudedit" {
        return Err("unsupported catalog provider".into());
    }
    crate::check_update_cancelled(root)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(10))
        .user_agent(format!(
            "ShroudForge/{} (mod-installer)",
            env!("CARGO_PKG_VERSION")
        ))
        .build()
        .map_err(|error| error.to_string())?;
    let project = resolve_catalog_project_reference(&client, provider, project_id)?
        .ok_or("ShroudEdit project ID or slug was not found")?;
    let canonical_project_id = project
        .get("id")
        .or_else(|| project.get("project_id"))
        .and_then(serde_json::Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or("ShroudEdit project has no ID")?;
    if let Some(id) = update_mod_id {
        if catalog_project_for_mod(root, id).as_deref() != Some(canonical_project_id)
            || find_mod_package(root, id).is_none()
        {
            return Err(
                "catalog update target does not match the installed ShroudEdit project".into(),
            );
        }
    }
    let plan = resolve_catalog_version(
        root,
        &client,
        provider,
        canonical_project_id,
        &[],
        selected_version_id,
    )?;
    let staging = shroudforge_loader_config::paths::updates_dir(root).join("mod-staging");
    fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    let stage = crate::install_modpack::TemporaryPath(
        staging.join(crate::update_queue_storage::new_update_queue_run_id()),
    );
    fs::create_dir(&stage.0).map_err(|error| error.to_string())?;
    let mut prepared = PreparedModInstall {
        stage,
        packages: Vec::new(),
        update_mod_id: update_mod_id.map(str::to_owned),
    };
    for item in std::iter::once(plan.primary).chain(plan.dependencies) {
        crate::check_update_cancelled(root)?;
        if item.project_id != canonical_project_id {
            let slug = catalog_project_slug(&client, provider, &item.project_id)?;
            if let Some(local_path) = find_mod_package(root, &slug) {
                let local = shroudforge_package::config::read_manifest_path(root, &local_path)?;
                let parents = prepared
                    .packages
                    .iter()
                    .map(|(_, _, id)| prepared.stage.0.join(id))
                    .collect::<Vec<_>>();
                if local_dependency_satisfies_plan(
                    root,
                    &client,
                    provider,
                    &item.project_id,
                    &item.version_id,
                    &local,
                    &parents,
                )? {
                    continue;
                }
                return Err(format!(
                    "Installed dependency '{}' at version {} does not satisfy the selected mod. Update it before installing this mod.",
                    local.id, local.version
                ));
            }
        }
        let (id, path) = download_catalog_version_into(
            root,
            provider,
            &client,
            &item,
            None,
            queue_item_id,
            Some(&prepared.stage.0),
        )?;
        if item.project_id == canonical_project_id
            && update_mod_id.is_some_and(|expected| expected != id)
        {
            return Err("catalog update package identity changed".into());
        }
        let previous = if update_mod_id == Some(id.as_str()) {
            find_mod_package(root, &id)
        } else {
            None
        };
        crate::replace_installed_mod::preserve_package_configuration(
            root,
            previous.as_deref(),
            &path,
        )?;
        prepared
            .packages
            .push((item.project_id, item.version_id, id));
    }
    let packages = prepared
        .packages
        .iter()
        .map(|(_, _, id)| prepared.stage.0.join(id))
        .collect::<Vec<_>>();
    verify_installed_mod_dependencies(root, &packages)?;
    Ok(prepared)
}

// Read the existing runtime publication. A disabled checkbox alone is not proof
// that startup patches, DLLs or cleanup from the previous activation are gone.
pub(crate) fn packages_need_game_exit(root: &Path, packages: &[PathBuf]) -> Result<bool, String> {
    if !packages.iter().any(|package| package.exists()) {
        return Ok(false);
    }
    let processes = crate::scheduled::running_game_processes(root)?;
    if processes.is_empty() {
        return Ok(false);
    }
    let Some(runtime) = crate::request_runtime_mod_action::current_mod_runtime(root, &processes)?
    else {
        return Ok(true);
    };
    #[cfg(not(windows))]
    let prefix = processes[0].prefix.as_deref();
    #[cfg(windows)]
    let prefix = None;
    for package in packages {
        if !package.exists() {
            continue;
        }
        if !package.join("mod.json").is_file() {
            return Ok(true);
        }
        let manifest = shroudforge_package::config::read_manifest_path(root, package)?;
        if package_still_loaded(root, package, &manifest, &runtime, prefix)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn package_still_loaded(
    root: &Path,
    package: &Path,
    manifest: &shroudforge_package::ModManifest,
    runtime: &serde_json::Value,
    #[cfg_attr(windows, allow(unused_variables))] prefix: Option<&Path>,
) -> Result<bool, String> {
    let id = &manifest.id;
    if !runtime["loaded"].is_object()
        || !runtime["errors"].is_object()
        || !runtime["effects"].is_object()
    {
        return Ok(true);
    }

    if manifest.enabled
        || runtime["active"]
            .as_array()
            .is_none_or(|ids| ids.iter().any(|value| value == id))
        || !runtime["errors"][id].is_null()
        || !runtime["effects"][id].is_null()
    {
        return Ok(true);
    }
    let revision = shroudforge_loader_config::config::revision(
        &serde_json::to_vec(&manifest).map_err(|error| error.to_string())?,
    );
    if runtime["loaded"]
        .get(id)
        .is_some_and(|loaded| loaded.as_str() != Some(&revision))
    {
        return Ok(true);
    }
    let package = package.canonicalize().map_err(|error| error.to_string())?;
    if runtime["dllPlan"].as_array().is_none_or(|dlls| {
        dlls.iter().any(|dll| {
            let path = dll["path"].as_str().and_then(|path| {
                #[cfg(windows)]
                return root.join(path).canonicalize().ok();
                #[cfg(not(windows))]
                crate::scheduled::host_game_path(root, prefix, path)?
                    .canonicalize()
                    .ok()
            });
            path.is_none_or(|path| {
                #[cfg(windows)]
                {
                    let package = package.to_string_lossy().to_lowercase().replace('/', "\\");
                    let path = path.to_string_lossy().to_lowercase().replace('/', "\\");
                    path.starts_with(&format!("{package}\\"))
                }
                #[cfg(not(windows))]
                path.starts_with(&package)
            })
        })
    }) {
        return Ok(true);
    }
    Ok(false)
}

pub(crate) fn catalog_project_slug(
    client: &reqwest::blocking::Client,
    provider: &CatalogProviderConfig,
    project_id: &str,
) -> Result<String, String> {
    let project = resolve_catalog_project_reference(client, provider, project_id)?
        .ok_or_else(|| format!("ShroudEdit dependency project {project_id} was not found"))?;
    let returned_id = project
        .get("id")
        .or_else(|| project.get("project_id"))
        .and_then(serde_json::Value::as_str);
    if returned_id != Some(project_id) {
        return Err(format!(
            "ShroudEdit returned a different project for {project_id}"
        ));
    }
    project["slug"]
        .as_str()
        .filter(|slug| !slug.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("ShroudEdit project {project_id} has no mod slug"))
}

fn local_dependency_satisfies_plan(
    root: &Path,
    client: &reqwest::blocking::Client,
    provider: &CatalogProviderConfig,
    project_id: &str,
    version_id: &str,
    local: &shroudforge_package::ModManifest,
    parent_packages: &[PathBuf],
) -> Result<bool, String> {
    let mut declared = false;
    for path in parent_packages {
        let parent = shroudforge_package::config::read_manifest_path(root, path)
            .map_err(|error| format!("Could not read parent mod dependencies: {error}"))?;
        for dependency in parent
            .dependencies
            .iter()
            .filter(|dependency| dependency.id == local.id)
        {
            if dependency.optional.unwrap_or(false) {
                continue;
            }
            declared = true;
            if !dependency.version.matches(&local.version) {
                return Ok(false);
            }
        }
    }
    if declared {
        return Ok(true);
    }
    let response = client
        .get(format!(
            "{}/v3/version/{version_id}",
            provider.base_url.trim_end_matches('/')
        ))
        .send()
        .map_err(|error| format!("Could not read ShroudEdit dependency version: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "ShroudEdit dependency version {version_id} returned HTTP {}",
            response.status()
        ));
    }
    let version: serde_json::Value = response
        .json()
        .map_err(|error| format!("Invalid ShroudEdit dependency version: {error}"))?;
    let local_version = local.version.to_string();
    Ok(version["id"].as_str() == Some(version_id)
        && version["project_id"].as_str() == Some(project_id)
        && version["version_number"].as_str() == Some(local_version.as_str()))
}

fn verify_installed_mod_dependencies(root: &Path, packages: &[PathBuf]) -> Result<(), String> {
    let manifests = packages
        .iter()
        .map(|package| {
            shroudforge_package::config::read_manifest_path(root, package)
                .map_err(|error| format!("Could not read installed mod dependencies: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    verify_catalog_dependencies(root, manifests.iter())
}

pub fn verify_catalog_dependencies<'a>(
    root: &Path,
    manifests: impl IntoIterator<Item = &'a shroudforge_package::ModManifest>,
) -> Result<(), String> {
    let manifests = manifests.into_iter().collect::<Vec<_>>();
    for manifest in &manifests {
        for dependency in &manifest.dependencies {
            if dependency.id == "shroudforge-api" {
                continue;
            }
            let version = if let Some(selected) =
                manifests.iter().find(|mod_| mod_.id == dependency.id)
            {
                Some(selected.version.clone())
            } else {
                find_mod_package(root, &dependency.id)
                    .map(|path| {
                        shroudforge_package::config::read_manifest_path(root, &path)
                            .map(|installed| installed.version)
                            .map_err(|error| {
                                format!("Could not read dependency '{}': {error}", dependency.id)
                            })
                    })
                    .transpose()?
            };
            let Some(version) = version else {
                if dependency.optional.unwrap_or(false) {
                    continue;
                }
                return Err(format!(
                    "Mod '{}' requires local mod '{}' ({}) but it is not installed",
                    manifest.id, dependency.id, dependency.version
                ));
            };
            if !dependency.version.matches(&version) {
                return Err(format!(
                    "Mod '{}' requires '{}' ({}), but version {} is selected or installed",
                    manifest.id, dependency.id, dependency.version, version
                ));
            }
        }
    }
    Ok(())
}

fn move_directory_to_recycle_bin(root: &Path, source: &Path, reason: &str) -> Result<(), String> {
    if !source.exists() {
        return Ok(());
    }
    let id = format!(
        "mod-cleanup-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let mods = shroudforge_loader_config::paths::mods_dir(root);
    let mod_id = source
        .parent()
        .filter(|parent| *parent == mods)
        .and_then(|_| source.file_name())
        .and_then(|name| name.to_str())
        .filter(|name| shroudforge_package::package_lookup::valid_identifier(name));
    if let Some(mod_id) = mod_id {
        crate::recycle_bin::preserve_mod_directory(root, source, &id, reason, mod_id, None)?;
    } else {
        crate::recycle_bin::preserve_directory(root, source, &id, reason)?;
    }
    fs::remove_dir_all(source).map_err(|error| {
        format!(
            "could not remove recycled package {}: {error}",
            source.display()
        )
    })
}

#[cfg(test)]
mod installation_availability_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn disabled_package_requires_matching_runtime_revision_and_no_loaded_dll() {
        let root = tempfile::tempdir().unwrap();
        let package = root.path().join("package");
        fs::create_dir(&package).unwrap();
        fs::write(package.join("native.dll"), b"fixture, never loaded").unwrap();
        let mut manifest: shroudforge_package::ModManifest = serde_json::from_value(json!({
            "id":"example","name":"Example","version":"1.0.0","enabled":false
        }))
        .unwrap();
        let revision =
            shroudforge_loader_config::config::revision(&serde_json::to_vec(&manifest).unwrap());
        let runtime = json!({"active":[],"loaded":{"example":revision},"effects":{},"errors":{},"dllPlan":[]});
        assert!(!package_still_loaded(root.path(), &package, &manifest, &runtime, None).unwrap());
        manifest.enabled = true;
        assert!(package_still_loaded(root.path(), &package, &manifest, &runtime, None).unwrap());
        manifest.enabled = false;
        for (field, value) in [
            ("active", json!(["example"])),
            ("loaded", json!({"example":"previously enabled revision"})),
            ("effects", json!({"example":{"state":"restart-required"}})),
            ("errors", json!({"example":"cleanup failed"})),
            ("dllPlan", json!([{"path":package.join("native.dll")}])),
        ] {
            let mut changed = runtime.clone();
            changed[field] = value;
            assert!(
                package_still_loaded(root.path(), &package, &manifest, &changed, None).unwrap(),
                "{field}"
            );
        }
    }
}
