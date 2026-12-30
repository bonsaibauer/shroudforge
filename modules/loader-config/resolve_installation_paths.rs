//! Canonical paths for game data and mutable ShroudForge state.
#[path = "read_steam_roots.rs"]
mod read_steam_roots;
pub use read_steam_roots::steam_roots;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const UPDATER_REPLACEMENT_GRACE_SECONDS: u64 = 120;
static UPDATER_MISSING_SINCE: OnceLock<Mutex<HashMap<PathBuf, Instant>>> = OnceLock::new();

fn configured_dir(root: &Path, key: &str) -> Option<PathBuf> {
    let value = crate::config::read_loader(root).ok()?;
    let text = value.pointer(&format!("/paths/{key}"))?.as_str()?;
    storage_path(root, text)
}

/// Resolve stored paths for the native host and its Windows game runtime.
pub fn storage_path(root: &Path, text: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        Some(root.join(text))
    }
    #[cfg(not(windows))]
    {
        if text.starts_with('/') && !text.starts_with("//") {
            return Some(PathBuf::from(text));
        }
        let prefix = root
            .ancestors()
            .find(|dir| dir.file_name().is_some_and(|name| name == "drive_c"))
            .and_then(Path::parent)
            .map(Path::to_owned)
            .or_else(|| proton_prefix(root).filter(|path| path.is_dir()));
        host_game_path(root, prefix.as_deref(), text)
    }
}

/// Steam's game directory and its Proton prefix are separate.
pub fn proton_prefix(root: &Path) -> Option<PathBuf> {
    let steamapps = root
        .parent()
        .filter(|dir| dir.file_name().is_some_and(|name| name == "common"))?
        .parent()?;
    if steamapps.file_name()? != "steamapps" {
        return None;
    }
    let id = if is_dedicated_server(root) {
        "2278520"
    } else {
        "1203620"
    };
    Some(steamapps.join("compatdata").join(id).join("pfx"))
}

#[cfg(not(windows))]
pub fn host_game_path(
    root: &Path,
    prefix: Option<&Path>,
    path: &str,
) -> Option<std::path::PathBuf> {
    let normalized = path.trim_matches('"').replace('\\', "/");
    let path = normalized.strip_prefix("//?/").unwrap_or(&normalized);
    if path.starts_with("//") {
        return None;
    }
    if let Some((drive, tail)) = path.split_once(":/") {
        if drive.len() != 1 || !drive.as_bytes()[0].is_ascii_alphabetic() {
            return None;
        }
        let drive = drive.to_ascii_lowercase();
        let base = prefix
            .map(|prefix| prefix.join("dosdevices").join(format!("{drive}:")))
            .filter(|mapping| mapping.is_dir())
            .or_else(|| match drive.as_str() {
                "z" if prefix.is_none() => Some(Path::new("/").to_owned()),
                "c" => prefix.map(|prefix| prefix.join("drive_c")),
                _ => None,
            })?;
        // A missing drive mapping has no identity on the host.
        return Some(base.join(tail.trim_start_matches('/')));
    }
    Some(root.join(path))
}

pub fn data_dir(root: &Path) -> PathBuf {
    root.join("shroudforge")
}
pub fn backups_dir(root: &Path) -> PathBuf {
    data_dir(root).join("backups")
}
pub fn recycle_bin_dir(root: &Path) -> PathBuf {
    data_dir(root).join("recycle-bin")
}
pub fn updater_jobs_dir(root: &Path) -> PathBuf {
    updates_dir(root).join("jobs")
}
pub fn default_directory(root: &Path, key: &str) -> Option<PathBuf> {
    let data = data_dir(root);
    match key {
        "mods" => Some(root.join("mods")),
        "state" => Some(data),
        "cache" => Some(data.join("cache")),
        "exports" => Some(data.join("exports")),
        "runtime" => Some(data.join("runtime")),
        "logs" => Some(data.join("logs")),
        "updates" => Some(data.join("updates")),
        "ui" => Some(data.join("ui")),
        _ => None,
    }
}
pub fn mods_dir(root: &Path) -> PathBuf {
    // The default matches EML's game-root directory; users can select another
    // location in the Modloader settings.
    configured_dir(root, "mods")
        .or_else(|| default_directory(root, "mods"))
        .unwrap()
}
pub fn cache_dir(root: &Path) -> PathBuf {
    configured_dir(root, "cache")
        .or_else(|| default_directory(root, "cache"))
        .unwrap()
}
pub fn export_dir(root: &Path) -> PathBuf {
    configured_dir(root, "exports").unwrap_or_else(|| default_directory(root, "exports").unwrap())
}
pub fn loader_executable(root: &Path) -> PathBuf {
    data_dir(root).join("shroudforge.exe")
}
pub fn updater_executable(root: &Path) -> PathBuf {
    data_dir(root).join("shroudforge-updater.exe")
}
pub fn updater_available(root: &Path) -> bool {
    let missing_since = UPDATER_MISSING_SINCE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut missing_since = missing_since
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if updater_executable(root).is_file() {
        missing_since.remove(root);
        return true;
    }
    let first_missing_at = *missing_since
        .entry(root.to_path_buf())
        .or_insert_with(Instant::now);
    first_missing_at.elapsed() < Duration::from_secs(UPDATER_REPLACEMENT_GRACE_SECONDS)
}
pub fn shroudforge_program_files_present(root: &Path) -> bool {
    [
        "dbghelp.dll",
        "dinput8.dll",
        "winmm.dll",
        "shroudforge/version.json",
        "shroudforge/shroudforge.exe",
        "shroudforge/shroudforge-updater.exe",
        "shroudforge/shroudforge-runtime.dll",
        "shroudforge/kfc-runtime.dll",
    ]
    .iter()
    .any(|relative| root.join(relative).is_file())
}
pub fn runtime_library(root: &Path) -> PathBuf {
    root.join(crate::dinput8_chain::bootstrap_relative(root))
}
pub fn native_runtime_library(root: &Path) -> PathBuf {
    root.join(crate::dinput8_chain::bootstrap_relative(root))
}
pub fn runtime_profiles_dir(root: &Path) -> PathBuf {
    runtime_dir(root).join("profiles")
}
pub fn mod_profiles_dir(root: &Path) -> PathBuf {
    runtime_profiles_dir(root).join("mod-profiles")
}
pub fn diagnostic_jobs_dir(root: &Path) -> PathBuf {
    runtime_dir(root).join("diagnostics").join("jobs")
}
pub fn startup_asset_lock(root: &Path) -> PathBuf {
    runtime_dir(root).join("startup-assets.lock")
}
/// The Dedicated Server's version check of this player, as the server sent it.
pub fn server_versions_file(root: &Path) -> PathBuf {
    runtime_dir(root).join("server-versions.json")
}
pub fn runtime_dir(root: &Path) -> PathBuf {
    configured_dir(root, "runtime")
        .or_else(|| default_directory(root, "runtime"))
        .unwrap()
}
pub fn config_dir(root: &Path) -> PathBuf {
    data_dir(root).join("config")
}
pub fn loader_config(root: &Path) -> PathBuf {
    config_dir(root).join("modloader-config.json")
}
pub fn remote_server_config(root: &Path) -> PathBuf {
    config_dir(root).join("server-modloader-config.json")
}
pub fn remote_server_game_log(root: &Path) -> PathBuf {
    logs_dir(root).join("enshrouded_server.log")
}
pub fn remote_server_loader_log(root: &Path) -> PathBuf {
    logs_dir(root).join("shroudforge-server.log")
}
pub fn version_file(root: &Path) -> PathBuf {
    data_dir(root).join("version.json")
}
pub fn current_log(root: &Path) -> PathBuf {
    logs_dir(root).join(if is_dedicated_server(root) {
        "shroudforge-server.log"
    } else {
        "shroudforge-client.log"
    })
}

/// Whether this process or installation is a Dedicated Server's.
pub fn is_dedicated_server(root: &Path) -> bool {
    std::env::current_exe().ok().is_some_and(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                [
                    "enshrouded_server.exe",
                    "enshrouded_server",
                    "enshrouded_server.x86_64",
                ]
                .iter()
                .any(|server| name.eq_ignore_ascii_case(server))
            })
    }) || (has_server_binary(root) && !root.join("enshrouded.exe").is_file())
}

pub fn is_game_root(root: &Path) -> bool {
    root.join("enshrouded.exe").is_file() || has_server_binary(root)
}

/// Read the Steam build ID only from metadata for this exact installation.
pub fn steam_game_build(root: &Path) -> Option<u64> {
    if !is_game_root(root) {
        return None;
    }
    let common = root.parent()?;
    let steamapps = common.parent()?;
    if common.file_name()? != "common" || steamapps.file_name()? != "steamapps" {
        return None;
    }
    let app_id = if has_server_binary(root) {
        "2278520"
    } else {
        "1203620"
    };
    let manifest = read_steam_app_manifest(steamapps.parent()?, app_id)?;
    let name = root.file_name()?.to_str()?;
    let matches_installation = if cfg!(windows) {
        manifest.install_dir.eq_ignore_ascii_case(name)
    } else {
        manifest.install_dir == name
    };
    matches_installation.then_some(manifest.build_id).flatten()
}

pub struct SteamAppManifest {
    pub install_dir: String,
    pub build_id: Option<u64>,
}

pub fn read_steam_app_manifest(library: &Path, app_id: &str) -> Option<SteamAppManifest> {
    use std::io::Read;

    let manifest =
        std::fs::File::open(library.join(format!("steamapps/appmanifest_{app_id}.acf"))).ok()?;
    let mut text = String::new();
    manifest.take(256 * 1024).read_to_string(&mut text).ok()?;
    let parsed = keyvalues_parser::parse(&text).ok()?;
    let app = parsed.value.get_obj()?;
    let field = |key| {
        app.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))?
            .1
            .first()?
            .get_str()
    };
    let name = field("installdir")?;
    if field("appid")? != app_id
        || name.contains(['/', '\\', ':'])
        || name.is_empty()
        || matches!(name, "." | "..")
    {
        return None;
    }
    Some(SteamAppManifest {
        install_dir: name.into(),
        build_id: field("buildid").and_then(|id| id.parse().ok()),
    })
}

#[test]
fn steam_build_requires_the_matching_app_and_installation() {
    let temp = tempfile::tempdir().unwrap();
    let steamapps = temp.path().join("steamapps");
    let root = steamapps.join("common").join("EnshroudedServer");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("enshrouded_server.exe"), []).unwrap();
    let manifest = steamapps.join("appmanifest_2278520.acf");
    std::fs::write(
        &manifest,
        r#""AppState" {
        "appid" "2278520"
        "installdir" "EnshroudedServer"
        "buildid" "123456"
    }"#,
    )
    .unwrap();
    assert_eq!(steam_game_build(&root), Some(123456));

    let other = root.with_file_name("OtherServer");
    std::fs::rename(root, &other).unwrap();
    assert_eq!(steam_game_build(&other), None);
}

#[cfg(windows)]
pub fn running_under_wine() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

    static WINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WINE.get_or_init(|| unsafe {
        let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
        !ntdll.is_null() && GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
    })
}

fn has_server_binary(root: &Path) -> bool {
    [
        "enshrouded_server.exe",
        "enshrouded_server",
        "enshrouded_server.x86_64",
    ]
    .iter()
    .any(|name| root.join(name).is_file())
}
pub fn logs_dir(root: &Path) -> PathBuf {
    configured_dir(root, "logs")
        .or_else(|| default_directory(root, "logs"))
        .unwrap()
}
pub fn updates_dir(root: &Path) -> PathBuf {
    configured_dir(root, "updates")
        .or_else(|| default_directory(root, "updates"))
        .unwrap()
}
pub fn ui_data_dir(root: &Path) -> PathBuf {
    configured_dir(root, "ui")
        .or_else(|| default_directory(root, "ui"))
        .unwrap()
}
pub fn state_dir(root: &Path) -> PathBuf {
    configured_dir(root, "state")
        .or_else(|| default_directory(root, "state"))
        .unwrap()
}
pub fn state_file(root: &Path) -> PathBuf {
    state_dir(root).join("state.json")
}
pub fn webview_profile(root: &Path) -> PathBuf {
    ui_data_dir(root).join("webview2-profile")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_packages_are_a_sibling_of_loader_data() {
        let root = Path::new("game");

        assert_eq!(mods_dir(root), root.join("mods"));
        assert_eq!(data_dir(root), root.join("shroudforge"));
    }
}
/// The merged bootstrap owns these exports, even when another proxy owns dinput8.dll.
#[cfg(windows)]
pub fn runtime_module() -> windows_sys::Win32::Foundation::HMODULE {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleExW, GetProcAddress,
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};
    let mut module = std::ptr::null_mut();
    unsafe {
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
            GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            runtime_module as *const () as *const u16, &mut module) == 0
            || GetProcAddress(module, c"ShroudforgeStop".as_ptr().cast()).is_none()
            || GetProcAddress(module, c"KfcRuntimeAbi".as_ptr().cast()).is_none() {
            return std::ptr::null_mut();
        }
    }
    module
}
