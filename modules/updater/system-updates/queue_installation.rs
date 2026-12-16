use std::path::Path;

fn latest_installation_item(
    root: &Path,
    package: crate::ReleasePackage,
    current: &str,
) -> Result<serde_json::Value, String> {
    let config = shroudforge_loader_config::config::read_loader(root)?;
    let mut provider = crate::provider_config::default_system_provider();
    provider.include_prereleases = config
        .pointer("/modules/updates/system/includePrereleases")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let cached = config.pointer("/modules/updates/system/latestRelease");
    let release = crate::fetch_system_release::fetch_for_package(
        package,
        &provider,
        current,
        cached.and_then(|release| release["version"].as_str()),
        cached.and_then(|release| release["checksum"].as_str()),
        cached.and_then(|release| release["downloadUrl"].as_str()),
    )?
    .ok_or("No compatible ShroudForge release is available for installation.")?;
    Ok(serde_json::json!({
        "id":format!("installer:install-latest:{}",release.version),
        "kind":"installer",
        "operation":"install-latest",
        "title":"Install or repair ShroudForge",
        "version":release.version,
        "state":"queued",
        "selected":true,
        "payload":{
            "version":release.version, "installerAction":true,
            "baseVersion":release.base_version, "build":release.build,
            "downloadUrl":release.download_url, "checksum":release.checksum,
            "releaseUrl":release.release_url, "prerelease":release.prerelease,
            "mandatory":release.mandatory, "message":release.message
        }
    }))
}

pub fn queue_remote_server_installation(root: &Path) -> Result<String, String> {
    let mut item = latest_installation_item(root, crate::ReleasePackage::Server, "0.0.0")?;
    item["payload"]["remoteServer"] = true.into();
    let id = item["id"]
        .as_str()
        .ok_or("Missing installation ID")?
        .to_owned();
    crate::enqueue_update_item(root, item)?;
    Ok(id)
}

pub fn queue_latest_installation(root: &Path) -> Result<serde_json::Value, String> {
    let installed = crate::installed_release(root);
    let item = latest_installation_item(
        root,
        crate::fetch_system_release::installation_package(root)?,
        &installed.version,
    )?;
    let queue = crate::read_update_queue(root);
    if queue["items"].as_array().is_some_and(|items| {
        items.iter().any(|existing| {
            matches!(existing["kind"].as_str(), Some("system" | "installer"))
                && existing["version"] == item["version"]
                && !matches!(
                    existing["state"].as_str(),
                    Some("complete" | "cancelled" | "error")
                )
        })
    }) {
        return Err("A ShroudForge installation task for this release is already queued.".into());
    }
    let id = item["id"].clone();
    crate::enqueue_update_item(root, item)?;
    Ok(serde_json::json!({
        "queued":true,
        "id":id,
        "successMessage":"updater.installation.queued"
    }))
}

pub fn start_latest_server_installation(root: &Path) -> Result<serde_json::Value, String> {
    if !crate::installation::is_game_root(root)
        || crate::fetch_system_release::installation_package(root)? != crate::ReleasePackage::Server
    {
        return Err("A managed dedicated server installation is required".into());
    }
    let installed = crate::installed_release(root);
    let item = latest_installation_item(root, crate::ReleasePackage::Server, &installed.version)?;
    let id = item["id"]
        .as_str()
        .ok_or("Missing installer ID")?
        .to_owned();
    let version = item["version"].clone();
    crate::start_update_queue_with_item(root, &[id], true, false, item)?;
    Ok(serde_json::json!({"queued":true,"version":version}))
}

pub fn start_local_server_installation(
    root: &Path,
    archive: &Path,
    checksum: &str,
    version: &str,
    build: u64,
) -> Result<(), String> {
    if !crate::installation::is_game_root(root)
        || crate::fetch_system_release::installation_package(root)? != crate::ReleasePackage::Server
    {
        return Err("A managed dedicated server installation is required".into());
    }
    let tag = format!("{version}-build.{build}");
    crate::parse_release_tag(&tag)?;
    let id = format!("installer:install-latest:{tag}");
    let archive = std::fs::canonicalize(archive).map_err(|e| e.to_string())?;
    crate::start_update_queue_with_item(
        root,
        &[id.clone()],
        true,
        false,
        serde_json::json!({
            "id": id, "kind": "installer", "operation": "install-latest", "title": "ShroudForge",
            "version": tag, "state": "queued", "selected": true,
            "payload": {"localArchive": archive, "version": tag, "baseVersion": version,
                "build": build, "checksum": checksum, "installerAction": true}
        }),
    )
}

pub fn queue_uninstall(
    root: &Path,
    restore_gamefiles: bool,
    remove_mods: bool,
    reset_user_settings: bool,
    purge_data: bool,
) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    {
        if !shroudforge_loader_config::paths::shroudforge_program_files_present(root) {
            return Err("No ShroudForge program files were found in this game folder.".into());
        }
        if restore_gamefiles {
            let target = if root.join("enshrouded_server.exe").is_file() {
                "server"
            } else {
                "client"
            };
            if shroudforge_game_assets::originals::originals_status(root, target)["status"]
                != "ready"
            {
                return Err(
                    "verified original game files are not available for this game build".into(),
                );
            }
        }
        let id = "installer:uninstall";
        let queued = crate::enqueue_update_item(
            root,
            serde_json::json!({
                "id":id,
                "kind":"installer",
                "operation":"uninstall",
                "title":"Uninstall ShroudForge",
                "state":"queued",
                "selected":true,
                "payload":{
                    "restoreGamefiles":restore_gamefiles,
                    "removeMods":remove_mods,
                    "resetUserSettings":reset_user_settings && !purge_data,
                    "purgeData":purge_data
                }
            }),
        )?;
        if !queued {
            return Err("A ShroudForge uninstall task is already queued.".into());
        }
        Ok(serde_json::json!({
            "queued":true,
            "successMessage":"updater.uninstall.queued"
        }))
    }
    #[cfg(not(windows))]
    {
        let _ = (
            root,
            restore_gamefiles,
            remove_mods,
            reset_user_settings,
            purge_data,
        );
        Err("ShroudForge uninstallation is available on Windows only".into())
    }
}
