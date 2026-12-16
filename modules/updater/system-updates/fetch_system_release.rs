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
    match std::fs::read(file) {
        Ok(data) => {
            let value: serde_json::Value =
                serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            match value.get("package").and_then(|v| v.as_str()) {
                Some("server") if server => Ok(Package::Server),
                Some("client") if !server => Ok(Package::Client),
                None => Ok(Package::Legacy),
                _ => Err("Installed package does not match this installation".into()),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !desktop
                || root.join("shroudforge/shroudforge.exe").is_file()
                || root.join("shroudforge/shroudforge-updater.exe").is_file()
            {
                Ok(Package::Legacy)
            } else if server {
                Ok(Package::Server)
            } else {
                Ok(Package::Client)
            }
        }
        Err(e) => Err(e.to_string()),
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
    std::fs::write(&file, b"{}").unwrap();
    assert_eq!(package_for(root, true).unwrap(), Package::Legacy);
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
    if provider.kind != "github-releases" {
        return Err(format!("unsupported update provider: {}", provider.kind));
    }
    let Some(release) = shroudforge_release_feed::fetch_package(
        package,
        &provider.base_url,
        &provider.project_id,
        current,
        provider.include_prereleases,
        true,
        cached_version,
        cached_checksum,
        cached_download_url,
    )?
    else {
        return Ok(None);
    };
    let checksum = release
        .checksum
        .ok_or("GitHub release checksum was not fetched")?;
    let (mandatory, notes) = crate::parse_release_notes(&release.body);
    Ok(Some(Release {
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
    }))
}
