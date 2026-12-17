use crate::validate_update_paths::{mod_relative_path, validate_release_path};
use std::{fs, path::Path};

pub(crate) fn managed_paths(source: &Path) -> Result<Vec<String>, String> {
    let bytes = fs::read(source.join("shroudforge/version.json")).map_err(|e| e.to_string())?;
    let release: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let entries = release["managedPaths"]
        .as_array()
        .ok_or("release has no managedPaths")?;
    let mut paths = Vec::new();
    for entry in entries {
        let relative = entry.as_str().ok_or("invalid managed path")?;
        let path = validate_release_path(relative)?;
        // New releases list files, never whole mod/config directories.
        if !source.join(path).is_file() {
            return Err(format!("managed path is not a file: {relative}"));
        }
        paths.push(relative.to_owned());
    }
    paths.sort();
    paths.dedup();
    if !paths.iter().any(|p| p == "shroudforge/version.json") {
        return Err("release must manage shroudforge/version.json".into());
    }
    Ok(paths)
}

pub(crate) fn obsolete_managed_paths(
    target: &Path,
    current: &[String],
) -> Result<Vec<String>, String> {
    let version_path = target.join("shroudforge/version.json");
    if !version_path.is_file() {
        return Ok(Vec::new());
    }
    let release: serde_json::Value =
        serde_json::from_slice(&fs::read(&version_path).map_err(|error| error.to_string())?)
            .map_err(|error| format!("installed version manifest is invalid: {error}"))?;
    let entries = release["managedPaths"]
        .as_array()
        .ok_or("installed version has no managedPaths")?;
    let mut obsolete = Vec::new();
    for entry in entries {
        let Some(relative) = entry.as_str() else {
            return Err("installed version has an invalid managed path".into());
        };
        let mod_relative = mod_relative_path(relative);
        let obsolete_mod = mod_relative.is_some();
        let obsolete_updater = relative.eq_ignore_ascii_case("shroudforge/shroudforge-updater.exe");
        // The old standalone launcher is no longer needed by server installs.
        // Client releases still manage the same path as their input helper.
        let obsolete_legacy_launcher = relative.eq_ignore_ascii_case("shroudforge/shroudforge.exe");
        // These were managed root proxy aliases in older ShroudForge releases.
        // Remove them only when the installed manifest proves ShroudForge owned them.
        let obsolete_bootstrap_alias = ["winmm.dll", "dinput8.dll"]
            .iter()
            .any(|path| relative.eq_ignore_ascii_case(path));
        // These runtime libraries are now statically linked into dbghelp.dll.
        // Remove them only when the installed manifest proves ShroudForge owned them.
        let obsolete_runtime_component = [
            "shroudforge/shroudforge-runtime.dll",
            "shroudforge/kfc-runtime.dll",
        ]
        .iter()
        .any(|path| relative.eq_ignore_ascii_case(path));
        if (!obsolete_mod
            && !obsolete_updater
            && !obsolete_legacy_launcher
            && !obsolete_bootstrap_alias
            && !obsolete_runtime_component)
            || current
                .iter()
                .any(|path| path.eq_ignore_ascii_case(relative))
        {
            continue;
        }
        if obsolete_mod {
            let mod_relative = mod_relative.unwrap_or_default();
            let path = Path::new(mod_relative);
            if mod_relative.is_empty()
                || relative.contains('\\')
                || relative.contains(':')
                || !path
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_)))
            {
                return Err(format!("unsafe installed managed path: {relative}"));
            }
        }
        obsolete.push(relative.to_owned());
    }
    obsolete.sort();
    obsolete.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    Ok(obsolete)
}

/// Recheck the target and file digests at commit, including resumed installations.
pub(crate) fn validate_package(root: &Path, source: &Path) -> Result<(), String> {
    validate_package_for_legacy_migration(root, source, false)
}

pub(crate) fn validate_package_for_legacy_migration(
    root: &Path,
    source: &Path,
    migrate_legacy: bool,
) -> Result<(), String> {
    use shroudforge_release_feed::Package;
    let manifest: serde_json::Value = serde_json::from_slice(
        &fs::read(source.join("shroudforge/version.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let installed_package = crate::fetch_system_release::installation_package(root)?;
    let legacy_target = if shroudforge_loader_config::paths::is_dedicated_server(root) {
        "server"
    } else {
        "client"
    };
    let role = match installed_package {
        Package::Legacy
            if migrate_legacy
                && crate::has_migratable_legacy_manifest(root)
                && manifest["package"] == legacy_target =>
        {
            legacy_target
        }
        Package::Legacy if !migrate_legacy && manifest.get("package").is_none() => return Ok(()),
        Package::Legacy => return Err("Legacy package migration was not authorized".into()),
        Package::Client => "client",
        Package::Server => "server",
        _ => return Err("Wrong release package for this installation".into()),
    };
    if manifest["package"] != role || manifest["updaterIncluded"] != false {
        return Err("Wrong managed release target".into());
    }
    let paths = managed_paths(source)?;
    if matches!(installed_package, Package::Legacy) && migrate_legacy {
        ensure_legacy_replacement_paths_are_owned(root, source, &manifest, &paths)?;
    }
    let profiles = format!("shroudforge/runtime/profiles/enshrouded/{role}/");
    if !paths.iter().any(|p| p == "dbghelp.dll")
        || !paths
            .iter()
            .any(|p| p.starts_with(&profiles) && p.ends_with(".json"))
    {
        return Err("Missing managed loader or game profile".into());
    }
    for path in paths {
        if path == "shroudforge/version.json" {
            continue;
        }
        if path != "dbghelp.dll"
            && !(role == "client" && path == "shroudforge/shroudforge.exe")
            && path != "shroudforge/licenses/SDL3.txt"
            && !((path.starts_with(&profiles)
                || path.starts_with("shroudforge/runtime/profiles/mod-profiles/"))
                && (path.ends_with(".json") || path.ends_with(".md")))
        {
            return Err(format!("Unexpected managed file: {path}"));
        }
        crate::check_update_cancelled::check_update_cancelled(root)?;
        let expected = manifest["files"][&path]
            .as_str()
            .ok_or_else(|| format!("Release file has no checksum: {path}"))?;
        if !file_matches_digest(&source.join(&path), expected).map_err(|e| e.to_string())? {
            return Err(format!("Modified release file: {path}"));
        }
    }
    Ok(())
}

fn ensure_legacy_replacement_paths_are_owned(
    root: &Path,
    source: &Path,
    release: &serde_json::Value,
    paths: &[String],
) -> Result<(), String> {
    let installed: serde_json::Value = serde_json::from_slice(
        &fs::read(shroudforge_loader_config::paths::version_file(root))
            .map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("installed version manifest is invalid: {error}"))?;
    let owned = installed["managedPaths"]
        .as_array()
        .ok_or("legacy installation has no ownership manifest")?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_ascii_lowercase)
        .collect::<std::collections::HashSet<_>>();
    for relative in paths {
        if relative == "shroudforge/version.json" {
            continue;
        }
        let target = root.join(relative);
        if !target.is_file() || owned.contains(&relative.to_ascii_lowercase()) {
            continue;
        }
        let expected = release["files"][relative.as_str()]
            .as_str()
            .ok_or_else(|| format!("release has no digest for {relative}"))?;
        if !file_matches_digest(&target, expected).map_err(|error| error.to_string())? {
            return Err(format!(
                "Cannot migrate because {relative} exists but is not listed as ShroudForge-managed"
            ));
        }
        if !source.join(relative).is_file() {
            return Err(format!("managed path is missing from package: {relative}"));
        }
    }
    Ok(())
}

pub(crate) fn file_matches_digest(path: &Path, expected: &str) -> std::io::Result<bool> {
    use sha2::{Digest, Sha256};

    let mut file = fs::File::open(path)?;
    let mut digest = Sha256::new();
    std::io::copy(&mut file, &mut digest)?;
    Ok(expected.eq_ignore_ascii_case(&format!("{:x}", digest.finalize())))
}

#[test]
fn server_files_are_verified_before_the_existing_installation_transaction() {
    use serde_json::json;
    use sha2::{Digest, Sha256};

    let root = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    let role = "shroudforge/runtime/profiles/enshrouded/server/profile.json";
    let paths = ["shroudforge/version.json", "dbghelp.dll", role];
    fs::create_dir(root.path().join("shroudforge")).unwrap();
    fs::write(root.path().join("enshrouded_server.exe"), []).unwrap();
    fs::write(root.path().join(paths[0]), br#"{"package":"server"}"#).unwrap();
    fs::create_dir_all(stage.path().join(role).parent().unwrap()).unwrap();
    fs::write(stage.path().join(paths[1]), b"DLL fixture").unwrap();
    fs::write(stage.path().join(paths[2]), b"{}").unwrap();
    let manifest = json!({
        "package": "server", "updaterIncluded": false, "managedPaths": paths,
        "files": {
            (paths[1]): format!("{:x}", Sha256::digest(b"DLL fixture")),
            (paths[2]): format!("{:x}", Sha256::digest(b"{}"))
        }
    });
    fs::write(stage.path().join(paths[0]), manifest.to_string()).unwrap();
    assert!(validate_package(root.path(), stage.path()).is_ok());
    fs::write(stage.path().join(paths[1]), b"another DLL").unwrap();
    assert!(
        validate_package(root.path(), stage.path())
            .unwrap_err()
            .contains("Modified release file")
    );
}

#[test]
fn legacy_installation_requires_explicit_verified_client_migration() {
    use serde_json::json;
    use sha2::{Digest, Sha256};

    let root = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir().unwrap();
    fs::write(root.path().join("enshrouded.exe"), []).unwrap();
    for path in [
        "dbghelp.dll",
        "shroudforge/shroudforge.exe",
        "shroudforge/shroudforge-updater.exe",
    ] {
        let file = root.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, []).unwrap();
    }
    fs::write(
        root.path().join("shroudforge/version.json"),
        br#"{"version":"1.8.5","managedPaths":["dbghelp.dll","shroudforge/shroudforge.exe","shroudforge/shroudforge-updater.exe","shroudforge/version.json"]}"#,
    )
    .unwrap();

    let profile = "shroudforge/runtime/profiles/enshrouded/client/profile.json";
    let paths = ["shroudforge/version.json", "dbghelp.dll", profile];
    fs::create_dir_all(stage.path().join(profile).parent().unwrap()).unwrap();
    fs::write(stage.path().join(paths[1]), b"Managed DLL").unwrap();
    fs::write(stage.path().join(paths[2]), b"{}").unwrap();
    let manifest = json!({
        "package":"client", "updaterIncluded":false, "managedPaths":paths,
        "files":{
            (paths[1]):format!("{:x}", Sha256::digest(b"Managed DLL")),
            (paths[2]):format!("{:x}", Sha256::digest(b"{}"))
        }
    });
    fs::write(stage.path().join(paths[0]), manifest.to_string()).unwrap();

    assert!(validate_package(root.path(), stage.path()).is_err());
    assert!(validate_package_for_legacy_migration(root.path(), stage.path(), true).is_ok());

    let mut wrong_role = manifest.clone();
    wrong_role["package"] = "server".into();
    fs::write(stage.path().join(paths[0]), wrong_role.to_string()).unwrap();
    assert!(validate_package_for_legacy_migration(root.path(), stage.path(), true).is_err());

    wrong_role["package"] = "client".into();
    fs::write(stage.path().join(paths[0]), wrong_role.to_string()).unwrap();
    let legacy_manifest_path = root.path().join("shroudforge/version.json");
    let mut legacy_manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&legacy_manifest_path).unwrap()).unwrap();
    legacy_manifest["managedPaths"] = json!([
        "shroudforge/shroudforge.exe",
        "shroudforge/shroudforge-updater.exe",
        "shroudforge/version.json"
    ]);
    fs::write(legacy_manifest_path, legacy_manifest.to_string()).unwrap();
    assert!(
        validate_package_for_legacy_migration(root.path(), stage.path(), true)
            .unwrap_err()
            .contains("not listed as ShroudForge-managed")
    );
}

#[test]
fn legacy_launcher_is_removed_only_when_not_in_the_new_managed_package() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("shroudforge")).unwrap();
    fs::write(
        root.path().join("shroudforge/version.json"),
        br#"{"managedPaths":["shroudforge/shroudforge.exe","shroudforge/version.json"]}"#,
    )
    .unwrap();
    let obsolete = obsolete_managed_paths(root.path(), &[]).unwrap();
    assert!(
        obsolete
            .iter()
            .any(|path| path == "shroudforge/shroudforge.exe")
    );
    assert!(
        obsolete_managed_paths(root.path(), &["shroudforge/shroudforge.exe".to_owned()])
            .unwrap()
            .is_empty()
    );
}
