use crate::provider_config::ProviderConfig;
use crate::release::Release;
use shroudforge_release_feed::Package;
use std::path::Path;

/// Existing standalone installations keep their updater until explicitly migrated.
pub(crate) fn installation_package(root: &Path) -> Result<Package, String> {
    #[cfg(windows)]
    let desktop = crate::scheduled::desktop_worker_active();
    #[cfg(not(windows))]
    let desktop = true;
    package_for(root, desktop)
}

/// A verified legacy installation uses the managed package for its next update.
/// Keep its installed identity unchanged until the transaction commits.
pub(crate) fn update_package(root: &Path) -> Result<Package, String> {
    update_package_for(root, crate::legacy_migration_required(root))
}

fn update_package_for(root: &Path, migrate_legacy: bool) -> Result<Package, String> {
    if migrate_legacy {
        Ok(if shroudforge_loader_config::paths::is_dedicated_server(root) {
            Package::Server
        } else {
            Package::Client
        })
    } else {
        installation_package(root)
    }
}

fn package_for(root: &Path, desktop: bool) -> Result<Package, String> {
    let file = shroudforge_loader_config::paths::version_file(root);
    let server = shroudforge_loader_config::paths::is_dedicated_server(root);
    let manifest = match std::fs::read(file) {
        Ok(data) => serde_json::from_slice::<serde_json::Value>(&data).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    if let Some(manifest) = manifest {
        match manifest.get("package") {
            Some(package) if package == "server" && server => return Ok(Package::Server),
            Some(package) if package == "client" && !server => return Ok(Package::Client),
            Some(package) if package == "server" || package == "client" => {
                return Err("Installed package does not match this installation".into());
            }
            None if manifest["version"].is_string() => return Ok(Package::Legacy),
            _ => {}
        }
    }
    if !desktop || root.join("shroudforge/shroudforge-updater.exe").is_file() {
        Ok(Package::Legacy)
    } else if server {
        Ok(Package::Server)
    } else {
        Ok(Package::Client)
    }
}

/// A desktop installation can explicitly convert an older standalone release
/// to the managed client or server package. The old manifest must prove that
/// ShroudForge owned at least one of the files that the new transaction may
/// replace or remove.
pub fn legacy_migration_required(root: &Path) -> bool {
    #[cfg(windows)]
    if !crate::scheduled::desktop_worker_active() {
        return false;
    }

    has_migratable_legacy_manifest(root)
}

/// Identifies an older standalone release that must receive the 1.8.6 bridge
/// update before the desktop installer can safely replace its program files.
pub fn legacy_bridge_required(root: &Path) -> bool {
    if !shroudforge_loader_config::paths::is_game_root(root) || has_migratable_legacy_manifest(root)
    {
        return false;
    }
    let has_program_files =
        shroudforge_loader_config::paths::shroudforge_program_files_present(root);
    let Ok(bytes) = std::fs::read(shroudforge_loader_config::paths::version_file(root)) else {
        return has_program_files;
    };
    let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return has_program_files;
    };
    match manifest.get("package").and_then(serde_json::Value::as_str) {
        Some("client" | "server") => {
            return !manifest["managedPaths"].as_array().is_some_and(|paths| {
                paths.iter().any(|path| {
                    path.as_str()
                        .is_some_and(|path| path.eq_ignore_ascii_case("shroudforge/version.json"))
                })
            });
        }
        Some(_) => return has_program_files,
        None => {}
    }
    manifest["version"].is_string() || has_program_files
}

/// Identifies an old game-root installation whose own manifest proves that
/// ShroudForge owns the program files required for a managed-package migration.
pub fn has_migratable_legacy_manifest(root: &Path) -> bool {
    if !shroudforge_loader_config::paths::is_game_root(root) {
        return false;
    }
    let Ok(bytes) = std::fs::read(shroudforge_loader_config::paths::version_file(root)) else {
        return false;
    };
    let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    if manifest
        .as_object()
        .is_none_or(|manifest| manifest.contains_key("package"))
    {
        return false;
    }
    let Some(version) = manifest["version"].as_str() else {
        return false;
    };
    let Ok(version) = semver::Version::parse(version.trim_start_matches('v')) else {
        return false;
    };
    let current_version = option_env!("SHROUDFORGE_DESKTOP_VERSION").unwrap_or("1.9.0");
    let Ok(current) = semver::Version::parse(current_version) else {
        return false;
    };
    if version > current {
        return false;
    }
    let Some(paths) = manifest["managedPaths"].as_array() else {
        return false;
    };
    let proves_owned_program_file = [
        "dbghelp.dll",
        "winmm.dll",
        "dinput8.dll",
        "shroudforge/shroudforge.exe",
        "shroudforge/shroudforge-updater.exe",
        "shroudforge/shroudforge-runtime.dll",
        "shroudforge/kfc-runtime.dll",
    ]
    .into_iter()
    .any(|relative| {
        paths.iter().any(|path| {
            path.as_str()
                .is_some_and(|path| path.eq_ignore_ascii_case(relative))
        }) && root.join(relative).is_file()
    });
    proves_owned_program_file
        && paths.iter().any(|path| {
            path.as_str()
                .is_some_and(|path| path.eq_ignore_ascii_case("shroudforge/version.json"))
        })
}

#[test]
fn desktop_uses_the_matching_package_and_preserves_standalone_installs() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("enshrouded.exe"), []).unwrap();
    assert_eq!(package_for(root, true).unwrap(), Package::Client);
    assert_eq!(package_for(root, false).unwrap(), Package::Legacy);
    std::fs::rename(
        root.join("enshrouded.exe"),
        root.join("enshrouded_server.exe"),
    )
    .unwrap();
    assert_eq!(package_for(root, true).unwrap(), Package::Server);
    std::fs::create_dir(root.join("shroudforge")).unwrap();
    let file = root.join("shroudforge/version.json");
    std::fs::write(&file, br#"{"version":"1.8.5"}"#).unwrap();
    assert_eq!(package_for(root, true).unwrap(), Package::Legacy);
    std::fs::write(&file, b"{").unwrap();
    assert_eq!(package_for(root, true).unwrap(), Package::Server);
    std::fs::write(&file, br#"{"version":"1.9.0","package":null}"#).unwrap();
    assert_eq!(package_for(root, true).unwrap(), Package::Server);
    std::fs::write(root.join("shroudforge/shroudforge-updater.exe"), []).unwrap();
    assert_eq!(package_for(root, true).unwrap(), Package::Legacy);
    std::fs::remove_file(root.join("shroudforge/shroudforge-updater.exe")).unwrap();
    std::fs::rename(
        root.join("enshrouded_server.exe"),
        root.join("enshrouded.exe"),
    )
    .unwrap();
    std::fs::write(root.join("shroudforge/shroudforge.exe"), []).unwrap();
    assert_eq!(package_for(root, true).unwrap(), Package::Client);
    std::fs::rename(
        root.join("enshrouded.exe"),
        root.join("enshrouded_server.exe"),
    )
    .unwrap();
    std::fs::write(&file, br#"{"package":"server"}"#).unwrap();
    assert_eq!(package_for(root, false).unwrap(), Package::Server);
    std::fs::write(file, br#"{"package":"client"}"#).unwrap();
    assert!(package_for(root, true).is_err());
}

fn write_legacy_installation(root: &Path, version: &str) {
    std::fs::write(root.join("enshrouded.exe"), []).unwrap();
    for path in [
        "dbghelp.dll",
        "shroudforge/shroudforge.exe",
        "shroudforge/shroudforge-updater.exe",
    ] {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, []).unwrap();
    }
    let manifest = serde_json::json!({
        "version": version,
        "build": 1,
        "updaterIncluded": true,
        "managedPaths": [
            "dbghelp.dll",
            "shroudforge/shroudforge.exe",
            "shroudforge/shroudforge-updater.exe",
            "shroudforge/version.json"
        ]
    });
    std::fs::write(
        root.join("shroudforge/version.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
}

#[test]
fn legacy_manifest_detection_accepts_185_and_the_186_bridge() {
    for version in ["1.8.5", "1.8.6"] {
        let temp = tempfile::tempdir().unwrap();
        write_legacy_installation(temp.path(), version);
        assert!(has_migratable_legacy_manifest(temp.path()), "{version}");
        assert_eq!(package_for(temp.path(), true).unwrap(), Package::Legacy);
        assert_eq!(
            update_package_for(temp.path(), false).unwrap(),
            Package::Legacy
        );
        assert_eq!(
            update_package_for(temp.path(), true).unwrap(),
            Package::Client
        );
        std::fs::rename(
            temp.path().join("enshrouded.exe"),
            temp.path().join("enshrouded_server.exe"),
        )
        .unwrap();
        assert_eq!(package_for(temp.path(), true).unwrap(), Package::Legacy);
        assert_eq!(
            update_package_for(temp.path(), true).unwrap(),
            Package::Server
        );
    }
}

#[test]
fn legacy_manifest_detection_rejects_managed_and_unproven_installations() {
    let temp = tempfile::tempdir().unwrap();
    write_legacy_installation(temp.path(), "1.8.5");
    let manifest_path = temp.path().join("shroudforge/version.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    manifest["package"] = "client".into();
    std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(!has_migratable_legacy_manifest(temp.path()));
    assert!(!legacy_bridge_required(temp.path()));

    manifest.as_object_mut().unwrap().remove("package");
    manifest["managedPaths"] = serde_json::json!(["shroudforge/version.json"]);
    std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(!has_migratable_legacy_manifest(temp.path()));
    assert!(legacy_bridge_required(temp.path()));

    let no_manifest = tempfile::tempdir().unwrap();
    std::fs::write(no_manifest.path().join("enshrouded.exe"), []).unwrap();
    std::fs::write(no_manifest.path().join("dbghelp.dll"), []).unwrap();
    assert!(legacy_bridge_required(no_manifest.path()));
}

pub fn fetch_latest(provider: &ProviderConfig, current: &str) -> Result<Option<Release>, String> {
    fetch_latest_with_cached_checksum(provider, current, None, None, None)
}

pub fn fetch_latest_with_cached_checksum(
    provider: &ProviderConfig,
    current: &str,
    cached_version: Option<&str>,
    cached_checksum: Option<&str>,
    cached_download_url: Option<&str>,
) -> Result<Option<Release>, String> {
    if provider.kind != "github-releases" {
        return Err(format!("unsupported update provider: {}", provider.kind));
    }
    fetch_latest_github_with_cached_checksum(
        provider,
        current,
        cached_version,
        cached_checksum,
        cached_download_url,
    )
}

pub fn fetch_latest_github(
    provider: &ProviderConfig,
    current: &str,
) -> Result<Option<Release>, String> {
    fetch_latest_github_with_cached_checksum(provider, current, None, None, None)
}

pub fn fetch_latest_github_with_cached_checksum(
    provider: &ProviderConfig,
    current: &str,
    cached_version: Option<&str>,
    cached_checksum: Option<&str>,
    cached_download_url: Option<&str>,
) -> Result<Option<Release>, String> {
    fetch_for_package(
        Package::Legacy,
        provider,
        current,
        cached_version,
        cached_checksum,
        cached_download_url,
    )
}

pub(crate) fn fetch_for_package(
    package: Package,
    provider: &ProviderConfig,
    current: &str,
    cached_version: Option<&str>,
    cached_checksum: Option<&str>,
    cached_download_url: Option<&str>,
) -> Result<Option<Release>, String> {
    fetch_for_installation(
        package,
        provider,
        current,
        cached_version,
        cached_checksum,
        cached_download_url,
        None,
        None,
    )
    .map(|selected| selected.map(|(release, _)| release))
}

pub(crate) fn fetch_for_installation(
    package: Package,
    provider: &ProviderConfig,
    current: &str,
    cached_version: Option<&str>,
    cached_checksum: Option<&str>,
    cached_download_url: Option<&str>,
    installed_build: Option<u64>,
    client_check: Option<shroudforge_release_feed::ClientCheck<'_>>,
) -> Result<Option<(Release, shroudforge_release_feed::UpdateTarget)>, String> {
    if provider.kind != "github-releases" {
        return Err(format!("unsupported update provider: {}", provider.kind));
    }
    let Some(release) = shroudforge_release_feed::fetch_package_preferring_build(
        package,
        &provider.base_url,
        &provider.project_id,
        current,
        provider.include_prereleases,
        true,
        cached_version,
        cached_checksum,
        cached_download_url,
        installed_build,
        client_check,
    )?
    else {
        return Ok(None);
    };
    let checksum = release
        .checksum
        .ok_or("GitHub release checksum was not fetched")?;
    let (mandatory, notes) = crate::parse_release_notes(&release.body);
    Ok(Some((
        Release {
            version: release.version,
            base_version: release.base_version,
            build: release.build,
            download_url: release.download_url,
            checksum,
            release_url: Some(release.release_url),
            prerelease: release.prerelease,
            mandatory,
            message: if notes.trim().is_empty() {
                "A new ShroudForge version is available on GitHub.".into()
            } else {
                notes
            },
        },
        release.target,
    )))
}
