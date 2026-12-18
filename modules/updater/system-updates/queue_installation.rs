use std::path::Path;

/// Continue the desktop installer with the same verified installation transaction
/// used by ordinary system updates. Never select a different release or downgrade.
pub fn resume_client_installation(
    root: &Path,
    version: &str,
    build: u64,
) -> Result<Option<String>, String> {
    let result = resume_client_installation_inner(root, version, build);
    if let Err(error) = &result
        && crate::read_update_queue(root)["run"]["state"] != "running"
    {
        crate::write_update_status::write_status(root, "error", error);
    }
    result
}

fn resume_client_installation_inner(
    root: &Path,
    version: &str,
    build: u64,
) -> Result<Option<String>, String> {
    if shroudforge_loader_config::paths::is_dedicated_server(root) {
        return Ok(None);
    }
    let legacy = crate::legacy_migration_required(root);
    let installed = crate::installed_release(root);
    if crate::legacy_bridge_required(root) {
        return Err("The legacy ownership manifest is missing. Repair the bridge installation before updating.".into());
    }
    if !legacy && !shroudforge_loader_config::desktop::managed_client(root) {
        return Ok(None);
    }
    let repair = installed.version == version
        && installed.build == build
        && !crate::missing_required_files(root).is_empty();
    if !legacy
        && !repair
        && !crate::is_update_available(&installed.version, installed.build, version, build)
    {
        return Ok(None);
    }
    let queue = crate::read_update_queue(root);
    if queue["run"]["state"] == "running" {
        if let Some(item) = queue["items"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| {
                matches!(item["kind"].as_str(), Some("system" | "installer"))
                    && item["payload"]["baseVersion"] == version
                    && item["payload"]["build"] == build
                    && !matches!(
                        item["state"].as_str(),
                        Some("complete" | "error" | "cancelled")
                    )
            })
        {
            return Ok(item["id"].as_str().map(str::to_owned));
        }
        return Err("Another installation is already running. Wait for it to finish before continuing the client update.".into());
    }
    let release =
        match crate::platform_release(crate::ReleasePackage::Client, true, version, build)? {
            Some(release) => Some(release),
            None => crate::platform_release(crate::ReleasePackage::Client, false, version, build)?,
        }
        .ok_or("The client package matching this desktop installer is unavailable")?;
    let id = format!("installer:install-latest:{}", release.version);
    let item = serde_json::json!({
        "id":id, "kind":"installer", "operation":"install-latest", "title":"ShroudForge",
        "version":release.version, "state":"queued", "selected":true,
        "payload": {"version":release.version, "baseVersion":release.base_version,
            "build":release.build, "downloadUrl":release.download_url, "checksum":release.checksum,
            "releaseUrl":release.release_url, "prerelease":release.prerelease,
            "installerAction":true, "repairRequired":true, "migrateLegacy":legacy,
            "desktopUpdate":false, "waitPid":0}
    });
    crate::start_update_queue_with_item(root, &[id.clone()], true, false, item)?;
    Ok(Some(id))
}

fn latest_installation_item(
    root: &Path,
    package: crate::ReleasePackage,
    current: &str,
    build: Option<u64>,
    repair: bool,
) -> Result<serde_json::Value, String> {
    let config = shroudforge_loader_config::config::read_loader(root)?;
    let mut provider = crate::provider_config::default_system_provider();
    provider.include_prereleases = config
        .pointer("/modules/updates/system/includePrereleases")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let cached = config.pointer("/modules/updates/system/latestRelease");
    let (release, _) = crate::fetch_system_release::fetch_for_installation(
        package,
        &provider,
        current,
        cached.and_then(|release| release["version"].as_str()),
        cached.and_then(|release| release["checksum"].as_str()),
        cached.and_then(|release| release["downloadUrl"].as_str()),
        build,
        None,
    )?
    .ok_or("No compatible ShroudForge release is available for installation.")?;
    if build.is_some_and(|build| {
        crate::is_update_available(&release.base_version, release.build, current, build)
    }) {
        return Err("The installed build is unavailable for repair and the selected channel only offers an older release.".into());
    }
    Ok(serde_json::json!({
        "id":format!("installer:install-latest:{}",release.version),
        "kind":"installer",
        "operation":"install-latest",
        "title":"ShroudForge",
        "version":release.version,
        "state":"queued",
        "selected":true,
        "payload":{
            "version":release.version, "installerAction":true,
            "repairRequired":repair,
            "installedVersion":build.map(|_| current), "installedBuild":build,
            "baseVersion":release.base_version, "build":release.build,
            "downloadUrl":release.download_url, "checksum":release.checksum,
            "releaseUrl":release.release_url, "prerelease":release.prerelease,
            "mandatory":release.mandatory, "message":release.message
        }
    }))
}

pub fn queue_remote_server_installation(
    root: &Path,
    repair: bool,
    version: Option<&str>,
    build: Option<&str>,
) -> Result<String, String> {
    let installed = version.zip(build.and_then(|build| build.parse::<u64>().ok()));
    let mut item = latest_installation_item(
        root,
        crate::ReleasePackage::Server,
        installed.map_or("0.0.0", |(version, _)| version),
        installed.map(|(_, build)| build),
        repair,
    )?;
    item["payload"]["remoteServer"] = true.into();
    let id = item["id"]
        .as_str()
        .ok_or("Missing installation ID")?
        .to_owned();
    crate::enqueue_update_item(root, item)?;
    Ok(id)
}

pub fn queue_latest_installation(root: &Path) -> Result<serde_json::Value, String> {
    if crate::legacy_bridge_required(root) {
        return Err(
            "This legacy installation has no verifiable ShroudForge ownership manifest. Use its installed updater to install or repair bridge release 1.8.6 before migrating with the desktop installer.".into(),
        );
    }
    let installed = crate::installed_release(root);
    let migrate_legacy = crate::legacy_migration_required(root);
    let package = if migrate_legacy {
        if shroudforge_loader_config::paths::is_dedicated_server(root) {
            crate::ReleasePackage::Server
        } else {
            crate::ReleasePackage::Client
        }
    } else {
        crate::fetch_system_release::installation_package(root)?
    };
    let mut item = latest_installation_item(
        root,
        package,
        &installed.version,
        (installed.build > 0).then_some(installed.build),
        shroudforge_loader_config::paths::shroudforge_program_files_present(root),
    )?;
    if migrate_legacy {
        let version = item["version"]
            .as_str()
            .ok_or("Missing legacy migration release version")?;
        item["id"] = format!("installer:migrate-legacy:{version}").into();
        item["operation"] = "migrate-legacy".into();
        item["title"] = "Migrate legacy ShroudForge installation".into();
        item["payload"]["migrateLegacy"] = true.into();
        item["payload"]["repairRequired"] = true.into();
    }
    let id = item["id"].clone();
    if !crate::enqueue_update_item(root, item)? {
        return Err("A ShroudForge installation task for this release is already queued.".into());
    }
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
    let item = latest_installation_item(
        root,
        crate::ReleasePackage::Server,
        &installed.version,
        (installed.build > 0).then_some(installed.build),
        shroudforge_loader_config::paths::shroudforge_program_files_present(root),
    )?;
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
    let repair = shroudforge_loader_config::paths::shroudforge_program_files_present(root);
    crate::start_update_queue_with_item(
        root,
        &[id.clone()],
        true,
        false,
        serde_json::json!({
            "id": id, "kind": "installer", "operation": "install-latest", "title": "ShroudForge",
            "version": tag, "state": "queued", "selected": true,
            "payload": {"localArchive": archive, "version": tag, "baseVersion": version,
                "build": build, "checksum": checksum, "installerAction": true, "repairRequired": repair}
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
