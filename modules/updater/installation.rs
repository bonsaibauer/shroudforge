pub use shroudforge_loader_config::paths::is_game_root;
use std::path::{Path, PathBuf};

fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        if let Ok(path) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .and_then(|key| key.get_value::<String, _>("SteamPath"))
        {
            roots.push(PathBuf::from(path.replace('/', "\\")));
        }
        roots.push(
            std::env::var_os("ProgramFiles(x86)")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"))
                .join("Steam"),
        );
        if let Some(dir) = std::env::var_os("ProgramFiles") {
            roots.push(PathBuf::from(dir).join("Steam"));
        }
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for dir in [
            ".local/share/Steam",
            ".steam/steam",
            ".steam/root",
            ".steam/debian-installation",
            ".var/app/com.valvesoftware.Steam/data/Steam",
            "snap/steam/common/.local/share/Steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            "Library/Application Support/Steam",
        ] {
            roots.push(home.join(dir));
        }
        #[cfg(target_os = "macos")]
        for base in std::iter::once(home.join("Library/Application Support/CrossOver/Bottles"))
            .chain(
                std::env::split_paths(&std::env::var_os("CX_BOTTLE_PATH").unwrap_or_default())
                    .filter(|p| p.is_absolute()),
            )
        {
            let Ok(bottles) = base.read_dir() else {
                continue;
            };
            for bottle in bottles.flatten() {
                roots.push(bottle.path().join("drive_c/Program Files (x86)/Steam"));
            }
        }
    }
    roots
}

fn field<'a>(obj: &'a keyvalues_parser::Obj<'_>, key: &str) -> Option<&'a str> {
    obj.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))?
        .1
        .first()?
        .get_str()
}

fn install_dir(library: &Path, id: &str) -> Option<String> {
    shroudforge_loader_config::paths::read_steam_app_manifest(library, id)
        .map(|manifest| manifest.install_dir)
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
    let id = if shroudforge_loader_config::paths::is_dedicated_server(root) {
        "2278520"
    } else {
        "1203620"
    };
    Some(steamapps.join("compatdata").join(id).join("pfx"))
}

pub fn steam_client_matches(root: &Path) -> bool {
    let Some(steamapps) = root.parent().and_then(Path::parent) else {
        return false;
    };
    let Some(library) = steamapps.parent() else {
        return false;
    };
    install_dir(library, "1203620")
        .is_some_and(|name| same_path(root, &steamapps.join("common").join(name)))
}

pub fn crossover_bottle(root: &Path) -> Option<&std::ffi::OsStr> {
    let bottle = root
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "drive_c"))?
        .parent()?;
    bottle
        .join("cxbottle.conf")
        .is_file()
        .then(|| bottle.file_name())
        .flatten()
}

pub fn wine_overrides(current: &str) -> String {
    let mut result = Vec::new();
    for rule in current.split(';').filter(|rule| !rule.trim().is_empty()) {
        let Some((names, flags)) = rule.split_once('=') else {
            result.push(rule.to_owned());
            continue;
        };
        let names = names
            .split(',')
            .filter(|name| {
                !name
                    .trim()
                    .trim_start_matches('*')
                    .eq_ignore_ascii_case("dbghelp")
            })
            .collect::<Vec<_>>();
        if !names.is_empty() {
            result.push(format!("{}={flags}", names.join(",")));
        }
    }
    result.push("dbghelp=n,b".into());
    result.join(";")
}

#[cfg(target_os = "macos")]
pub fn crossover_command(root: &Path, executable: &Path) -> Result<std::process::Command, String> {
    let bottle = crossover_bottle(root).ok_or("Select Enshrouded inside a CrossOver bottle")?;
    let relative = "Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine";
    let runner = std::iter::once(Path::new("/").join(relative))
        .chain(std::env::var_os("HOME").map(|home| PathBuf::from(home).join(relative)))
        .find(|path| path.is_file())
        .ok_or("CrossOver is not installed")?;
    let mut command = std::process::Command::new(runner);
    command
        .arg("--bottle")
        .arg(bottle)
        .arg("--cx-app")
        .arg(executable)
        .current_dir(root)
        .env(
            "WINEDLLOVERRIDES",
            wine_overrides(&std::env::var("WINEDLLOVERRIDES").unwrap_or_default()),
        );
    Ok(command)
}

#[cfg(target_os = "linux")]
pub fn wine_command(root: &Path, executable: &Path) -> Result<std::process::Command, String> {
    if !executable.is_file() {
        return Err("Enshrouded executable is missing from this installation".into());
    }
    let mut command = std::process::Command::new("wine");
    command.current_dir(root).arg(executable).env(
        "WINEDLLOVERRIDES",
        wine_overrides(&std::env::var("WINEDLLOVERRIDES").unwrap_or_default()),
    );
    if std::env::var_os("WINEPREFIX").is_none() {
        let prefix = root
            .ancestors()
            .find(|dir| dir.file_name().is_some_and(|name| name == "drive_c"))
            .and_then(Path::parent)
            .map(Path::to_owned)
            .or_else(|| proton_prefix(root).filter(|path| path.is_dir()));
        if let Some(prefix) = prefix {
            command.env("WINEPREFIX", prefix);
        }
    }
    Ok(command)
}

pub fn server_command(root: &Path) -> Result<std::process::Command, String> {
    if !is_game_root(root) || !shroudforge_loader_config::paths::is_dedicated_server(root) {
        return Err("Select an Enshrouded dedicated server".into());
    }
    let exe = root.join("enshrouded_server.exe");
    #[cfg(windows)]
    {
        if !exe.is_file() {
            return Err("Dedicated server executable is missing".into());
        }
        let mut command = std::process::Command::new(exe);
        command.current_dir(root);
        Ok(command)
    }
    #[cfg(target_os = "macos")]
    return crossover_command(root, &exe);
    #[cfg(target_os = "linux")]
    return wine_command(root, &exe);
}

pub fn start_server(root: &Path) -> Result<std::process::Child, String> {
    #[cfg(target_os = "linux")]
    let _maintenance = crate::scheduled::try_lock(root, ".server-maintenance.lock")?
        .ok_or("Server maintenance is in progress")?;
    let _worker =
        crate::acquire_queue_worker_mutex(root)?.ok_or("Wait for the server update to finish")?;
    if crate::read_update_queue(root)["run"]["state"] == "running" || game_running(root)? {
        return Err("A server or update is already running".into());
    }
    server_command(root)?
        .spawn()
        .map_err(|error| error.to_string())
}

pub(crate) fn validate_server_window(
    config: &serde_json::Value,
) -> Result<(&str, u32, u32), String> {
    let automatic = &config["modules"]["updates"]["automatic"];
    let unit = automatic["serverService"]
        .as_str()
        .filter(|unit| {
            let name = unit.strip_suffix(".service").unwrap_or("");
            name.as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.@".contains(&byte))
                && unit.len() <= 150
        })
        .ok_or("Enter an existing systemd user service ending in .service")?;
    let (begin, end) = automatic["serverWindow"]
        .as_str()
        .and_then(|window| window.split_once('-'))
        .ok_or("Use HH:MM-HH:MM for the maintenance window")?;
    let minutes = |time: &str| {
        let (hours, mins) = time.split_once(':')?;
        if hours.len() != 2 || mins.len() != 2 {
            return None;
        }
        let hours = hours.parse::<u32>().ok()?;
        let mins = mins.parse::<u32>().ok()?;
        (hours < 24 && mins < 60).then_some(hours * 60 + mins)
    };
    let begin = minutes(begin).ok_or("Invalid maintenance start time")?;
    let end = minutes(end)
        .filter(|end| *end != begin)
        .ok_or("Invalid maintenance end time")?;
    Ok((unit, begin, end))
}

#[cfg(target_os = "linux")]
fn user_service(args: &[&str], unit: &str) -> Result<String, String> {
    let output = std::process::Command::new("systemctl")
        .arg("--user")
        .args(args)
        .arg(unit)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "{unit}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Called once by the host's scheduling facility. Approval and execution
/// continue to use the server's ordinary update queue.
pub fn maintain_server(root: &Path) -> Result<serde_json::Value, String> {
    use serde_json::json;
    if !is_game_root(root) || !shroudforge_loader_config::paths::is_dedicated_server(root) {
        return Err("Select an Enshrouded dedicated server directory".into());
    }
    #[cfg(target_os = "linux")]
    let Some(maintenance) = crate::scheduled::try_lock(root, ".server-maintenance.lock")? else {
        return Ok(json!({"applied":false,"reason":"busy"}));
    };
    let config = shroudforge_loader_config::config::read_loader(root)?;
    if config["modules"]["updates"]["enabled"] != true {
        return Ok(json!({"applied":false,"reason":"disabled"}));
    }
    crate::check_due_system_update::check_due_system_update(root);
    crate::check_due_system_update::check_due_server_mod_updates(root);
    #[cfg(not(target_os = "linux"))]
    return Ok(json!({"applied":false,"reason":"manual service control"}));
    #[cfg(target_os = "linux")]
    {
        let queue = crate::read_update_queue(root);
        let Some(approval) = crate::update_queue_storage::approved_server_items(&queue) else {
            return Ok(json!({"applied":false,"reason":"nothing approved"}));
        };
        if queue["run"]["state"] == "running"
            || config["modules"]["updates"]["automatic"]["serverWindow"]
                .as_str()
                .is_none_or(str::is_empty)
        {
            return Ok(json!({"applied":false,"reason":"manual or busy"}));
        }
        let (service, begin, end) = validate_server_window(&config)?;
        let output = std::process::Command::new("date")
            .arg("+%H%M")
            .output()
            .map_err(|error| error.to_string())?;
        let time: u32 = std::str::from_utf8(&output.stdout)
            .ok()
            .and_then(|time| time.trim().parse().ok())
            .filter(|_| output.status.success())
            .ok_or("Could not read the server's local time")?;
        let now = time / 100 * 60 + time % 100;
        let inside = if begin < end {
            (begin..end).contains(&now)
        } else {
            now >= begin || now < end
        };
        if !inside {
            return Ok(json!({"applied":false,"reason":"outside maintenance window"}));
        }
        let service_root = user_service(&["show", "-p", "WorkingDirectory", "--value"], service)?;
        if service_root.is_empty() || !same_path(Path::new(&service_root), root) {
            return Err(
                "The systemd service WorkingDirectory does not match this server folder".into(),
            );
        }
        let state = user_service(&["show", "-p", "ActiveState", "--value"], service)?;
        let restart = state == "active";
        if !matches!(state.as_str(), "active" | "inactive") {
            return Err(format!(
                "{service}: expected an active or inactive service, got {state}"
            ));
        }
        if restart {
            let stop = user_service(&["show", "-p", "ExecStop", "--value"], service)?;
            let signal = user_service(&["show", "-p", "KillSignal", "--value"], service)?;
            if stop.is_empty() && !matches!(signal.as_str(), "2" | "SIGINT") {
                return Err(
                    "Configure a graceful ExecStop or KillSignal=SIGINT for this service".into(),
                );
            }
            user_service(&["stop"], service)?;
        }
        if user_service(&["show", "-p", "ActiveState", "--value"], service)? != "inactive"
            || game_running(root)?
        {
            return Err("The server is still running. No files were changed.".into());
        }
        crate::start_update_queue::start_approved_server_updates(root, &approval)?;
        drop(maintenance);
        if restart {
            user_service(&["start"], service)?;
        }
        Ok(json!({"applied":true,"restarted":restart}))
    }
}

pub fn game_running(root: &Path) -> Result<bool, String> {
    Ok(!crate::scheduled::running_game_processes(root)?.is_empty())
}

pub fn deck_mode() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var("SteamDeck").as_deref() == Ok("1")
            || std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some()
            || std::fs::read_to_string("/sys/devices/virtual/dmi/id/product_name").is_ok_and(
                |name| {
                    matches!(
                        name.trim().to_ascii_lowercase().as_str(),
                        "jupiter" | "galileo"
                    )
                },
            ))
}

pub fn discover() -> Vec<PathBuf> {
    discover_in(steam_roots())
}

fn discover_in(mut libraries: Vec<PathBuf>) -> Vec<PathBuf> {
    for index in 0..libraries.len() {
        for file in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            let Ok(text) = std::fs::read_to_string(libraries[index].join(file)) else {
                continue;
            };
            let Ok(vdf) = keyvalues_parser::parse(&text) else {
                continue;
            };
            let Some(obj) = vdf.value.get_obj() else {
                continue;
            };
            for (key, values) in obj.iter() {
                if key.parse::<u32>().is_err() {
                    continue;
                }
                for value in values {
                    let Some(raw) = value.get_str().or_else(|| field(value.get_obj()?, "path"))
                    else {
                        continue;
                    };
                    let path = PathBuf::from(raw);
                    if path.is_absolute() && !libraries.contains(&path) {
                        libraries.push(path)
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    for (id, name) in [("1203620", "Enshrouded"), ("2278520", "EnshroudedServer")] {
        for library in &libraries {
            let custom = install_dir(library, id);
            for dir in custom.as_deref().into_iter().chain([name]) {
                let path = library.join("steamapps/common").join(dir);
                if is_game_root(&path)
                    && !found.iter().any(|other: &PathBuf| same_path(other, &path))
                {
                    found.push(path);
                }
            }
        }
    }
    found
}

pub fn default_game_root() -> PathBuf {
    discover().into_iter().next().unwrap_or_else(|| {
        steam_roots()
            .into_iter()
            .next()
            .unwrap_or_default()
            .join("steamapps/common/Enshrouded")
    })
}

pub fn suggested_game_picker_folder() -> PathBuf {
    let mut candidate = default_game_root();
    while !candidate.is_dir() && candidate.pop() {}
    candidate
}

#[cfg(windows)]
pub fn choose_root() -> Result<Option<PathBuf>, String> {
    shroudforge_window_management::choose_folder_from(
        "Choose the Enshrouded installation folder",
        Some(&suggested_game_picker_folder()),
    )
}

pub fn same_path(left: &Path, right: &Path) -> bool {
    let left = left.canonicalize().unwrap_or_else(|_| left.to_path_buf());
    let right = right.canonicalize().unwrap_or_else(|_| right.to_path_buf());
    #[cfg(windows)]
    return left
        .to_string_lossy()
        .replace('/', "\\")
        .eq_ignore_ascii_case(&right.to_string_lossy().replace('/', "\\"));
    #[cfg(not(windows))]
    return left == right;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an existing Steam installation with both Enshrouded targets"]
    fn detects_local_steam_client_and_server_read_only() {
        let found = discover();
        for path in &found {
            println!("{}", path.display());
        }
        assert!(
            found
                .iter()
                .any(|root| root.join("enshrouded.exe").is_file())
        );
        assert!(
            found
                .iter()
                .any(|root| root.join("enshrouded_server.exe").is_file())
        );
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn wine_client_and_server_update_only_a_verified_unloaded_mod_while_running() {
        use serde_json::json;
        use std::{
            process::Child,
            time::{Duration, SystemTime, UNIX_EPOCH},
        };

        // Use the host process list, but never start or modify a real game.
        struct FixtureProcess(Child);
        impl Drop for FixtureProcess {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        for executable_name in ["enshrouded.exe", "enshrouded_server.exe"] {
            let fixture = tempfile::tempdir().unwrap();
            let executable = fixture.path().join(executable_name);
            std::fs::write(&executable, []).unwrap();
            shroudforge_loader_config::config::initialize_loader_config(fixture.path()).unwrap();
            let package =
                shroudforge_loader_config::paths::mods_dir(fixture.path()).join("example");
            let downloaded = fixture.path().join("downloaded");
            std::fs::create_dir_all(&package).unwrap();
            std::fs::create_dir(&downloaded).unwrap();
            let manifest =
                json!({"id":"example","name":"Example","version":"1.0.0","enabled":false});
            std::fs::write(package.join("mod.json"), manifest.to_string()).unwrap();
            let mut next = manifest;
            next["version"] = json!("2.0.0");
            std::fs::write(downloaded.join("mod.json"), next.to_string()).unwrap();
            let native_dll = package.join("native.dll");
            std::fs::write(&native_dll, []).unwrap();
            let wine_path = |path: &Path| {
                format!(
                    "Z:{}",
                    path.canonicalize()
                        .unwrap()
                        .display()
                        .to_string()
                        .replace('/', "\\")
                )
            };
            let before_start = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let _server = FixtureProcess(
                std::process::Command::new("/bin/bash")
                    .args(["-c", r#"exec -a "$1" sleep 30"#, "shroudforge-fixture"])
                    .arg(wine_path(&executable))
                    .current_dir(fixture.path())
                    .spawn()
                    .unwrap(),
            );
            // A runtime report must be newer than the running process, not merely
            // recent. Process ages and runtime reports are published in seconds.
            std::thread::sleep(Duration::from_secs(2));

            let check = crate::install_catalog_mod::packages_need_game_exit;
            assert!(!check(fixture.path(), &[]).unwrap());
            assert!(check(fixture.path(), std::slice::from_ref(&package)).unwrap());

            let state_path = shroudforge_loader_config::paths::state_file(fixture.path());
            let publish = |status: &serde_json::Value| {
                shroudforge_loader_config::config::write_json(
                    &state_path,
                    &json!({"schemaVersion":1,"runtime":status}),
                )
                .unwrap();
            };
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let status = json!({
                "pid":128,"running":true,"updatedAt":now,
                "executable":wine_path(&executable),
                "active":[],"loaded":{},"errors":{},"effects":{},"dllPlan":[]
            });
            publish(&status);
            assert!(!check(fixture.path(), std::slice::from_ref(&package)).unwrap());
            let mut older_loader = status.clone();
            older_loader.as_object_mut().unwrap().remove("executable");
            publish(&older_loader);
            assert!(!check(fixture.path(), std::slice::from_ref(&package)).unwrap());
            let other_dll = fixture.path().join("unrelated.dll");
            std::fs::write(&other_dll, []).unwrap();
            let mut unrelated = status.clone();
            unrelated["dllPlan"] = json!([{"path":wine_path(&other_dll)}]);
            publish(&unrelated);
            assert!(!check(fixture.path(), std::slice::from_ref(&package)).unwrap());

            for (field, unsafe_value) in [
                ("active", json!(["example"])),
                ("dllPlan", json!([{"path":wine_path(&native_dll)}])),
                ("updatedAt", json!(before_start)),
                ("executable", json!("Z:/other/enshrouded_server.exe")),
            ] {
                let mut changed = status.clone();
                changed[field] = unsafe_value;
                publish(&changed);
                assert!(
                    check(fixture.path(), std::slice::from_ref(&package)).unwrap(),
                    "{field}"
                );
            }
            let replace = || {
                crate::replace_installed_mod::replace_catalog_mod(
                    fixture.path(),
                    "example",
                    &downloaded,
                    &package,
                    "example-project",
                    "version-2",
                )
            };
            let mut loaded = status.clone();
            loaded["dllPlan"] = json!([{"path":wine_path(&native_dll)}]);
            publish(&loaded);
            assert_eq!(replace().unwrap_err(), "UPDATE_WAITING_FOR_GAME");
            assert!(native_dll.is_file());

            publish(&status);
            replace().unwrap();
            let installed =
                shroudforge_package::config::read_manifest_path(fixture.path(), &package).unwrap();
            assert_eq!(installed.version.to_string(), "2.0.0");
            assert!(!installed.enabled);
        }
    }

    #[test]
    fn wine_launch_paths_preserve_other_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        let bottle = tmp.path().join("Gaming");
        let root = bottle.join("drive_c/Steam/steamapps/common/Enshrouded");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(bottle.join("cxbottle.conf"), []).unwrap();
        assert_eq!(
            crossover_bottle(&root),
            Some(std::ffi::OsStr::new("Gaming"))
        );
        assert_eq!(
            proton_prefix(&root),
            Some(bottle.join("drive_c/Steam/steamapps/compatdata/1203620/pfx"))
        );
        assert_eq!(
            wine_overrides("dxgi=n;*DBGHELP,d3d11=b;winmm=n"),
            "dxgi=n;d3d11=b;winmm=n;dbghelp=n,b"
        );
    }

    #[test]
    fn reads_multiple_libraries_and_rejects_escaping_manifests() {
        let tmp = tempfile::tempdir().unwrap();
        let steam = tmp.path().join("Steam");
        let other = tmp.path().join("Other library");
        let client = other.join("steamapps/common/Custom");
        let server = steam.join("steamapps/common/EnshroudedServer");
        std::fs::create_dir_all(&client).unwrap();
        std::fs::create_dir_all(&server).unwrap();
        std::fs::write(client.join("enshrouded.exe"), []).unwrap();
        std::fs::write(server.join("enshrouded_server.exe"), []).unwrap();
        let path = other.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!(r#""libraryfolders" {{ "1" {{ "path" "{path}" }} }}"#),
        )
        .unwrap();
        let manifest = other.join("steamapps/appmanifest_1203620.acf");
        std::fs::write(
            &manifest,
            r#""AppState" { "appid" "1203620" "installdir" "Custom" }"#,
        )
        .unwrap();
        assert_eq!(
            discover_in(vec![steam.clone(), steam.clone()]),
            vec![client, server.clone()]
        );
        std::fs::write(
            &manifest,
            r#""AppState" { "appid" "1203620" "installdir" "../escape" }"#,
        )
        .unwrap();
        assert_eq!(discover_in(vec![steam]), vec![server]);
    }
}
