use crate::provider_config::ProviderConfig;
use crate::release::Release;

pub fn fetch_latest(provider: &ProviderConfig, current: &str) -> Result<Option<Release>, String> {
    fetch_latest_github(provider, current)
}

pub fn fetch_latest_github(
    provider: &ProviderConfig,
    current: &str,
) -> Result<Option<Release>, String> {
    fetch_with_desktop_installers(provider, current, false).map(|(legacy, _)| legacy)
}

pub(crate) fn fetch_with_desktop_installers(
    provider: &ProviderConfig,
    current: &str,
    include_installers: bool,
) -> Result<
    (
        Option<Release>,
        Vec<shroudforge_release_feed::DesktopInstaller>,
    ),
    String,
> {
    if provider.kind != "github-releases" {
        return Err(format!("unsupported update provider: {}", provider.kind));
    }
    let (release, installers) = shroudforge_release_feed::fetch_with_desktop_installers(
        &provider.base_url,
        &provider.project_id,
        current,
        provider.include_prereleases,
        true,
        include_installers,
    )?;
    let Some(release) = release else {
        return Ok((None, installers));
    };
    let checksum = release
        .checksum
        .ok_or("GitHub release checksum was not fetched")?;
    let (mandatory, notes) = crate::parse_release_notes(&release.body);
    Ok((
        Some(Release {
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
        }),
        installers,
    ))
}
