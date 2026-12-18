use sha2::{Digest, Sha256};
use shroudforge_updater::{self as updater, DesktopHandoff, Platform, ReleasePackage};
use std::{fs, path::Path};

const ID: &str = "com.shroudforge.modloader";

pub fn client_installation_complete(root: &Path) -> bool {
    let installed = updater::installed_release(root);
    shroudforge_loader_config::desktop::managed_client(root)
        && option_env!("SHROUDFORGE_DESKTOP_VERSION") == Some(installed.version.as_str())
        && option_env!("SHROUDFORGE_DESKTOP_BUILD").and_then(|value| value.parse::<u64>().ok())
            == Some(installed.build)
        && updater::missing_required_files(root).is_empty()
}

fn resume(root: &Path) -> Result<Option<String>, String> {
    let (Some(version), Some(build)) = (
        option_env!("SHROUDFORGE_DESKTOP_VERSION"),
        option_env!("SHROUDFORGE_DESKTOP_BUILD").and_then(|value| value.parse::<u64>().ok()),
    ) else {
        return Ok(None);
    };
    if updater::legacy_migration_required(root)
        || shroudforge_loader_config::desktop::managed_client(root)
    {
        shroudforge_loader_config::desktop::register_installation(root)?;
    }
    updater::resume_client_installation(root, version, build)
}

pub fn resume_installations(roots: Vec<std::path::PathBuf>) {
    tauri::async_runtime::spawn_blocking(move || {
        for root in roots {
            if let Err(error) = resume(&root) {
                let _ = shroudforge_logging::append(
                    &root,
                    'E',
                    "updater",
                    &format!("Client installation could not continue: {error}"),
                );
            }
        }
    });
}

/// NSIS calls the installed binary before showing its success page. It uses
/// exactly the same worker as the desktop and waits for its verified result.
pub fn finish_installation() -> Result<(), String> {
    if option_env!("SHROUDFORGE_DESKTOP_VERSION").is_none()
        || option_env!("SHROUDFORGE_DESKTOP_BUILD").is_none()
    {
        return Err("The desktop installer has no release identity".into());
    }
    let base = dirs::data_local_dir()
        .ok_or("Missing application data directory")?
        .join(ID);
    let mut roots = updater::installation::discover();
    for (name, field) in [
        ("installations.json", ""),
        ("migration-handoff.json", "roots"),
    ] {
        let path = base.join(name);
        if !path.exists() {
            continue;
        }
        let bytes = fs::read(&path).map_err(|error| error.to_string())?;
        if bytes.len() > 1024 * 1024 {
            return Err("Installation registry is too large".into());
        }
        let value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let items = if field.is_empty() {
            &value
        } else {
            &value[field]
        };
        for item in items.as_array().ok_or("Invalid installation registry")? {
            let path = if field.is_empty() {
                &item["root"]
            } else {
                item
            };
            if let Some(path) = path.as_str() {
                let path = std::path::PathBuf::from(path);
                if !field.is_empty()
                    && (!path.is_absolute() || !updater::installation::is_game_root(&path))
                {
                    return Err(format!(
                        "The client installation from the installer handoff is unavailable: {}",
                        path.display()
                    ));
                }
                roots.push(path);
            }
        }
    }
    roots.sort();
    roots.dedup();
    for root in roots {
        if !root.is_absolute()
            || !updater::installation::is_game_root(&root)
            || shroudforge_loader_config::paths::is_dedicated_server(&root)
        {
            continue;
        }
        let Some(id) = resume(&root)? else {
            continue;
        };
        let started = std::time::Instant::now();
        loop {
            let queue = updater::read_update_queue(&root);
            let item = queue["items"]
                .as_array()
                .and_then(|items| items.iter().find(|item| item["id"] == id))
                .ok_or("Client installation task disappeared")?;
            match item["state"].as_str() {
                Some("complete") => {
                    if !client_installation_complete(&root) {
                        return Err(
                            "The client installation did not verify against this desktop release"
                                .into(),
                        );
                    }
                    // The file transaction can finish before its required
                    // after-install jobs. Use their existing idempotent owner.
                    match updater::run_request(
                        &root,
                        &serde_json::json!({"command":"run-post-install-maintenance"}),
                    ) {
                        Ok(_) => {
                            updater::verify_desktop_update(&root, true)?;
                            break;
                        }
                        Err(error) if error.contains("post-install maintenance was deferred") => {}
                        Err(error) => return Err(error),
                    }
                }
                Some("error" | "cancelled") => {
                    return Err(item["message"]
                        .as_str()
                        .unwrap_or("Client installation failed")
                        .into());
                }
                _ => {}
            }
            if started.elapsed() > std::time::Duration::from_secs(30 * 60) {
                return Err("Client installation is still pending. Close the game and continue in ShroudForge Desktop.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    Ok(())
}

fn platform() -> Platform {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "aarch64") => Platform::WindowsArm64,
        ("windows", _) => Platform::WindowsX64,
        ("macos", _) => Platform::MacUniversal,
        (_, "aarch64") => Platform::LinuxArm64,
        _ => Platform::LinuxX64,
    }
}

fn verified(path: &Path, expected: &str) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).is_ok() && format!("{:x}", hash.finalize()) == expected
}

pub fn register() {
    // A package managed by apt/dpkg gets the app update through the distribution.
    if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_none() {
        return;
    }
    if let (Some(version), Some(build)) = (
        option_env!("SHROUDFORGE_DESKTOP_VERSION"),
        option_env!("SHROUDFORGE_DESKTOP_BUILD").and_then(|value| value.parse::<u64>().ok()),
    ) {
        updater::register_desktop_update(prepare, version, build, platform());
    }
}

fn prepare(root: &Path, request: &serde_json::Value) -> Result<Option<DesktopHandoff>, String> {
    if request["desktopUpdate"] == false {
        return Ok(None);
    }
    let (Some(version), Some(build)) = (
        option_env!("SHROUDFORGE_DESKTOP_VERSION"),
        option_env!("SHROUDFORGE_DESKTOP_BUILD"),
    ) else {
        return Ok(None);
    };
    let Some(base) = request["baseVersion"].as_str() else {
        return Ok(None);
    };
    let number = request["build"].as_u64().ok_or("Missing desktop build")?;
    if !updater::is_update_available(
        version,
        build.parse().map_err(|_| "Invalid desktop build")?,
        base,
        number,
    ) {
        return Ok(None);
    }
    // A distribution package is owned by the package manager.
    #[cfg(target_os = "linux")]
    let Some(image) = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from) else {
        return Ok(None);
    };
    let package = ReleasePackage::Desktop(platform());
    let Some(release) =
        updater::platform_release(package, request["prerelease"] == true, base, number)?
    else {
        // A missing app installer must never prevent an independent client ZIP update.
        return Ok(None);
    };
    let dir = dirs::data_local_dir()
        .ok_or("Missing application data directory")?
        .join(ID)
        .join("updates");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("desktop.lock"))
        .map_err(|e| e.to_string())?;
    fs2::FileExt::try_lock_exclusive(&lock).map_err(|_| "Desktop update already running")?;
    let path = dir.join(package.file_name(base, number));
    if !verified(&path, &release.checksum) {
        let tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
        updater::download_verified(
            root,
            &release.version,
            &release.download_url,
            &release.checksum,
            tmp.path(),
        )?;
        tmp.persist(&path).map_err(|e| e.to_string())?;
    }
    Ok(Some(Box::new(move || {
        let _lease = lock;
        if !verified(&path, &release.checksum) {
            return Err("Desktop package changed".into());
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            let parent = image.parent().ok_or("Invalid AppImage path")?;
            if !image.is_absolute() || image.is_symlink() || !image.is_file() {
                return Err("Invalid AppImage destination".into());
            }
            let tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
            fs::copy(&path, tmp.path()).map_err(|e| e.to_string())?;
            fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
            if !verified(tmp.path(), &release.checksum) {
                return Err("AppImage copy failed".into());
            }
            let backup = parent.join(format!("ShroudForge-{version}-{build}.AppImage.bak"));
            fs::hard_link(&image, backup).map_err(|e| e.to_string())?;
            tmp.persist(image).map_err(|e| e.to_string())?;
            Ok(())
        }
        #[cfg(windows)]
        {
            let status = std::process::Command::new(path)
                .args(["/P", "/UPDATE", "/R"])
                .status()
                .map_err(|e| format!("Could not start desktop installer: {e}"))?;
            if !status.success() {
                return Err(format!(
                    "Desktop installer failed or was cancelled ({status})."
                ));
            }
            Ok(())
        }
        #[cfg(target_os = "macos")]
        open::that_detached(path).map_err(|e| e.to_string())
    })))
}
