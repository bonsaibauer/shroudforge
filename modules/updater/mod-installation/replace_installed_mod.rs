use crate as shroudforge_updater;
use crate::mod_installation::catalog::remember_catalog_install;
use shroudforge_loader_config::runtime_status::runtime_is_active;
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn replace_catalog_mod(
    root: &Path,
    mod_id: &str,
    staging: &Path,
    destination: &Path,
    project_id: &str,
    version_id: &str,
) -> Result<(), String> {
    replace_catalog_mod_with_runtime_dependencies(
        root,
        mod_id,
        staging,
        destination,
        project_id,
        version_id,
        &[],
    )
}

pub(crate) fn replace_catalog_mod_with_runtime_dependencies(
    root: &Path,
    mod_id: &str,
    staging: &Path,
    destination: &Path,
    project_id: &str,
    version_id: &str,
    additional_runtime_mod_ids: &[String],
) -> Result<(), String> {
    let old_manifest = shroudforge_package::config::read_manifest_path(root, destination)
        .map_err(|error| format!("could not inspect installed package before update: {error}"))?;
    let new_manifest = shroudforge_package::config::read_manifest_path(root, staging)
        .map_err(|error| format!("could not inspect downloaded package: {error}"))?;
    if old_manifest.id != mod_id || new_manifest.id != mod_id {
        return Err("mod package identity changed during update".into());
    }
    let local_staging = crate::stage_mod_in_storage::stage_mod_in_storage(root, staging, mod_id)?;
    let old_has_runtime = old_manifest
        .capabilities
        .iter()
        .any(|capability| capability.requires_runtime());
    let new_has_runtime = new_manifest
        .capabilities
        .iter()
        .any(|capability| capability.requires_runtime());
    let runtime_active = runtime_is_active(root);
    #[cfg(windows)]
    let runtime_active =
        runtime_active && !crate::scheduled::running_game_processes(root)?.is_empty();
    let unload_old_runtime = runtime_active && old_manifest.enabled && old_has_runtime;
    let reload_new_runtime = runtime_active
        && ((new_manifest.enabled && new_has_runtime) || !additional_runtime_mod_ids.is_empty());
    let mod_ids = vec![mod_id.to_owned()];
    let mut runtime_mod_ids = Vec::with_capacity(additional_runtime_mod_ids.len() + 1);
    if old_has_runtime || new_has_runtime {
        runtime_mod_ids.push(mod_id.to_owned());
    }
    for runtime_mod_id in additional_runtime_mod_ids {
        if !runtime_mod_ids.contains(runtime_mod_id) {
            runtime_mod_ids.push(runtime_mod_id.clone());
        }
    }
    let runtime_recovery_needed =
        runtime_active && old_manifest.enabled && !runtime_mod_ids.is_empty();
    if unload_old_runtime {
        shroudforge_updater::request_runtime_mod_unload(root, &mod_ids).map_err(|error| {
            format!("could not safely unload '{mod_id}' before package replacement: {error}")
        })?;
    }

    // Settings writes use this same lease. Refresh the verified local copy and
    // check activation again before backing up and replacing the installed folder.
    let configuration_lease = shroudforge_loader_config::config::installation_lock(root)?;
    let ready = (|| {
        if crate::install_catalog_mod::packages_need_game_exit(root, &[destination.to_owned()])? {
            return Err("UPDATE_WAITING_FOR_GAME".into());
        }
        preserve_package_configuration(root, Some(destination), &local_staging.path)
    })();
    if let Err(error) = ready {
        drop(configuration_lease);
        return Err(reload_after_failed_prepare(
            root,
            &runtime_mod_ids,
            runtime_recovery_needed,
            error,
        ));
    }

    let transaction = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .to_string();
    let backup = match crate::recycle_bin::preserve_mod_directory(
        root,
        destination,
        &format!("mod-update-{transaction}"),
        "Previous mod package",
        mod_id,
        crate::recycle_bin::catalog_entry_for_mod(root, mod_id),
    ) {
        Ok(backup) => backup,
        Err(error) => {
            drop(configuration_lease);
            return Err(reload_after_failed_prepare(
                root,
                &runtime_mod_ids,
                runtime_recovery_needed,
                error,
            ));
        }
    };
    if let Err(error) = fs::remove_dir_all(destination) {
        drop(configuration_lease);
        if let Err(rollback_error) = restore_previous_package(
            root,
            mod_id,
            destination,
            &backup,
            &transaction,
            &runtime_mod_ids,
            runtime_recovery_needed,
        ) {
            return Err(format!(
                "Could not prepare mod package replacement: {error}. Rollback also failed: {rollback_error}"
            ));
        }
        return Err(format!(
            "could not prepare mod package replacement: {error}"
        ));
    }
    if let Err(error) = local_staging.commit(destination) {
        drop(configuration_lease);
        if let Err(rollback_error) = restore_previous_package(
            root,
            mod_id,
            destination,
            &backup,
            &transaction,
            &runtime_mod_ids,
            runtime_recovery_needed,
        ) {
            return Err(format!(
                "Could not install updated package: {error}. Rollback also failed: {rollback_error}"
            ));
        }
        return Err(format!("could not install updated package: {error}"));
    }
    drop(configuration_lease);

    if reload_new_runtime
        && let Err(error) = shroudforge_updater::request_runtime_mod_reload(root, &runtime_mod_ids)
    {
        restore_previous_package(
            root,
            mod_id,
            destination,
            &backup,
            &transaction,
            &runtime_mod_ids,
            runtime_recovery_needed,
        )
        .map_err(|rollback_error| {
            format!("live reload failed ({error}) and package rollback failed: {rollback_error}")
        })?;
        return Err(format!(
            "Updated runtime mod failed to load. Previous package restored: {error}"
        ));
    }
    if let Err(error) = remember_catalog_install(root, project_id, version_id, mod_id, destination)
    {
        restore_previous_package(
            root,
            mod_id,
            destination,
            &backup,
            &transaction,
            &runtime_mod_ids,
            runtime_recovery_needed,
        )
        .map_err(|rollback_error| {
            format!("catalog registry update failed ({error}) and package rollback failed: {rollback_error}")
        })?;
        return Err(format!(
            "Could not update catalog registry. Previous package restored: {error}"
        ));
    }
    if let Err(error) = fs::remove_dir_all(staging) {
        let _ = shroudforge_logging::append(
            root,
            'W',
            "updater",
            &format!(
                "Updated mod {mod_id}, but could not remove its verified staging copy: {error}"
            ),
        );
    }
    Ok(())
}

fn reload_after_failed_prepare(
    root: &Path,
    runtime_mod_ids: &[String],
    reload_runtime: bool,
    error: String,
) -> String {
    if !reload_runtime {
        return error;
    }
    match shroudforge_updater::request_runtime_mod_reload(root, runtime_mod_ids) {
        Ok(()) => error,
        Err(reload_error) => format!(
            "{error}. The previous package is still installed, but its runtime reload also failed: {reload_error}"
        ),
    }
}

fn restore_previous_package(
    root: &Path,
    mod_id: &str,
    destination: &Path,
    backup: &Path,
    transaction: &str,
    runtime_mod_ids: &[String],
    reload_runtime: bool,
) -> Result<(), String> {
    if reload_runtime {
        shroudforge_updater::request_runtime_mod_unload(root, &[mod_id.to_owned()]).map_err(
            |error| format!("could not unload the failed package before rollback: {error}"),
        )?;
    }
    let configuration_lease = shroudforge_loader_config::config::installation_lock(root)?;
    let mut preservation_error = None;
    if destination.exists() {
        if let Err(error) = crate::recycle_bin::preserve_mod_directory(
            root,
            destination,
            &format!("failed-mod-update-{transaction}"),
            "Failed mod update package",
            mod_id,
            None,
        ) {
            preservation_error = Some(error);
        }
        fs::remove_dir_all(destination)
            .map_err(|error| format!("could not remove failed package before rollback: {error}"))?;
    }
    crate::recycle_bin::restore_directory(backup, destination)?;
    drop(configuration_lease);
    if reload_runtime {
        shroudforge_updater::request_runtime_mod_reload(root, runtime_mod_ids).map_err(
            |error| format!("previous package was restored but runtime recovery failed: {error}"),
        )?;
    }
    if let Some(error) = preservation_error {
        return Err(format!(
            "previous package was restored, but the failed package could not be retained: {error}"
        ));
    }
    Ok(())
}

/// Keep user values and activation, while retaining the new package's setting definitions.
/// New catalog packages always start disabled, including legacy packages without an extension.
pub(crate) fn preserve_package_configuration(
    root: &Path,
    previous: Option<&Path>,
    next: &Path,
) -> Result<(), String> {
    let old_manifest = previous
        .filter(|path| path.join("mod.json").is_file())
        .map(|path| shroudforge_package::config::read_manifest_path(root, path))
        .transpose()?;
    let path = next.join("extended.mod.json");
    let mut value: serde_json::Value = if path.is_file() {
        serde_json::from_slice(&fs::read(&path).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?
    } else {
        serde_json::json!({"schemaVersion":1})
    };
    value["enabled"] = old_manifest
        .as_ref()
        .is_some_and(|manifest| manifest.enabled)
        .into();
    if let Some(previous) = previous {
        let extension = previous.join("extended.mod.json");
        if extension.is_file() {
            let old: serde_json::Value =
                serde_json::from_slice(&fs::read(extension).map_err(|error| error.to_string())?)
                    .map_err(|error| error.to_string())?;
            for key in ["targets", "inputReservations"] {
                if let Some(saved) = old.get(key) {
                    value[key] = saved.clone();
                }
            }
            if let Some(settings) = value["settings"].as_object_mut() {
                for (key, definition) in settings {
                    if let Some(saved) = old["settings"].get(key) {
                        let saved = saved.get("value").unwrap_or(saved).clone();
                        if definition.is_object() {
                            definition["value"] = saved;
                        } else {
                            *definition = saved;
                        }
                    }
                }
            }
        }
    }
    shroudforge_loader_config::config::write_json(&path, &value)?;
    shroudforge_package::config::read_manifest_path(root, next)?;
    Ok(())
}

#[cfg(all(test, windows))]
mod configuration_race_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replacement_keeps_settings_saved_after_the_download_was_prepared() {
        let root = tempfile::tempdir().unwrap();
        shroudforge_loader_config::config::initialize_loader_config(root.path()).unwrap();
        let installed = shroudforge_loader_config::paths::mods_dir(root.path()).join("example");
        let downloaded = root.path().join("downloaded");
        for (path, version) in [(&installed, "1.0.0"), (&downloaded, "2.0.0")] {
            fs::create_dir_all(path).unwrap();
            shroudforge_loader_config::config::write_json(
                &path.join("mod.json"),
                &json!({
                    "id":"example", "name":"Example", "version":version
                }),
            )
            .unwrap();
            shroudforge_loader_config::config::write_json(
                &path.join("extended.mod.json"),
                &json!({
                    "schemaVersion":1,"enabled":false,"settings":{"feature":{"value":false}}
                }),
            )
            .unwrap();
        }
        preserve_package_configuration(root.path(), Some(&installed), &downloaded).unwrap();
        let revision =
            shroudforge_package::read_mod_config_revision(root.path(), "example").unwrap();
        shroudforge_package::save_mod_settings(
            root.path(),
            "example",
            &json!({"feature":true}),
            &revision,
        )
        .unwrap();
        replace_catalog_mod(
            root.path(),
            "example",
            &downloaded,
            &installed,
            "example-project",
            "version-2",
        )
        .unwrap();
        let manifest =
            shroudforge_package::config::read_manifest_path(root.path(), &installed).unwrap();
        assert_eq!(manifest.version.to_string(), "2.0.0");
        assert_eq!(manifest.setting_values["feature"], true);
        assert!(!manifest.enabled);
    }
}
