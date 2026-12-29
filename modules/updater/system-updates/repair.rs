use std::path::Path;

/// Checks the installed ShroudForge files listed in its version manifest for the repair updater.
/// EML startup and EML asset handling do not use this ShroudForge-specific check.
pub fn missing_required_files(root: &Path) -> Vec<String> {
    let version_manifest = "shroudforge/version.json";
    let manifest = std::fs::read(root.join(version_manifest))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let Some(manifest) = manifest else {
        return vec![version_manifest.into()];
    };
    let Some(entries) = manifest["managedPaths"].as_array() else {
        return vec![version_manifest.into()];
    };
    let Some(mut paths) = entries
        .iter()
        .map(serde_json::Value::as_str)
        .collect::<Option<Vec<_>>>()
    else {
        return vec![version_manifest.into()];
    };
    if paths.is_empty() {
        return vec![version_manifest.into()];
    }

    if !paths.contains(&version_manifest) {
        paths.push(version_manifest);
    }
    if paths
        .iter()
        .any(|path| crate::validate_update_paths::validate_release_path(path).is_err())
    {
        return vec![version_manifest.into()];
    }

    let managed = match manifest.get("package") {
        Some(package) if package == "client" || package == "server" => true,
        Some(_) => return vec![version_manifest.into()],
        None => false,
    };
    if managed && !paths.contains(&"dinput8.dll") && !paths.contains(&"dbghelp.dll") {
        return vec![version_manifest.into()];
    }
    paths
        .into_iter()
        .filter(|path| {
            let installed = crate::validate_update_paths::installed_path(root, path);
            if crate::validate_update_paths::validate_file_path(root, path).is_err()
                || !installed.is_file()
            {
                return true;
            }
            if *path == version_manifest {
                return false;
            }
            match manifest["files"][*path].as_str() {
                Some(digest) => {
                    !crate::read_managed_release_files::file_matches_digest(&installed, digest)
                        .unwrap_or(false)
                }
                None => managed,
            }
        })
        .map(str::to_owned)
        .collect()
}

/// Reuses verified release metadata for repairs without another network check.
/// Returns whether the installed files currently require repair.
pub fn refresh_cached_repair_status(root: &std::path::Path) -> Result<bool, String> {
    if missing_required_files(root).is_empty() {
        return Ok(false);
    }
    let config = shroudforge_loader_config::config::read_loader(root)?;
    let latest = &config["modules"]["updates"]["system"]["latestRelease"];
    if latest.is_object()
        && (latest["repairRequired"].as_bool() != Some(true)
            || latest["mandatory"].as_bool() != Some(true)
            || latest["updateAvailable"].as_bool() != Some(true)
            || latest["desktopOnly"] == true)
    {
        shroudforge_loader_config::config::update_loader(root, |config| {
            let latest = &mut config["modules"]["updates"]["system"]["latestRelease"];
            // An app-only check stores an installer, never a repair ZIP.
            if latest["desktopOnly"] == true {
                *latest = serde_json::Value::Null;
                return Ok(());
            }
            if let Some(latest) = latest.as_object_mut() {
                latest.insert("repairRequired".into(), true.into());
                latest.insert("mandatory".into(), true.into());
                latest.insert("updateAvailable".into(), true.into());
            }
            Ok(())
        })?;
    }
    Ok(true)
}

#[test]
fn repair_detects_modified_managed_files_but_keeps_legacy_manifests_readable() {
    use sha2::{Digest, Sha256};
    use std::fs;

    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("shroudforge")).unwrap();
    let version = root.path().join("shroudforge/version.json");
    let dll = root.path().join("dbghelp.dll");
    let digest = format!("{:x}", Sha256::digest(b"original DLL"));
    let mut manifest = serde_json::json!({
        "version":"1.9.0", "package":"server",
        "managedPaths":["dbghelp.dll", "shroudforge/version.json"],
        "files":{"dbghelp.dll":digest}
    });
    fs::write(&version, manifest.to_string()).unwrap();
    fs::write(&dll, b"original DLL").unwrap();
    assert!(missing_required_files(root.path()).is_empty());
    fs::write(&dll, b"damaged DLL!").unwrap();
    assert_eq!(missing_required_files(root.path()), ["dbghelp.dll"]);
    manifest.as_object_mut().unwrap().remove("package");
    manifest.as_object_mut().unwrap().remove("files");
    fs::write(version, manifest.to_string()).unwrap();
    assert!(missing_required_files(root.path()).is_empty());
}
