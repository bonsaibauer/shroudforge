use serde::Deserialize;
use serde_json::{Value, json};
use shroudforge_server_management::{Package, Plan, Server};
use std::sync::Mutex;
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

type ReviewedUpload = (Package, Plan, String, UploadReceipt);

#[derive(Default)]
struct PreviewState {
    generation: u64,
    reviewed: Option<ReviewedUpload>,
}

impl PreviewState {
    fn begin(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.reviewed = None;
        self.generation
    }

    fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    fn publish(&mut self, generation: u64, upload: ReviewedUpload) -> Result<(), String> {
        if !self.is_current(generation) {
            return Err("A newer transfer preview is already open".into());
        }
        self.reviewed = Some(upload);
        Ok(())
    }
}

#[derive(Default)]
pub struct PendingUpload(Mutex<PreviewState>);

#[derive(Default)]
struct UploadReceipt {
    queue: Vec<Value>,
    catalog: Vec<CatalogReceipt>,
}

struct CatalogReceipt {
    manifest: shroudforge_updater::mod_installation::install::ModManifest,
    project: String,
    version: String,
    id: String,
    folder: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSelection {
    project_id: String,
    version_id: Option<String>,
    mod_id: Option<String>,
}

fn prepare_catalog(
    root: &std::path::Path,
    selection: CatalogSelection,
    game_version: Option<&str>,
) -> Result<(Package, Vec<CatalogReceipt>), String> {
    use shroudforge_updater::mod_installation::install::with_server_catalog_packages;
    let config = shroudforge_loader_config::config::read_loader(root)?;
    let provider = config
        .pointer("/catalog/provider")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    with_server_catalog_packages(
        root,
        &provider,
        &selection.project_id,
        selection.version_id.as_deref(),
        selection.mod_id.as_deref(),
        game_version,
        |packages| {
            let mut receipt = Vec::new();
            let mut batch: Option<Package> = None;
            for prepared in packages {
                let package = Package::new_mod(&prepared.id, &prepared.folder)?;
                let (package, folder) = if let Some(previous) = prepared.replacing {
                    if previous.parent() != Some(root.join("mods").as_path()) {
                        return Err(
                            "Select a mod installed directly in the server mods folder".into()
                        );
                    }
                    let name = previous
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or("Invalid mod folder")?;
                    (package.replace_mod(&previous)?, name.to_owned())
                } else {
                    (package, prepared.id.clone())
                };
                if let Some(batch) = batch.as_mut() {
                    batch.merge_mod(package)?;
                } else {
                    batch = Some(package);
                }
                receipt.push(CatalogReceipt {
                    manifest: prepared.manifest,
                    project: prepared.project,
                    version: prepared.version,
                    id: prepared.id,
                    folder,
                });
            }
            Ok((batch.ok_or("Catalog provided no packages")?, receipt))
        },
    )
}

fn release_package(root: &std::path::Path, release: &Value) -> Result<Package, String> {
    let tmp = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    let version = release["version"]
        .as_str()
        .ok_or("Missing release version")?;
    let checksum = release["checksum"].as_str().ok_or("Missing checksum")?;
    shroudforge_updater::download_verified(
        root,
        version,
        release["downloadUrl"].as_str().ok_or("Missing URL")?,
        checksum,
        tmp.path(),
    )?;
    let package = Package::open(tmp.path(), checksum)?;
    let (base, build) = package
        .version()
        .ok_or("Missing version in server package")?;
    if release["baseVersion"]
        .as_str()
        .map(|version| version.trim_start_matches('v'))
        != Some(base.trim_start_matches('v'))
        || release["build"].as_u64() != Some(build)
    {
        return Err("Downloaded server package does not match the selected release".into());
    }
    if release["installerAction"] == true && release["repairRequired"] == true {
        Ok(package.for_repair())
    } else {
        Ok(package)
    }
}

fn review_queue(root: &std::path::Path, ids: &[String]) -> Result<Vec<Value>, String> {
    let queue = shroudforge_updater::read_update_queue(root);
    let items = queue["items"]
        .as_array()
        .ok_or("Missing server update queue")?;
    let mut seen = std::collections::BTreeSet::new();
    if ids.is_empty() || ids.iter().any(|id| !seen.insert(id)) {
        return Err("Select the server updates to preview".into());
    }
    let mut selected = Vec::new();
    for id in ids {
        let item = items
            .iter()
            .find(|item| item["id"] == id.as_str())
            .filter(|item| {
                item["selected"] == true
                    && matches!(
                        item["state"].as_str(),
                        Some("queued" | "error" | "cancelled")
                    )
            })
            .ok_or("Server update selection changed")?;
        match item["kind"].as_str() {
            Some("system" | "installer") if item["payload"]["remoteServer"] == true => {}
            Some("mod")
                if item["operation"] == "update" && item["payload"]["versionId"].is_string() => {}
            _ => return Err("The selected item is not a verified server update".into()),
        }
        selected.push(item.clone());
    }
    Ok(selected)
}

#[tauri::command]
pub async fn server_files(
    window: WebviewWindow,
    pending: State<'_, PendingUpload>,
    action: String,
    mut server: Server,
    password: String,
    sha256: String,
    confirmation: Option<String>,
    stopped: Option<bool>,
    catalog: Option<CatalogSelection>,
    ids: Option<Vec<String>>,
) -> Result<Value, String> {
    let path = super::registry_path(&window)?.with_file_name("servers.json");
    if action == "key" {
        return window
            .dialog()
            .file()
            .blocking_pick_file()
            .map(|f| f.into_path().map(|p| json!(p)).map_err(|e| e.to_string()))
            .unwrap_or(Ok(Value::Null));
    }
    server.validate()?;
    if action == "panel" {
        if server.panel_url.is_empty() {
            return Err("Missing panel URL".into());
        }
        open::that_detached(&server.panel_url).map_err(|e| e.to_string())?;
        return Ok(Value::Null);
    }
    // Serialize the read/modify/write and its credential changes across
    // desktop instances. Downloads never hold this lock.
    let _profile_lock = if action == "save" {
        Some(shroudforge_loader_config::config::installation_lock(
            path.parent().ok_or("Missing server profile directory")?,
        )?)
    } else {
        None
    };
    let saved_profiles = read_servers(window.clone())?;
    let existing = saved_profiles.iter().find(|p| p.id() == server.id());
    let saved_connection = existing.filter(|saved| {
        saved.connection_id() == server.connection_id()
            && saved.fingerprint == server.fingerprint
            && saved.private_key == server.private_key
            && saved.implicit_tls == server.implicit_tls
    });
    let credential = |s: &Server| {
        let key = shroudforge_loader_config::config::revision(
            json!([
                s.connection_id(),
                s.fingerprint,
                s.implicit_tls,
                s.private_key
            ])
            .to_string()
            .as_bytes(),
        );
        keyring::Entry::new("com.shroudforge.modloader", &key).map_err(|e| e.to_string())
    };
    let password =
        if password.is_empty() && server.remember && saved_connection.is_some_and(|s| s.remember) {
            credential(&server)?
                .get_password()
                .map_err(|e| e.to_string())?
        } else {
            password
        };
    if action == "save" {
        if !server.profile_id.is_empty() && existing.is_none() {
            return Err("Server profile no longer exists".into());
        }
        if existing.is_some_and(|saved| !saved.same_directory(&server)) {
            return Err("Add a new server to point to a different host or directory".into());
        }
        if saved_profiles.iter().any(|entry| {
            entry.id() != server.id()
                && (entry.name.eq_ignore_ascii_case(&server.name)
                    || entry.connection_id() == server.connection_id())
        }) {
            return Err("A profile already uses this name or connection".into());
        }
        if server.remember && password.is_empty() {
            return Err("Missing password or passphrase".into());
        }
        if server.remember && !password.is_empty() {
            credential(&server)?
                .set_password(&password)
                .map_err(|e| e.to_string())?;
        }
        if let Some(old) = existing.filter(|s| s.remember)
            && (!server.remember || saved_connection.is_none())
        {
            match credential(old)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => (),
                Err(error) => return Err(error.to_string()),
            }
        }
        server.profile_id = server.id();
        let mut entries = saved_profiles;
        entries.retain(|entry| entry.id() != server.id());
        entries.push(server.clone());
        shroudforge_loader_config::config::write_json(&path, &json!(entries))?;
        pending.0.lock().map_err(|e| e.to_string())?.begin();
        return Ok(json!({"profileId":server.id()}));
    }
    let preview_generation = if matches!(
        action.as_str(),
        "plan" | "plan-mods" | "import-mod" | "plan-queue" | "plan-install" | "plan-catalog"
    ) {
        Some(pending.0.lock().map_err(|e| e.to_string())?.begin())
    } else {
        None
    };
    let package = if action == "plan" || action == "import-mod" {
        let Some(file) = window
            .dialog()
            .file()
            .add_filter("ShroudForge", &["zip"])
            .blocking_pick_file()
        else {
            return Ok(Value::Null);
        };
        Some(file.into_path().map_err(|e| e.to_string())?)
    } else {
        None
    };
    let base = path.with_file_name("servers");
    if matches!(
        action.as_str(),
        "pull-mods"
            | "plan-mods"
            | "check-release"
            | "check-due"
            | "plan-queue"
            | "plan-install"
            | "plan-catalog"
    ) && saved_connection.is_none()
        || action == "upload" && !server.profile_id.is_empty() && saved_connection.is_none()
    {
        return Err("Save the connection first".into());
    }
    let selected = if action == "upload" {
        if stopped != Some(true) {
            return Err("Confirm the server is stopped".into());
        }
        let mut guard = pending.0.lock().map_err(|e| e.to_string())?;
        let (package, plan, token, _) = guard.reviewed.as_ref().ok_or("Review changes first")?;
        if confirmation.as_ref() != Some(token) || package.confirmation(&server, plan)? != *token {
            return Err("Connection or plan changed".into());
        }
        guard.reviewed.take()
    } else {
        None
    };
    let root = base.join(server.id());
    let transport = match server.protocol {
        shroudforge_server_management::Protocol::Sftp => "sftp",
        shroudforge_server_management::Protocol::Ftps => "ftps",
        shroudforge_server_management::Protocol::Ftp => "ftp",
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _telemetry = shroudforge_logging::installation_telemetry_scope(&root, Some(transport));
        let due = if action == "check-due" {
            shroudforge_updater::server_update_checks_due(&root)
        } else {
            (true, true)
        };
        if !due.0 && !due.1 {
            return Ok((Value::Null, None));
        }
        let mut connection = server.connect(&password)?;
        match action.as_str() {
            "status" => Ok((json!(connection.status()?), None)),
            "pull-mods" => {
                server.pull_mods(&base, &mut connection)?;
                Ok((json!(connection.status()?), None))
            }
            "check-release" | "check-due" => {
                let status = connection.status()?;
                let manual = action == "check-release";
                std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
                if due.0 {
                    shroudforge_updater::check_remote_release(
                        &root, status.version.as_deref(), status.build.as_deref(), manual,
                    )?;
                }
                if due.1 {
                    server.pull_mods(&base, &mut connection)?;
                    shroudforge_updater::mod_installation::catalog::check_server_catalog_mod_updates(
                        &root, manual, status.game_version.as_deref(),
                    )?;
                }
                Ok((json!(status), None))
            }
            "plan" | "plan-mods" | "import-mod" | "plan-queue" | "plan-install" | "plan-catalog" => {
                let mut receipt = UploadReceipt::default();
                let status = connection.status()?;
                let game_version = status.game_version.as_deref();
                let package = if action == "plan-catalog" {
                    server.pull_mods(&base, &mut connection)?;
                    let (package, entries) = prepare_catalog(
                        &root,
                        catalog.ok_or("Select a mod from the catalog")?,
                        game_version,
                    )?;
                    receipt.catalog = entries;
                    package
                } else if action == "plan-install" || action == "plan-queue" {
                    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
                    if action == "plan-install" {
                        let id = shroudforge_updater::queue_remote_server_installation(
                            &root,
                            status.installed,
                            status.version.as_deref(),
                            status.build.as_deref(),
                        )?;
                        receipt.queue = review_queue(&root, &[id])?;
                    } else {
                        receipt.queue = review_queue(&root, ids.as_deref().unwrap_or_default())?;
                    }
                    let mut releases = receipt.queue.iter().filter(|item| item["kind"] != "mod");
                    let release = releases.next();
                    if releases.next().is_some() {
                        return Err("Select only one ShroudForge release".into());
                    }
                    let mut batch = release.map(|item| release_package(&root, &item["payload"])).transpose()?;
                    if receipt.queue.iter().any(|item| item["kind"] == "mod") {
                        server.pull_mods(&base, &mut connection)?;
                    }
                    for item in receipt.queue.iter().filter(|item| item["kind"] == "mod") {
                        let payload = &item["payload"];
                        let (package, entries) = prepare_catalog(&root, CatalogSelection {
                            project_id: payload["projectId"].as_str().ok_or("Missing mod project")?.to_owned(),
                            version_id: payload["versionId"].as_str().map(str::to_owned),
                            mod_id: Some(payload["modId"].as_str().ok_or("Missing installed mod")?.to_owned()),
                        }, game_version)?;
                        if let Some(batch) = batch.as_mut() {
                            batch.merge_mod(package)?;
                        } else {
                            batch = Some(package);
                        }
                        for entry in entries {
                            if !receipt.catalog.iter().any(|existing| existing.id == entry.id) {
                                receipt.catalog.push(entry);
                            }
                        }
                    }
                    batch.ok_or("No server updates selected")?
                } else if action == "import-mod" {
                    let stage = tempfile::tempdir().map_err(|e| e.to_string())?;
                    let (id, folder) =
                        shroudforge_updater::mod_installation::install::stage_server_mod(
                            stage.path(),
                            &package.ok_or("Missing mod archive")?,
                        )?;
                    Package::new_mod(&id, &folder)?
                } else if action == "plan-mods" {
                    server.mod_changes(&base)?
                } else {
                    Package::open(&package.ok_or("Missing server ZIP")?, sha256.trim())?
                };
                shroudforge_updater::mod_installation::install::verify_catalog_dependencies(
                    &root, receipt.catalog.iter().map(|entry| &entry.manifest),
                )?;
                let plan = package.plan(&mut connection)?;
                let token = package.confirmation(&server, &plan)?;
                Ok((
                    json!({"plan":plan,"confirmation":token,"items":receipt.queue.iter().map(|item| {
                        json!({
                            "title":item["title"], "version":item["version"],
                            "repair":item["payload"]["repairRequired"] == true,
                            "previousVersion":item["payload"]["installedVersion"],
                            "previousBuild":item["payload"]["installedBuild"]
                        })
                    }).collect::<Vec<_>>()}),
                    Some((package, plan, token, receipt)),
                ))
            }
            "upload" => {
                let (package, plan, _, receipt) = selected.ok_or("Review changes first")?;
                let workspace = base.join(server.id());
                std::fs::create_dir_all(&workspace).map_err(|e| e.to_string())?;
                let deploy = || {
                    package.deploy(&mut connection, &plan)?;
                    let refresh = (|| {
                        if let Some(item) = receipt.queue.iter().find(|item| item["kind"] != "mod") {
                            shroudforge_loader_config::config::update_loader(&workspace, |config| {
                                let latest = &mut config["modules"]["updates"]["system"]["latestRelease"];
                                if latest["checksum"] == item["payload"]["checksum"] {
                                    latest["updateAvailable"] = false.into();
                                    latest["mandatory"] = false.into();
                                    latest["repairRequired"] = false.into();
                                    latest["installedVersion"] = plan.version.clone().into();
                                    latest["installedBuild"] = plan.build.clone().into();
                                } else if latest["repairRequired"] == true {
                                    *latest = Value::Null;
                                }
                                Ok(())
                            })?;
                        }
                        if !receipt.catalog.is_empty() {
                            server.pull_mods(&base, &mut connection)?;
                            for entry in &receipt.catalog {
                                shroudforge_updater::mod_installation::catalog::remember_catalog_install(
                                    &workspace, &entry.project, &entry.version, &entry.id,
                                    &workspace.join("mods").join(&entry.folder),
                                )?;
                            }
                        }
                        Ok::<_, String>(())
                    })();
                    if let Err(error) = refresh {
                        let _ = shroudforge_logging::append(&workspace,'W',"server-management",&error);
                    }
                    Ok(())
                };
                if receipt.queue.is_empty() {
                    shroudforge_updater::run_server_transfer(
                        &workspace, confirmation.as_deref().ok_or("Missing plan")?, deploy,
                    )?;
                } else {
                    shroudforge_updater::run_reviewed_transfer(&workspace, &receipt.queue, deploy)?;
                }
                Ok((json!(connection.status()?), None))
            }
            _ => Err(String::from("Unknown server command")),
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some(upload) = result.1 {
        pending
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .publish(preview_generation.ok_or("Missing preview request")?, upload)?;
    }
    Ok(result.0)
}

#[tauri::command]
pub fn read_servers(window: WebviewWindow) -> Result<Vec<Server>, String> {
    let path = super::registry_path(&window)?.with_file_name("servers.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut entries: Vec<Server> =
        serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    for entry in &mut entries {
        entry.profile_id = entry.id();
        entry.validate()?;
    }
    Ok(entries)
}

#[test]
fn slow_preview_cannot_replace_the_latest_confirmation() {
    let mut state = PreviewState::default();
    let first = state.begin();
    let second = state.begin();
    assert!(!state.is_current(first));
    assert!(state.is_current(second));
}
