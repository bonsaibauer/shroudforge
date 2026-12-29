use crate::*;
pub(crate) fn headless_check_system_updates(
    root: &std::path::Path,
    mode: crate::update_check::SystemUpdateCheckMode,
) -> Result<String, String> {
    check_target(root, mode, None)
}

pub fn check_remote_release(
    root: &std::path::Path,
    version: Option<&str>,
    build: Option<&str>,
    manual: bool,
) -> Result<String, String> {
    let mode = if manual {
        crate::update_check::SystemUpdateCheckMode::Manual
    } else {
        crate::update_check::SystemUpdateCheckMode::Automatic
    };
    check_target(
        root,
        mode,
        Some(serde_json::json!({"version":version,"build":build})),
    )
}

fn check_target(
    root: &std::path::Path,
    mode: crate::update_check::SystemUpdateCheckMode,
    remote: Option<serde_json::Value>,
) -> Result<String, String> {
    if !crate::update_check::updates_enabled(root) {
        return Err(crate::UPDATE_MODULE_DISABLED_MESSAGE.into());
    }
    let local_repair_required = remote.is_none() && super::refresh_cached_repair_status(root)?;
    let config = shroudforge_loader_config::config::read_loader(root)?;
    let _check_lock = match crate::update_check::begin_system_update_check(root, mode)? {
        crate::update_check::SystemUpdateCheckStart::Started(lock) => lock,
        crate::update_check::SystemUpdateCheckStart::CoolingDown { remaining_seconds } => {
            return Ok(format!(
                "A system update check was attempted recently. The next automatic check is allowed in {remaining_seconds} seconds."
            ));
        }
        crate::update_check::SystemUpdateCheckStart::AlreadyRunning => {
            return Ok("System update check is already running in another process.".into());
        }
        crate::update_check::SystemUpdateCheckStart::Disabled => {
            return Ok("Automatic system update checks are disabled.".into());
        }
    };

    let mut provider = crate::provider_config::default_system_provider();
    provider.include_prereleases = config
        .pointer("/modules/updates/system/includePrereleases")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let version_path = shroudforge_loader_config::paths::version_file(root);
    let current = if remote.is_some() {
        remote.clone()
    } else {
        match std::fs::read(&version_path) {
            Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes).ok(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                return Err(format!(
                    "could not read installed version manifest {}: {error}",
                    version_path.display()
                ));
            }
        }
    };
    let current_version = current
        .as_ref()
        .and_then(|value| value["version"].as_str())
        .unwrap_or(env!("CARGO_PKG_VERSION"));
    let current_build = current
        .as_ref()
        .and_then(|value| value["build"].as_u64())
        .or_else(|| {
            current
                .as_ref()
                .and_then(|value| value["build"].as_str()?.parse().ok())
        })
        .unwrap_or(0);
    let cached_release = config.pointer("/modules/updates/system/latestRelease");
    let package = if remote.is_some() {
        crate::ReleasePackage::Server
    } else {
        crate::fetch_system_release::update_package(root)?
    };
    let client_check = crate::DESKTOP_VERSION
        .get()
        .filter(|_| {
            package == crate::ReleasePackage::Client
                && !local_repair_required
                && !crate::legacy_migration_required(root)
        })
        .map(
            |&(desktop_version, desktop_build, platform)| shroudforge_release_feed::ClientCheck {
                client_build: current_build,
                platform,
                desktop_version,
                desktop_build,
            },
        );
    let result = crate::fetch_system_release::fetch_for_installation(
        package,
        &provider,
        current_version,
        cached_release.and_then(|release| release["version"].as_str()),
        cached_release.and_then(|release| release["checksum"].as_str()),
        cached_release.and_then(|release| release["downloadUrl"].as_str()),
        None,
        client_check,
    )?;
    let Some((release, target)) = result else {
        let checked_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        shroudforge_loader_config::config::update_loader(root, |value| {
            value["modules"]["updates"]["system"]["latestRelease"] = serde_json::Value::Null;
            value["modules"]["updates"]["system"]["lastCheckAt"] = serde_json::json!(checked_at);
            Ok(())
        })?;
        return Ok("No compatible ShroudForge release was found".into());
    };
    let repair_required = if remote.is_some() {
        current.as_ref().is_none_or(|v| !v["version"].is_string())
    } else {
        local_repair_required
    };
    let desktop_only = target == shroudforge_release_feed::UpdateTarget::DesktopOnly;
    let update_available = desktop_only
        || repair_required
        || crate::is_update_available(
            current_version,
            current_build,
            &release.base_version,
            release.build,
        );
    let mandatory = release.mandatory || repair_required;
    let checked_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    shroudforge_loader_config::config::update_loader(root, |value| {
        value["modules"]["updates"]["system"]["lastCheckAt"] = serde_json::json!(checked_at);
        let mut latest = serde_json::json!({
            "version": release.version,
            "baseVersion": release.base_version,
            "build": release.build,
            "downloadUrl": release.download_url,
            "checksum": release.checksum,
            "releaseUrl": release.release_url,
            "message": release.message.chars().take(20_000).collect::<String>(),
            "prerelease": release.prerelease,
            "mandatory": mandatory,
            "repairRequired": repair_required,
            "updateAvailable": update_available,
            "checkedAt": checked_at
        });
        if client_check.is_some() {
            latest["desktopUpdate"] =
                (target != shroudforge_release_feed::UpdateTarget::Package).into();
        }
        if desktop_only {
            latest["desktopOnly"] = true.into();
        }
        if let Some(installed) = &remote {
            latest["remoteServer"] = true.into();
            latest["installedVersion"] = installed["version"].clone();
            latest["installedBuild"] = installed["build"].clone();
        }
        value["modules"]["updates"]["system"]["latestRelease"] = latest;
        Ok(())
    })?;
    if update_available
        && !repair_required
        && config
            .pointer("/modules/updates/automatic/queueUpdates")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true)
    {
        let release = shroudforge_loader_config::config::read_loader(root)?
            .pointer("/modules/updates/system/latestRelease")
            .cloned()
            .ok_or("checked system update result was not saved")?;
        let version = release["version"].as_str().unwrap_or("unknown").to_owned();
        crate::enqueue_system_update(root, release)
            .map_err(|error| format!("could not add the system update to the queue: {error}"))?;
        shroudforge_logging::write_activity(
            root,
            "Updates",
            "Queue system update",
            "Added",
            Some(&version),
            "info",
        );
    }
    Ok(if update_available {
        format!("ShroudForge update {} is available", release.version)
    } else {
        "ShroudForge is up to date".into()
    })
}

#[cfg(windows)]
pub fn startup_check(root: &std::path::Path) -> Result<bool, String> {
    if !crate::update_check::updates_enabled(root) {
        return Ok(false);
    }
    let missing = missing_required_files(root);
    if !missing.is_empty() {
        let detail = format!(
            "Installation requires repair. Missing or invalid files: {}",
            missing.join(", ")
        );
        let _ = shroudforge_logging::append(root, 'E', "updater", &detail);
        scheduled::open_update_window(root).map_err(|error| {
            let error = format!("{detail}. Could not open the repair updater: {error}");
            let _ = shroudforge_logging::append(root, 'E', "updater", &error);
            error
        })?;
        return Ok(true);
    }
    if let Err(error) =
        headless_check_system_updates(root, crate::update_check::SystemUpdateCheckMode::Automatic)
    {
        let _ = shroudforge_logging::append(
            root,
            'W',
            "updater",
            &format!("Startup update check did not complete. Game startup continues: {error}"),
        );
        return Ok(false);
    }

    let release = match shroudforge_loader_config::config::read_loader(root)
        .ok()
        .and_then(|config| {
            config
                .pointer("/modules/updates/system/latestRelease")
                .cloned()
        }) {
        Some(release) if release["updateAvailable"].as_bool() == Some(true) => release,
        _ => return Ok(false),
    };
    if release["mandatory"].as_bool() != Some(true) {
        // Routine results are already persisted and shown in the updater. Do not
        // interrupt game startup with a second optional-update window.
        return Ok(false);
    }
    scheduled::open_update_window(root).map_err(|error| {
        let _ = shroudforge_logging::append(
            root,
            'E',
            "updater",
            &format!("Required startup update window could not be opened: {error}"),
        );
        error
    })?;
    Ok(true)
}
#[cfg(not(windows))]
pub fn startup_check(_: &std::path::Path) -> Result<bool, String> {
    Ok(false)
}
