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
