#![cfg_attr(windows, windows_subsystem = "windows")]

mod activation;
mod servers;
mod tools;
mod update;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shroudforge_loader_config::paths::is_dedicated_server;
use shroudforge_modloader_ui::{DesktopAction, DesktopSession};
use shroudforge_updater::installation;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Installation {
    #[serde(default)]
    id: String,
    root: PathBuf,
    server: bool,
    #[serde(default)]
    name: Option<String>,
}

impl Installation {
    fn from_root(root: PathBuf) -> Result<Self, String> {
        let server = is_dedicated_server(&root);
        let session = DesktopSession::open(&root, server)?;
        let name = server
            .then(|| {
                use std::io::Read;
                let file = std::fs::File::open(root.join("enshrouded_server.json")).ok()?;
                let config: Value = serde_json::from_reader(file.take(1024 * 1024)).ok()?;
                config["name"]
                    .as_str()
                    .filter(|name| !name.trim().is_empty())
                    .map(str::to_owned)
            })
            .flatten();
        Ok(Self {
            name,
            id: session.installation_id(),
            root: session.root().to_path_buf(),
            server,
        })
    }
}

#[derive(Default)]
struct Registry {
    entries: Vec<Installation>,
    active: Option<(String, Arc<DesktopSession>)>,
    requested_window: Option<(String, String)>,
}

fn set_runtime_target(root: &std::path::Path, target: &str) -> Result<(), String> {
    shroudforge_loader_config::config::update_loader(root, |config| {
        config["modules"]["modloaderUi"]["remoteTarget"] = target.into();
        Ok(())
    })
}

fn registry_path(window: &WebviewWindow) -> Result<PathBuf, String> {
    Ok(window
        .app_handle()
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("installations.json"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MigrationHandoff {
    #[serde(rename = "schemaVersion")]
    schema_version: u32,
    roots: Vec<PathBuf>,
}

fn import_migration_handoff(
    registry: &std::path::Path,
    entries: &mut Vec<Installation>,
) -> Result<bool, String> {
    let handoff_path = registry.with_file_name("migration-handoff.json");
    let metadata = match std::fs::metadata(&handoff_path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.to_string()),
    };
    if metadata.len() > 64 * 1024 {
        return Err("Migration handoff exceeds the supported size".into());
    }
    let bytes = std::fs::read(&handoff_path).map_err(|error| error.to_string())?;
    if bytes.len() > 64 * 1024 {
        return Err("Migration handoff exceeds the supported size".into());
    }
    let handoff: MigrationHandoff = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Migration handoff is invalid: {error}"))?;
    if handoff.schema_version != 1 || handoff.roots.is_empty() || handoff.roots.len() > 32 {
        return Err("Migration handoff has an unsupported schema or root count".into());
    }

    let mut accepted = false;
    let mut remaining = Vec::new();
    for candidate in handoff.roots {
        if !candidate.is_absolute() {
            continue;
        }
        let Ok(root) = std::fs::canonicalize(&candidate) else {
            remaining.push(candidate);
            continue;
        };
        if !installation::is_game_root(&root) {
            remaining.push(root);
            continue;
        }
        if !is_dedicated_server(&root) {
            shroudforge_updater::verify_desktop_update(&root, true)?;
            if !update::client_installation_complete(&root) {
                remaining.push(root.clone());
            }
        }
        if entries
            .iter()
            .any(|entry| installation::same_path(&entry.root, &root))
        {
            accepted = true;
            continue;
        }
        if !shroudforge_updater::has_migratable_legacy_manifest(&root)
            && !shroudforge_loader_config::desktop::managed_client(&root)
        {
            remaining.push(root);
            continue;
        }
        match Installation::from_root(root.clone()) {
            Ok(entry) => {
                entries.push(entry);
                accepted = true;
            }
            Err(_) => remaining.push(root),
        }
    }
    if !accepted {
        return Ok(false);
    }
    remaining.sort();
    remaining.dedup();
    entries.sort_by_key(|item| item.server);
    shroudforge_loader_config::config::write_json(registry, &json!(entries))?;
    if remaining.is_empty() {
        std::fs::remove_file(handoff_path).map_err(|error| error.to_string())?;
    } else {
        shroudforge_loader_config::config::write_json(
            &handoff_path,
            &json!({"schemaVersion":1,"roots":remaining}),
        )?;
    }
    Ok(true)
}

#[test]
fn desktop_imports_bridge_handoff_and_keeps_unavailable_roots() {
    let temp = tempfile::tempdir().unwrap();
    let registry = temp.path().join("installations.json");
    let handoff_path = temp.path().join("migration-handoff.json");
    let root = temp.path().join("Enshrouded");
    let unavailable_root = temp.path().join("NotMounted");
    std::fs::create_dir_all(root.join("shroudforge")).unwrap();
    std::fs::write(root.join("enshrouded.exe"), []).unwrap();
    std::fs::write(root.join("dbghelp.dll"), []).unwrap();
    std::fs::write(
        root.join("shroudforge/version.json"),
        br#"{"version":"1.8.6","managedPaths":["dbghelp.dll","shroudforge/version.json"]}"#,
    )
    .unwrap();
    let handoff = json!({"schemaVersion":1,"roots":[root, unavailable_root]});
    std::fs::write(&handoff_path, serde_json::to_vec(&handoff).unwrap()).unwrap();

    let mut entries = Vec::new();
    assert!(import_migration_handoff(&registry, &mut entries).unwrap());
    let saved: Vec<Installation> =
        serde_json::from_slice(&std::fs::read(&registry).unwrap()).unwrap();
    assert_eq!(saved.len(), 1);
    assert!(installation::same_path(&saved[0].root, &root));
    let remaining: MigrationHandoff =
        serde_json::from_slice(&std::fs::read(&handoff_path).unwrap()).unwrap();
    assert_eq!(remaining.roots.len(), 2);
    assert!(
        remaining
            .roots
            .iter()
            .any(|entry| installation::same_path(entry, &root))
    );
    assert!(remaining.roots.contains(&unavailable_root));
    assert!(import_migration_handoff(&registry, &mut entries).unwrap());
    assert_eq!(entries.len(), 1);
}

#[tauri::command]
async fn installations(
    window: WebviewWindow,
    registry: State<'_, Mutex<Registry>>,
    add: Option<bool>,
) -> Result<Value, String> {
    let path = registry_path(&window)?;
    let choice = if add == Some(true) {
        #[cfg(windows)]
        let picked = tauri::async_runtime::spawn_blocking(installation::choose_root)
            .await
            .map_err(|e| e.to_string())??;
        #[cfg(not(windows))]
        let picked = window
            .dialog()
            .file()
            .set_directory(installation::suggested_game_picker_folder())
            .blocking_pick_folder()
            .map(|p| p.into_path())
            .transpose()
            .map_err(|e| e.to_string())?;
        picked
    } else {
        None
    };
    let mut state = registry.lock().map_err(|e| e.to_string())?;
    let startup = state.entries.is_empty();
    if startup {
        let saved: Vec<Installation> = if path.exists() {
            serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };
        for root in saved
            .into_iter()
            .map(|item| item.root)
            .chain(installation::discover())
        {
            if installation::is_game_root(&root)
                && !state
                    .entries
                    .iter()
                    .any(|entry| installation::same_path(&entry.root, &root))
            {
                state.entries.push(Installation::from_root(root)?);
            }
        }
        state.entries.sort_by_key(|item| item.server);
    }
    if let Err(error) = import_migration_handoff(&path, &mut state.entries) {
        eprintln!("Could not import legacy ShroudForge installation handoff: {error}");
    }
    if startup {
        for entry in state.entries.iter().filter(|entry| !entry.server) {
            if let Err(error) = shroudforge_updater::verify_desktop_update(&entry.root, false) {
                eprintln!("Could not verify ShroudForge Desktop update: {error}");
            }
        }
    }
    let args: Vec<_> = std::env::args_os().collect();
    let update_result = args.iter().any(|arg| arg == "--update-result");
    let mut selected =
        args.windows(2)
            .find(|pair| update_result && pair[0] == "--root")
            .and_then(|pair| {
                state.entries.iter().find(|entry| {
                    installation::same_path(&entry.root, std::path::Path::new(&pair[1]))
                })
            })
            .map(|entry| entry.id.clone());
    if let Some(request) = window
        .state::<activation::Activation>()
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .take()
    {
        let entry = Installation::from_root(request.root)?;
        selected = Some(entry.id.clone());
        state.requested_window = Some((entry.id.clone(), request.module));
        if !state.entries.iter().any(|current| current.id == entry.id) {
            state.entries.push(entry);
            shroudforge_loader_config::config::write_json(&path, &json!(state.entries))?;
        }
    }
    if let Some(root) = choice {
        if !installation::is_game_root(&root) {
            return Err("The selected folder is not an Enshrouded installation.".into());
        }
        let entry = Installation::from_root(root)?;
        selected = Some(entry.id.clone());
        let index = state
            .entries
            .iter()
            .position(|item| installation::same_path(&item.root, &entry.root))
            .unwrap_or(state.entries.len());
        let mut saved = state.entries.clone();
        if index < saved.len() {
            saved.remove(index);
        }
        saved.insert(0, entry.clone());
        shroudforge_loader_config::config::write_json(&path, &json!(saved))?;
        if index == state.entries.len() {
            state.entries.push(entry);
        }
    }
    let mut entries: Vec<Value> = state.entries.iter().map(|entry| json!(entry)).collect();
    for server in servers::read_servers(window)? {
        entries
            .push(json!({"server":true,"id":server.id(),"root":server.directory,"profile":server}));
    }
    if startup {
        let roots = state
            .entries
            .iter()
            .filter(|entry| !entry.server)
            .map(|entry| entry.root.clone())
            .collect();
        update::resume_installations(roots);
    }
    Ok(json!({"entries":entries, "selected":selected, "updates":update_result}))
}

#[tauri::command]
async fn select_installation(
    window: WebviewWindow,
    registry: State<'_, Mutex<Registry>>,
    id: String,
    p2p: Option<bool>,
) -> Result<Value, String> {
    let mut state = registry.lock().map_err(|e| e.to_string())?;
    let runtime_p2p = p2p.unwrap_or(false);
    let session = if let Some(entry) = state.entries.iter().find(|item| item.id == id) {
        DesktopSession::open(&entry.root, entry.server)?.with_runtime_p2p(runtime_p2p)?
    } else {
        if runtime_p2p {
            return Err("Steam P2P requires a local client installation".into());
        }
        let base = registry_path(&window)?.with_file_name("servers");
        if !servers::read_servers(window.clone())?
            .iter()
            .any(|server| server.id() == id)
        {
            return Err("Unknown server".into());
        }
        DesktopSession::remote_workspace(base, id.clone())?
    };
    if session.installation_id() != id {
        return Err("Installation changed".into());
    }
    if !session.root().join("enshrouded.exe").is_file() && state.requested_window.is_some() {
        return Err("The requested desktop window requires the client installation".into());
    }
    let client_root = session.root().join("enshrouded.exe").is_file();
    let previous_target = if client_root {
        Some(
            shroudforge_loader_config::config::read_loader(session.root())?["modules"]["modloaderUi"]
                ["remoteTarget"]
                .as_str()
                .unwrap_or("client")
                .to_owned(),
        )
    } else {
        None
    };
    let desired_target = if runtime_p2p { "server" } else { "client" };
    let target_changed = previous_target.as_deref().is_some_and(|target| target != desired_target);
    if target_changed {
        set_runtime_target(session.root(), desired_target)?;
    }
    let session = Arc::new(session);
    let snapshot = match desktop_snapshot(&session) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            if target_changed {
                let _ = set_runtime_target(session.root(), previous_target.as_deref().unwrap_or("client"));
            }
            return Err(error);
        }
    };
    if let Some((_, previous)) = &state.active {
        if previous.runtime_p2p() && previous.root() != session.root() {
            set_runtime_target(previous.root(), "client")?;
        }
    }
    if session.root().join("enshrouded.exe").is_file() {
        shroudforge_loader_config::desktop::register_installation(session.root())?;
    }
    if let Some((target, module)) = state.requested_window.take() {
        if target == id {
            if module == "modloaderUi" {
                window
                    .show()
                    .and_then(|()| window.set_focus())
                    .map_err(|error| error.to_string())?;
                shroudforge_loader_config::config::publish_window_visibility(
                    session.root(),
                    &module,
                    true,
                )?;
            } else {
                tools::show(window.app_handle(), session.root(), &id, &module, true)?;
            }
        } else {
            state.requested_window = Some((target, module));
        }
    }
    state.active = Some((id, session));
    Ok(snapshot)
}

#[tauri::command]
async fn host(
    window: WebviewWindow,
    registry: State<'_, Mutex<Registry>>,
    id: String,
    input: Value,
    profile_context: Option<Value>,
) -> Result<Value, String> {
    let session = registry
        .lock()
        .map_err(|e| e.to_string())?
        .active
        .as_ref()
        .filter(|(active, _)| *active == id)
        .map(|(_, session)| session.clone())
        .ok_or("Installation changed")?;
    let worker = session.clone();
    let action = tauri::async_runtime::spawn_blocking(move || -> Result<DesktopAction, String> {
        let _profile = shroudforge_loader_config::client_profiles::acquire(worker.root(), false)?;
        if worker.root().join("enshrouded.exe").is_file()
            && !matches!(
                input["command"].as_str(),
                Some("refresh" | "close" | "minimize" | "maximize" | "drag" | "cursor")
            )
            && profile_context.unwrap_or_else(|| json!({"id":"default","revision":0}))
                != shroudforge_loader_config::client_profiles::identity(
                    &shroudforge_loader_config::config::read_loader(worker.root())?,
                )
        {
            return Err(
                "The client profile changed. Refresh the installation before changing mods.".into(),
            );
        }
        let _telemetry = shroudforge_logging::installation_telemetry_scope(worker.root(), None);
        let action = worker.dispatch(input, |root, request| {
            shroudforge_updater::run_request(root, request)
        })?;
        if let DesktopAction::SaveRequest(action, value) = action {
            let result = shroudforge_save_editor::execute(worker.root(), &action, &value,
                &|| installation::game_running(worker.root()));
            if !shroudforge_save_editor::read_only(&action) {
                shroudforge_logging::write_activity(worker.root(), "Save Editor", &action,
                    if result.is_ok() {"Succeeded"} else {"Failed"}, result.as_ref().err().map(String::as_str),
                    if result.is_ok() {"success"} else {"error"});
            }
            let result = result?;
            return Ok(DesktopAction::Complete(json!({"value":result})));
        }
        Ok(action)
    })
    .await
    .map_err(|e| e.to_string())??;
    if !registry
        .lock()
        .map_err(|e| e.to_string())?
        .active
        .as_ref()
        .is_some_and(|(active, current)| *active == id && Arc::ptr_eq(current, &session))
    {
        return Err("Installation changed".into());
    }
    match action {
        DesktopAction::SaveRequest(..) => return Err("Save request was not handled by the installation worker".into()),
        DesktopAction::SaveDialog(saving, value) => {
            let title = value["title"].as_str().unwrap_or("Enshrouded save files");
            let extension = if value["kind"] == "editorSave" { "ksd" } else { "zip" };
            let mut dialog = window.dialog().file().set_title(title).add_filter(extension, &[extension]);
            if let Some(name) = value["fileName"].as_str() { dialog = dialog.set_file_name(name); }
            let result = if saving { dialog.blocking_save_file() } else { dialog.blocking_pick_file() };
            let path = result.map(|path| path.into_path().map_err(|error| error.to_string())).transpose()?;
            return Ok(json!({"reply":{"value":if saving {json!(path)}else{json!(path.map(|path|vec![path]))}}}));
        }
        DesktopAction::Close => {
            if session.runtime_p2p() {
                set_runtime_target(session.root(), "client")?;
            }
            window.close()
        }
        DesktopAction::ModuleWindow(module, visible) => {
            tools::show(window.app_handle(), session.root(), &id, &module, visible)?;
            return Ok(json!({"reply":{"message":"settings.visibilityRequested"}}));
        }
        DesktopAction::Minimize => window.minimize(),
        DesktopAction::Maximize if window.is_maximized().unwrap_or(false) => window.unmaximize(),
        DesktopAction::Maximize => window.maximize(),
        DesktopAction::Drag => window.start_dragging(),
        DesktopAction::Refresh => {
            #[cfg(target_os = "linux")]
            if std::env::var_os("APPIMAGE").is_some() && {
                let queue = shroudforge_updater::read_update_queue(session.root());
                queue["run"]["state"] != "running"
                    && queue["items"].as_array().is_some_and(|items| {
                        items.iter().any(|item| item["state"] == "awaitingDesktop")
                    })
            } {
                // Keep the current error view available if starting the replacement fails.
                tauri_plugin_single_instance::destroy(window.app_handle());
                let mut child = std::process::Command::new(std::env::var_os("APPIMAGE").unwrap())
                    .args(["--update-result", "--root"])
                    .arg(session.root())
                    .spawn()
                    .map_err(|error| format!("Could not reopen ShroudForge Desktop: {error}"))?;
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                window.app_handle().exit(0);
            }
            return session_snapshot(&registry, id);
        }
        DesktopAction::Event(event) => return Ok(event),
        DesktopAction::Complete(reply) => return Ok(json!({"reply":reply})),
        DesktopAction::BrowseFolder(key) => {
            if let Some(path) = window.dialog().file().blocking_pick_folder() {
                session.save_folder(&key, &path.into_path().map_err(|e| e.to_string())?)?;
                return Ok(json!({"reply":{"message":"settings.pathsSaved"}}));
            }
            return Ok(Value::Null);
        }
        DesktopAction::OpenFolder(path) => {
            open::that_detached(path).map_err(|e| e.to_string())?;
            return Ok(json!({"reply":{"value":null}}));
        }
        DesktopAction::OpenUrl(url) => {
            open::that_detached(url).map_err(|e| e.to_string())?;
            return Ok(Value::Null);
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn session_snapshot(registry: &Mutex<Registry>, id: String) -> Result<Value, String> {
    let session = registry
        .lock()
        .map_err(|e| e.to_string())?
        .active
        .as_ref()
        .filter(|(active, _)| *active == id)
        .map(|(_, session)| session.clone())
        .ok_or("Installation changed")?;
    desktop_snapshot(&session).map(|snapshot| json!({"snapshot":snapshot}))
}

fn desktop_snapshot(session: &DesktopSession) -> Result<Value, String> {
    shroudforge_updater::recover_client_profile_saves(session.root())?;
    let _lease = shroudforge_loader_config::client_profiles::acquire(session.root(), false)?;
    let mut snapshot = session.snapshot()?;
    let root = session.root();
    if installation::is_game_root(root) {
        if !is_dedicated_server(root) {
            snapshot["clientProfiles"] =
                shroudforge_loader_config::client_profiles::snapshot(root)?;
        }
        if !snapshot["release"].is_object() {
            snapshot["release"] = json!({});
        }
        snapshot["release"]["updaterAvailable"] = true.into();
        snapshot["release"]["legacyMigrationRequired"] =
            shroudforge_updater::legacy_migration_required(root).into();
        snapshot["gameRunning"] = installation::game_running(root)?.into();
        snapshot["serverServiceSupported"] =
            (cfg!(target_os = "linux") && is_dedicated_server(root)).into();
        #[cfg(target_os = "linux")]
        if root.join("enshrouded.exe").is_file() {
            snapshot["steamLaunchOptions"] = "WINEDLLOVERRIDES=\"dinput8=n,b\" %command%".into();
        }
    }
    snapshot["deckMode"] = installation::deck_mode().into();
    Ok(snapshot)
}

#[tauri::command]
async fn client_profile(
    registry: State<'_, Mutex<Registry>>,
    id: String,
    action: String,
    profile: String,
    name: String,
) -> Result<Value, String> {
    let session = registry
        .lock()
        .map_err(|error| error.to_string())?
        .active
        .as_ref()
        .filter(|(active, _)| *active == id)
        .map(|(_, session)| session.clone())
        .ok_or("Installation changed")?;
    tauri::async_runtime::spawn_blocking(move || {
        let root = session.root();
        if installation::game_running(root)? {
            return Err("Close the game before changing client profiles".into());
        }
        if shroudforge_updater::read_update_queue(root)["run"]["state"] == "running" {
            return Err("Wait for the update queue before changing client profiles".into());
        }
        shroudforge_updater::ensure_gamefiles_restore_idle(root)?;
        shroudforge_updater::change_client_profile(root, &action, &profile, &name)?;
        desktop_snapshot(&session)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn start_game(registry: State<'_, Mutex<Registry>>, id: String) -> Result<(), String> {
    let registry = registry.lock().map_err(|e| e.to_string())?;
    let session = registry
        .active
        .as_ref()
        .filter(|(active, _)| active == &id)
        .map(|(_, session)| session)
        .ok_or("Installation changed")?;
    let root = session.root();
    if is_dedicated_server(root) {
        if installation::game_running(root)? {
            return Ok(());
        }
        let mut child = installation::start_server(root)?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        return Ok(());
    }
    if !root.join("enshrouded.exe").is_file() {
        return Err("Select the Enshrouded client".into());
    }
    if installation::game_running(root)? {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        let mut child = installation::crossover_command(root, &root.join("enshrouded.exe"))?
            .spawn()
            .map_err(|error| error.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        if installation::steam_client_matches(root) {
            return open::that_detached("steam://rungameid/1203620")
                .map_err(|error| error.to_string());
        }
        #[cfg(windows)]
        {
            std::process::Command::new(root.join("enshrouded.exe"))
                .current_dir(root)
                .spawn()
                .map_err(|error| error.to_string())?;
            Ok(())
        }
        #[cfg(target_os = "linux")]
        {
            let mut child = installation::wine_command(root, &root.join("enshrouded.exe"))?
                .spawn()
                .map_err(|error| error.to_string())?;
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
    }
}

fn main() {
    update::register();
    {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        #[cfg(windows)]
        shroudforge_updater::use_desktop_worker().expect("Desktop worker path unavailable");
        if args
            .first()
            .is_some_and(|mode| mode == "--finish-installation")
        {
            let result = update::finish_installation();
            if let Err(error) = result {
                eprintln!("{error}");
                std::process::exit(1);
            }
            return;
        }
        if args.first().is_some_and(|mode| mode == "--run-queue") {
            if args.len() != 5
                || args[1] != "--root"
                || args[3] != "--run-id"
                || args[4].is_empty()
                || !installation::is_game_root(std::path::Path::new(&args[2]))
            {
                std::process::exit(2);
            }
            shroudforge_logging::initialize_host_telemetry(
                shroudforge_logging::TelemetryProcess::DesktopWorker,
                Some(std::path::Path::new(&args[2])),
                option_env!("SHROUDFORGE_DESKTOP_VERSION"),
                option_env!("SHROUDFORGE_DESKTOP_BUILD"),
            );
            let result = shroudforge_updater::run_scheduled_worker();
            #[cfg(windows)]
            if result.is_err()
                || shroudforge_updater::read_update_queue(std::path::Path::new(&args[2]))["run"]["state"]
                    == "error"
            {
                if let Err(error) = shroudforge_updater::reopen_desktop_after_failure(
                    std::path::Path::new(&args[2]),
                ) {
                    let _ = shroudforge_logging::append(
                        std::path::Path::new(&args[2]),
                        'E',
                        "updater",
                        &error,
                    );
                }
            }
            shroudforge_logging::flush_telemetry(std::time::Duration::from_secs(3));
            if result.is_err() {
                std::process::exit(1);
            }
            return;
        }
    }
    shroudforge_logging::initialize_host_telemetry(
        shroudforge_logging::TelemetryProcess::Desktop,
        None,
        option_env!("SHROUDFORGE_DESKTOP_VERSION"),
        option_env!("SHROUDFORGE_DESKTOP_BUILD"),
    );
    let mut context = tauri::generate_context!();
    context.assets = Box::new(tools::ToolAssets::new(context.assets));
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|arg| arg.starts_with("shroudforge://")) {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show().and_then(|()| window.set_focus());
                }
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(activation::Activation::default())
        .manage(servers::PendingUpload::default())
        .manage(tools::Tools::default())
        .setup(|app| {
            activation::setup(app.handle())?;
            tools::listen(app.handle().clone());
            Ok(())
        })
        .manage(Mutex::new(Registry::default()))
        .on_window_event(|window, event| {
            if window.label() == "main"
                && matches!(event, tauri::WindowEvent::CloseRequested { .. })
                && let Ok(registry) = window.app_handle().state::<Mutex<Registry>>().lock()
                && let Some((_, session)) = &registry.active
                && session.runtime_p2p()
            {
                let _ = set_runtime_target(session.root(), "client");
            }
        })
        .invoke_handler(tauri::generate_handler![
            installations,
            select_installation,
            host,
            start_game,
            client_profile,
            servers::read_servers,
            servers::server_files,
            tools::tool_command,
            tools::tool_snapshot
        ])
        .run(context)
        .expect("ShroudForge desktop failed");
}
