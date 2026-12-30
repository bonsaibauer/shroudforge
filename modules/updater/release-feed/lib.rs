use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub const GITHUB_API_BASE_URL: &str = "https://api.github.com";
pub const SHROUDFORGE_PROJECT_ID: &str = "Shroudtools/shroudforge";

#[derive(Clone, Debug)]
pub struct ReleaseMetadata {
    pub version: String,
    pub base_version: String,
    pub build: u64,
    pub download_url: String,
    pub checksum: Option<String>,
    pub release_url: String,
    pub body: String,
    pub prerelease: bool,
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
    #[serde(default)]
    pub digest: Option<String>,
}

impl GithubAsset {
    pub fn sha256(&self) -> Option<String> {
        let hash = self.digest.as_deref()?.strip_prefix("sha256:")?;
        is_sha256(hash).then(|| hash.to_ascii_lowercase())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopInstaller {
    pub version: String,
    pub name: String,
    pub platform: String,
    pub architecture: String,
    pub format: String,
    pub prerelease: bool,
    #[serde(default)]
    pub checksum: String,
}

const DESKTOP_FORMATS: &[(&str, &str, &str)] = &[
    ("windows", "x64", "exe"),
    ("windows", "arm64", "exe"),
    ("linux", "x64", "appimage"),
    ("linux", "x64", "deb"),
    ("linux", "arm64", "appimage"),
    ("linux", "arm64", "deb"),
    ("macos", "universal", "dmg"),
];

impl DesktopInstaller {
    fn new(
        version: &str,
        build: u64,
        channel: &str,
        platform: &str,
        architecture: &str,
        format: &str,
    ) -> Self {
        Self {
            version: format!("{version}-{channel}.{build}"),
            name: format!(
                "desktop-shroudforge-{version}-{build}-{platform}-{architecture}.{format}"
            ),
            platform: platform.into(),
            architecture: architecture.into(),
            format: format.into(),
            prerelease: channel == "dev",
            checksum: String::new(),
        }
    }

    pub fn can_install(&self) -> bool {
        cfg!(windows) && self.platform == "windows" && self.format == "exe"
    }

    pub fn download_url(&self, repository: &str) -> Result<String, String> {
        let (version, build) = parse_release_tag(&self.version)?;
        let channel = if self.prerelease { "dev" } else { "build" };
        if version != "1.9.0"
            || !DESKTOP_FORMATS.contains(&(&self.platform, &self.architecture, &self.format))
        {
            return Err("Unsupported desktop installer".into());
        }
        let expected = Self::new(
            &version,
            build,
            channel,
            &self.platform,
            &self.architecture,
            &self.format,
        );
        if self.version != expected.version || self.name != expected.name {
            return Err("Desktop installer does not match the selected release".into());
        }
        Ok(format!(
            "https://github.com/{repository}/releases/download/v{}/{}",
            self.version, self.name
        ))
    }
}

pub fn desktop_installer_cache(updates: &Path) -> PathBuf {
    updates.join("desktop-installers.json")
}

pub fn read_desktop_installers(updates: &Path, prereleases: bool) -> Vec<DesktopInstaller> {
    let installers = std::fs::read(desktop_installer_cache(updates))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<DesktopInstaller>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|installer| prereleases || !installer.prerelease)
        .filter(|installer| {
            is_sha256(&installer.checksum) && installer.download_url(SHROUDFORGE_PROJECT_ID).is_ok()
        })
        .collect();
    latest_desktop_installers(installers)
}

fn latest_desktop_installers(installers: Vec<DesktopInstaller>) -> Vec<DesktopInstaller> {
    let mut ranked = installers
        .into_iter()
        .filter_map(|installer| {
            let (_, build) = parse_release_tag(&installer.version).ok()?;
            Some((build, installer))
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(build, installer)| (std::cmp::Reverse(*build), installer.prerelease));
    let mut seen = std::collections::HashSet::new();
    ranked
        .into_iter()
        .map(|(_, installer)| installer)
        .filter(|installer| {
            seen.insert((
                installer.platform.clone(),
                installer.architecture.clone(),
                installer.format.clone(),
            ))
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopInstallerChoice {
    #[serde(flatten)]
    installer: DesktopInstaller,
    can_install: bool,
    recommended: bool,
}

pub fn desktop_installer_choices(updates: &Path, prereleases: bool) -> Vec<DesktopInstallerChoice> {
    let architecture = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    };
    read_desktop_installers(updates, prereleases)
        .into_iter()
        .map(|installer| {
            let can_install = installer.can_install();
            let recommended = can_install && installer.architecture == architecture;
            DesktopInstallerChoice {
                installer,
                can_install,
                recommended,
            }
        })
        .collect()
}

fn desktop_installers(
    releases: &[GithubRelease],
    repository: &str,
    prereleases: bool,
) -> Vec<DesktopInstaller> {
    let mut matched = Vec::new();
    for release in releases
        .iter()
        .filter(|release| !release.draft && (prereleases || !release.prerelease))
    {
        let Ok((version, build)) = parse_release_tag(&release.tag_name) else {
            continue;
        };
        if version != "1.9.0" {
            continue;
        }
        let channel = if release.prerelease { "dev" } else { "build" };
        for &(platform, architecture, format) in DESKTOP_FORMATS {
            let mut installer =
                DesktopInstaller::new(&version, build, channel, platform, architecture, format);
            if release.tag_name != format!("v{}", installer.version) {
                continue;
            }
            let Ok(url) = installer.download_url(repository) else {
                continue;
            };
            let mut assets = release
                .assets
                .iter()
                .filter(|asset| asset.name == installer.name);
            let Some(asset) = assets.next() else { continue };
            if assets.next().is_some() || asset.browser_download_url != url {
                continue;
            }
            if let Some(checksum) = asset.sha256() {
                installer.checksum = checksum;
                matched.push(installer);
            }
        }
    }
    latest_desktop_installers(matched)
}

#[test]
fn desktop_choices_keep_latest_build_per_platform_and_format() {
    let releases = [(10, "build"), (30, "dev"), (20, "build")]
        .into_iter()
        .map(|(build, channel)| {
            let assets = DESKTOP_FORMATS
                .iter()
                .flat_map(|&(platform, architecture, format)| {
                    let installer = DesktopInstaller::new(
                        "1.9.0",
                        build,
                        channel,
                        platform,
                        architecture,
                        format,
                    );
                    let url = installer.download_url(SHROUDFORGE_PROJECT_ID).unwrap();
                    [
                        GithubAsset {
                            name: installer.name.clone(),
                            browser_download_url: url.clone(),
                            digest: Some(format!("sha256:{}", "a".repeat(64))),
                        },
                    ]
                })
                .collect();
            GithubRelease {
                tag_name: format!("v1.9.0-{channel}.{build}"),
                draft: false,
                prerelease: channel == "dev",
                body: String::new(),
                html_url: String::new(),
                assets,
            }
        })
        .collect::<Vec<_>>();
    for (prereleases, expected) in [(false, "1.9.0-build.20"), (true, "1.9.0-dev.30")] {
        let choices = desktop_installers(&releases, SHROUDFORGE_PROJECT_ID, prereleases);
        assert_eq!(choices.len(), DESKTOP_FORMATS.len());
        assert!(
            choices
                .iter()
                .all(|installer| installer.version == expected)
        );
    }
}

#[test]
fn cached_desktop_choices_drop_older_builds_and_invalid_versions() {
    let old = DesktopInstaller::new("1.9.0", 10, "dev", "windows", "x64", "exe");
    let new = DesktopInstaller::new("1.9.0", 20, "dev", "windows", "x64", "exe");
    let mut invalid = old.clone();
    invalid.version = "invalid".into();
    let choices = latest_desktop_installers(vec![old, new.clone(), invalid, new]);
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].version, "1.9.0-dev.20");
}

/// Find the newest compatible ShroudForge GitHub release.
///
/// Asset URLs and SHA-256 digests come from one release metadata request.
/// No package or checksum file is downloaded by a release check.
pub fn fetch_latest(
    base_url: &str,
    project_id: &str,
    current_version: &str,
    include_prereleases: bool,
    include_checksum: bool,
) -> Result<Option<ReleaseMetadata>, String> {
    fetch_with_desktop_installers(
        base_url,
        project_id,
        current_version,
        include_prereleases,
        include_checksum,
        false,
    )
    .map(|(legacy, _)| legacy)
}

pub fn fetch_with_desktop_installers(
    base_url: &str,
    project_id: &str,
    current_version: &str,
    include_prereleases: bool,
    include_checksum: bool,
    include_installers: bool,
) -> Result<(Option<ReleaseMetadata>, Vec<DesktopInstaller>), String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("ShroudForge/{current_version} (modloader-ui)"))
        .build()
        .map_err(|error| error.to_string())?;
    let url = format!(
        "{}/repos/{}/releases?per_page=100",
        base_url.trim_end_matches('/'),
        project_id.trim_matches('/')
    );
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|error| format!("GitHub is unreachable: {error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok((None, Vec::new()));
    }
    if !response.status().is_success() {
        return Err(format!("GitHub returned HTTP {}", response.status()));
    }
    let releases: Vec<GithubRelease> = response
        .json()
        .map_err(|error| format!("Invalid GitHub response: {error}"))?;
    let installers = if include_installers {
        desktop_installers(&releases, project_id, include_prereleases)
    } else {
        Vec::new()
    };
    let mut eligible = releases
        .into_iter()
        .filter(|release| !release.draft && (include_prereleases || !release.prerelease))
        .filter_map(|release| {
            let version = release.tag_name.trim_start_matches('v').to_owned();
            let (base_version, build) = parse_release_tag(&version).ok()?;
            let parsed_version = Version::parse(&base_version).ok()?;
            let archive = release.assets.iter().find(|asset| {
                asset.name.starts_with("shroudforge-") && asset.name.ends_with(".zip")
            })?;
            let checksum = archive.sha256()?;
            let archive_url = archive.browser_download_url.clone();
            Some((
                parsed_version,
                build,
                release,
                archive_url,
                checksum,
                base_version,
                version,
            ))
        })
        .collect::<Vec<_>>();
    eligible.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
    let Some((_, build, release, download_url, checksum, base_version, version)) = eligible.pop()
    else {
        return Ok((None, installers));
    };
    let checksum = include_checksum.then_some(checksum);
    Ok((
        Some(ReleaseMetadata {
            version,
            base_version,
            build,
            download_url,
            checksum,
            release_url: release.html_url,
            body: release.body,
            prerelease: release.prerelease,
        }),
        installers,
    ))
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

#[test]
fn release_checks_read_current_digest_without_checksum_downloads() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for hash in ['a', 'b'] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let size = stream.read(&mut chunk).unwrap();
                assert!(size > 0);
                request.extend_from_slice(&chunk[..size]);
            }
            assert!(
                String::from_utf8_lossy(&request)
                    .starts_with("GET /repos/example/project/releases?per_page=100 ")
            );
            let digest: String = std::iter::repeat_n(hash, 64).collect();
            let body = format!(
                r#"[{{"tag_name":"v1.9.0-build.99","html_url":"https://github.com/example/project/releases/tag/v1.9.0-build.99","assets":[{{"name":"desktop-shroudforge-1.9.0-99-windows-x64.exe","browser_download_url":"https://github.com/example/project/releases/download/v1.9.0-build.99/desktop-shroudforge-1.9.0-99-windows-x64.exe","digest":"sha256:{digest}"}}]}},{{"tag_name":"v1.8.6-build.42","html_url":"https://github.com/example/project/releases/tag/v1.8.6-build.42","assets":[{{"name":"shroudforge-1.8.6-42.zip","browser_download_url":"https://github.com/example/project/releases/download/v1.8.6-build.42/shroudforge-1.8.6-42.zip","digest":"sha256:{digest}"}}]}}]"#
            );
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        }
    });
    for hash in ['a', 'b'] {
        let release = fetch_latest(
            &format!("http://{address}"),
            "example/project",
            "1.8.5",
            false,
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(release.base_version, "1.8.6");
        assert_eq!(
            release.checksum,
            Some(std::iter::repeat_n(hash, 64).collect())
        );
    }
    server.join().unwrap();
}

#[test]
fn asset_digests_require_sha256_and_exact_hash_length() {
    let mut asset = GithubAsset {
        name: "package.zip".into(),
        browser_download_url: "package.zip".into(),
        digest: None,
    };
    for digest in [
        None,
        Some("sha512:abcd".into()),
        Some("sha256:abcd".into()),
        Some(format!("sha256:{}", "g".repeat(64))),
    ] {
        asset.digest = digest;
        assert!(asset.sha256().is_none());
    }
    asset.digest = Some(format!("sha256:{}", "A".repeat(64)));
    assert_eq!(asset.sha256(), Some("a".repeat(64)));
}
