use sha2::{Digest, Sha256};
use shroudforge_updater::{self as updater, DesktopHandoff, Platform, ReleasePackage};
use std::{fs, path::Path};

const ID: &str = "com.shroudforge.modloader";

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
