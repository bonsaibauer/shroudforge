use semver::Version;
use serde::Deserialize;
use std::time::Duration;

pub const GITHUB_API_BASE_URL: &str = "https://api.github.com";
pub const SHROUDFORGE_PROJECT_ID: &str = "bonsaibauer/shroudforge";

#[derive(Clone, Debug)]
pub struct ReleaseMetadata {
    pub target: UpdateTarget,
    pub version: String,
    pub base_version: String,
    pub build: u64,
    pub download_url: String,
    pub checksum: Option<String>,
    pub release_url: String,
    pub body: String,
    pub prerelease: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateTarget {
    Package,
    ClientAndDesktop,
    DesktopOnly,
}

#[derive(Clone, Copy)]
pub struct ClientCheck<'a> {
    pub client_build: u64,
    pub platform: Platform,
    pub desktop_version: &'a str,
    pub desktop_build: u64,
}

#[derive(Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub body: String,
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
pub struct GithubAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    Legacy,
    Client,
    Server,
    Desktop(Platform),
    Cli(Platform),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    WindowsX64,
    WindowsArm64,
    LinuxX64,
    LinuxArm64,
    MacUniversal,
}

impl Package {
    pub fn file_name(self, version: &str, build: u64) -> String {
        let base = format!("shroudforge-{version}-{build}");
        match self {
            Self::Legacy => format!("{base}.zip"),
            Self::Client => format!("client-{base}.zip"),
            Self::Server => format!("server-{base}.zip"),
            Self::Desktop(platform) | Self::Cli(platform) => {
                let (name, installer, cli) = match platform {
                    Platform::WindowsX64 => ("windows-x64", ".exe", ".exe"),
                    Platform::WindowsArm64 => ("windows-arm64", ".exe", ".exe"),
                    Platform::LinuxX64 => ("linux-x64", ".appimage", ""),
                    Platform::LinuxArm64 => ("linux-arm64", ".appimage", ""),
                    Platform::MacUniversal => ("macos-universal", ".dmg", ""),
                };
                if matches!(self, Self::Cli(_)) {
                    format!("cli-{base}-{name}{cli}")
                } else {
                    format!("desktop-{base}-{name}{installer}")
                }
            }
        }
    }

    fn assets(self, assets: &[GithubAsset], version: &str, build: u64) -> Option<(String, String)> {
        let name = self.file_name(version, build);
        let find = |file: &str| {
            let mut matching = assets.iter().filter(|asset| asset.name == file);
            let url = &matching.next()?.browser_download_url;
            (matching.next().is_none() && !url.is_empty()).then(|| url.clone())
        };
        Some((find(&name)?, find(&format!("{name}.sha256"))?))
    }
}

/// Find the newest compatible ShroudForge GitHub release.
///
/// When `include_checksum` is false this performs only the release metadata
/// request. The updater requests the checksum before it accepts a release for
/// installation. The Modloader news fallback only needs release metadata.
pub fn fetch_latest(
    base_url: &str,
    project_id: &str,
    current_version: &str,
    include_prereleases: bool,
    include_checksum: bool,
) -> Result<Option<ReleaseMetadata>, String> {
    fetch_latest_with_cached_checksum(
        base_url,
        project_id,
        current_version,
        include_prereleases,
        include_checksum,
        None,
        None,
        None,
    )
}

/// Find the newest compatible release and reuse its previously verified
/// checksum when the selected release tag has not changed.
pub fn fetch_latest_with_cached_checksum(
    base_url: &str,
    project_id: &str,
    current_version: &str,
    include_prereleases: bool,
    include_checksum: bool,
    cached_version: Option<&str>,
    cached_checksum: Option<&str>,
    cached_download_url: Option<&str>,
) -> Result<Option<ReleaseMetadata>, String> {
    fetch_package(
        Package::Legacy,
        base_url,
        project_id,
        current_version,
        include_prereleases,
        include_checksum,
        cached_version,
        cached_checksum,
        cached_download_url,
    )
}

pub fn fetch_package(
    package: Package,
    base_url: &str,
    project_id: &str,
    current_version: &str,
    include_prereleases: bool,
    include_checksum: bool,
    cached_version: Option<&str>,
    cached_checksum: Option<&str>,
    cached_download_url: Option<&str>,
) -> Result<Option<ReleaseMetadata>, String> {
    fetch_package_preferring_build(
        package,
        base_url,
        project_id,
        current_version,
        include_prereleases,
        include_checksum,
        cached_version,
        cached_checksum,
        cached_download_url,
        None,
        None,
    )
}

pub fn fetch_package_preferring_build(
    package: Package,
    base_url: &str,
    project_id: &str,
    current_version: &str,
    include_prereleases: bool,
    include_checksum: bool,
    cached_version: Option<&str>,
    cached_checksum: Option<&str>,
    cached_download_url: Option<&str>,
    installed_build: Option<u64>,
    client_check: Option<ClientCheck<'_>>,
) -> Result<Option<ReleaseMetadata>, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("ShroudForge/{current_version} (modloader-ui)"))
        .build()
        .map_err(|error| error.to_string())?;
    let url = format!(
        "{}/repos/{}/releases",
        base_url.trim_end_matches('/'),
        project_id.trim_matches('/')
    );
    let installed = installed_build
        .map(|build| (current_version.trim_start_matches('v'), build))
        .filter(|(version, _)| Version::parse(version).is_ok());
    let mut selected = None;
    if let Some((version, build)) = installed {
        // A queued desktop handoff is pinned to one tag. Only repairs may
        // fall back to another compatible build when the tag is missing.
        let desktop = matches!(package, Package::Desktop(_));
        for kind in ["build", "dev"] {
            if desktop && (kind == "dev") != include_prereleases {
                continue;
            }
            let tag_url = format!("{url}/tags/v{version}-{kind}.{build}");
            let release = github_release_json::<GithubRelease>(&client, &tag_url)?;
            selected = select_release(release.as_slice(), package, true, installed)
                .filter(|(release, _)| release.base_version == version && release.build == build);
            if selected.is_some() {
                break;
            }
        }
        if desktop && selected.is_none() {
            return Ok(None);
        }
    }
    if selected.is_none() {
        let releases: Vec<GithubRelease> =
            github_release_json(&client, &format!("{url}?per_page=100"))?.unwrap_or_default();
        selected = match (package, client_check, installed) {
            (Package::Client, Some(check), None) => {
                select_client_update(&releases, include_prereleases, current_version, check)
            }
            _ => select_release(&releases, package, include_prereleases, installed),
        };
    }
    let Some((mut release, checksum_url)) = selected else {
        return Ok(None);
    };
    if include_checksum {
        let cached_checksum = cached_version
            .zip(cached_checksum)
            .filter(|(cached_version, checksum)| {
                *cached_version == release.version
                    && cached_download_url == Some(release.download_url.as_str())
                    && is_sha256(checksum)
            })
            .map(|(_, checksum)| checksum.to_ascii_lowercase());
        release.checksum = Some(match cached_checksum {
            Some(checksum) => checksum,
            None => fetch_checksum(&client, &checksum_url)?,
        });
    }
    Ok(Some(release))
}

fn github_release_json<T: serde::de::DeserializeOwned>(
    client: &reqwest::blocking::Client,
    url: &str,
) -> Result<Option<T>, String> {
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|error| format!("GitHub is unreachable: {error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("GitHub returned HTTP {}", response.status()));
    }
    response
        .json()
        .map(Some)
        .map_err(|error| format!("Invalid GitHub response: {error}"))
}

// A development build can publish either component independently. Keep one
// queue item and one metadata request. Never derive app availability from a ZIP.
fn select_client_update(
    releases: &[GithubRelease],
    prereleases: bool,
    client_version: &str,
    check: ClientCheck<'_>,
) -> Option<(ReleaseMetadata, String)> {
    let mut client = select_release(releases, Package::Client, prereleases, None);
    let desktop = select_release(
        releases,
        Package::Desktop(check.platform),
        prereleases,
        None,
    )
    .filter(|(app, _)| {
        is_update_available(
            check.desktop_version,
            check.desktop_build,
            &app.base_version,
            app.build,
        )
    });
    if let Some((game, _)) = &mut client
        && is_update_available(
            client_version,
            check.client_build,
            &game.base_version,
            game.build,
        )
    {
        if desktop
            .as_ref()
            .is_some_and(|(app, _)| app.version == game.version)
        {
            game.target = UpdateTarget::ClientAndDesktop;
        }
        return client;
    }
    if let Some((mut app, checksum)) = desktop {
        app.target = UpdateTarget::DesktopOnly;
        return Some((app, checksum));
    }
    client
}

fn select_release(
    releases: &[GithubRelease],
    package: Package,
    include_prereleases: bool,
    installed: Option<(&str, u64)>,
) -> Option<(ReleaseMetadata, String)> {
    releases
        .iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            let version = release.tag_name.trim_start_matches('v').to_owned();
            let (base_version, build) = parse_release_tag(&version).ok()?;
            let exact = installed == Some((base_version.as_str(), build));
            if !exact && !include_prereleases && release.prerelease {
                return None;
            }
            let parsed = Version::parse(&base_version).ok()?;
            let (download_url, checksum_url) =
                package.assets(&release.assets, &base_version, build)?;
            let metadata = ReleaseMetadata {
                target: UpdateTarget::Package,
                version,
                base_version,
                build,
                download_url,
                checksum: None,
                release_url: release.html_url.clone(),
                body: release.body.clone(),
                prerelease: release.prerelease,
            };
            Some(((exact, parsed, build), (metadata, checksum_url)))
        })
        .max_by(|left, right| left.0.cmp(&right.0))
        .map(|(_, selected)| selected)
}

fn fetch_checksum(client: &reqwest::blocking::Client, url: &str) -> Result<String, String> {
    let response = client
        .get(url)
        .send()
        .map_err(|error| format!("Could not download GitHub checksum: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub checksum endpoint returned HTTP {}",
            response.status()
        ));
    }
    let checksum = response
        .text()
        .map_err(|error| format!("Could not read GitHub checksum: {error}"))?
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !is_sha256(&checksum) {
        return Err("GitHub release does not contain a valid SHA-256 checksum".into());
    }
    Ok(checksum)
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn parse_release_tag(tag: &str) -> Result<(String, u64), String> {
    let tag = tag.trim_start_matches('v');
    let (version, build) = tag
        .rsplit_once("-build.")
        .or_else(|| tag.rsplit_once("-dev."))
        .ok_or_else(|| format!("Invalid ShroudForge release tag: {tag}"))?;
    Version::parse(version)
        .map_err(|error| format!("Invalid ShroudForge version '{version}': {error}"))?;
    let build = build
        .parse::<u64>()
        .map_err(|_| format!("Invalid ShroudForge build ID: {build}"))?;
    Ok((version.to_owned(), build))
}

pub fn is_update_available(
    current_version: &str,
    current_build: u64,
    latest_version: &str,
    latest_build: u64,
) -> bool {
    let Ok(current) = Version::parse(current_version.trim_start_matches('v')) else {
        return false;
    };
    let Ok(latest) = Version::parse(latest_version.trim_start_matches('v')) else {
        return false;
    };
    latest > current || (latest == current && latest_build > current_build)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_dev_builds_only_offer_existing_packages_on_each_platform() {
        for version in ["1.9.0", "2.10.3"] {
            for platform in [
                Platform::WindowsX64,
                Platform::WindowsArm64,
                Platform::LinuxX64,
                Platform::LinuxArm64,
                Platform::MacUniversal,
            ] {
                let check = ClientCheck {
                    platform,
                    client_build: 11,
                    desktop_version: version,
                    desktop_build: 11,
                };
                let release = |build, packages: &[Package]| {
                    let prerelease = build != 11;
                    let kind = if prerelease { "dev" } else { "build" };
                    GithubRelease {
                        tag_name: format!("v{version}-{kind}.{build}"),
                        draft: false,
                        prerelease,
                        body: String::new(),
                        html_url: String::new(),
                        assets: packages
                            .iter()
                            .flat_map(|package| {
                                let name = package.file_name(version, build);
                                [name.clone(), format!("{name}.sha256")]
                            })
                            .map(|name| GithubAsset {
                                browser_download_url: name.clone(),
                                name,
                            })
                            .collect(),
                    }
                };
                let app = Package::Desktop(platform);
                let mut releases = vec![
                    release(11, &[Package::Client, Package::Server, app]),
                    release(12, &[Package::Client, app]),
                ];
                let choose = |releases: &[GithubRelease], dev, check| {
                    let (selected, _) =
                        select_client_update(releases, dev, version, check).unwrap();
                    (selected.build, selected.target)
                };
                assert_eq!(choose(&releases, false, check), (11, UpdateTarget::Package));
                assert_eq!(
                    choose(&releases, true, check),
                    (12, UpdateTarget::ClientAndDesktop)
                );
                // Removing only the installer checksum also disqualifies the installer.
                releases[1].assets.pop();
                assert_eq!(choose(&releases, true, check), (12, UpdateTarget::Package));
                let installed = ClientCheck {
                    client_build: 12,
                    ..check
                };
                assert_eq!(
                    choose(&releases, true, installed),
                    (12, UpdateTarget::Package)
                );
                releases.push(release(13, &[app]));
                assert_eq!(
                    choose(&releases, true, installed),
                    (13, UpdateTarget::DesktopOnly)
                );
                assert_eq!(
                    select_release(&releases, Package::Server, true, None)
                        .unwrap()
                        .0
                        .build,
                    11
                );
                assert!(select_release(&releases, Package::Cli(platform), true, None).is_none());
            }
        }
    }

    #[test]
    fn repair_prefers_the_installed_package_even_when_a_newer_release_exists() {
        let fixtures = || {
            [
                ("1.9.0-dev.10", Package::Server, true),
                ("1.9.0-build.11", Package::Client, false),
                ("1.9.1-build.12", Package::Server, false),
                ("1.9.2-dev.13", Package::Server, true),
            ]
            .into_iter()
            .map(|(tag, package, prerelease)| {
                let (version, build) = parse_release_tag(tag).unwrap();
                let name = package.file_name(&version, build);
                GithubRelease {
                    tag_name: tag.into(),
                    draft: false,
                    prerelease,
                    body: String::new(),
                    html_url: String::new(),
                    assets: [name.clone(), format!("{name}.sha256")]
                        .into_iter()
                        .map(|name| GithubAsset {
                            browser_download_url: name.clone(),
                            name,
                        })
                        .collect(),
                }
            })
            .collect::<Vec<_>>()
        };
        let (exact, _) =
            select_release(&fixtures(), Package::Server, false, Some(("1.9.0", 10))).unwrap();
        assert_eq!(exact.build, 10);
        let (fallback, _) =
            select_release(&fixtures(), Package::Server, false, Some(("1.9.0", 11))).unwrap();
        assert_eq!(fallback.build, 12);
        let (update, _) = select_release(&fixtures(), Package::Server, true, None).unwrap();
        assert_eq!(update.build, 13);
    }

    #[test]
    fn exact_package_and_checksum_are_independent_of_asset_order() {
        let kinds = [
            Package::Server,
            Package::Client,
            Package::Desktop(Platform::WindowsX64),
            Package::Desktop(Platform::WindowsArm64),
            Package::Desktop(Platform::LinuxX64),
            Package::Desktop(Platform::LinuxArm64),
            Package::Desktop(Platform::MacUniversal),
            Package::Cli(Platform::WindowsX64),
            Package::Cli(Platform::WindowsArm64),
            Package::Cli(Platform::LinuxX64),
            Package::Cli(Platform::LinuxArm64),
            Package::Cli(Platform::MacUniversal),
            Package::Legacy,
        ];
        let mut assets = Vec::new();
        for kind in kinds {
            let name = kind.file_name("1.8.5", 123);
            for file in [name.clone(), format!("{name}.sha256")] {
                assets.push(GithubAsset {
                    name: file.clone(),
                    browser_download_url: file,
                });
            }
        }
        let legacy: Vec<_> = assets
            .iter()
            .filter(|a| a.name.starts_with("shroudforge-") && a.name.ends_with(".zip"))
            .collect();
        assert_eq!(legacy.len(), 1);
        assert_eq!(legacy[0].name, "shroudforge-1.8.5-123.zip");
        for kind in kinds {
            let (file, checksum) = kind.assets(&assets, "1.8.5", 123).unwrap();
            assert_eq!(file, kind.file_name("1.8.5", 123));
            assert_eq!(checksum, format!("{file}.sha256"));
            assert!(kind.assets(&assets, "1.8.5", 124).is_none());
        }
        assets.push(GithubAsset {
            name: assets[0].name.clone(),
            browser_download_url: "ambiguous".into(),
        });
        assert!(Package::Server.assets(&assets, "1.8.5", 123).is_none());
        assets.pop();
        assets.pop();
        assert!(Package::Legacy.assets(&assets, "1.8.5", 123).is_none());
        assert_eq!(
            parse_release_tag("v1.8.5-dev.123").unwrap(),
            parse_release_tag("v1.8.5-build.123").unwrap()
        );
    }
}
