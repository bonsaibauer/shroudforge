//! A desktop window owns one installation. Refreshes and asynchronous work
//! retain that session even when another installation is selected.
use super::{
    parse_ui_command::{Command, UiCommand, parse_ui_command},
    read_ui_configuration as config,
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub struct DesktopSession {
    root: PathBuf,
    remote: Option<String>,
    server: bool,
    runtime_p2p: bool,
    catalog: Arc<Mutex<Value>>,
    catalog_order: Mutex<[u64; 3]>,
}

pub enum DesktopAction {
    SaveRequest(String, Value),
    SaveDialog(bool, Value),
    Close,
    Minimize,
    Maximize,
    Drag,
    OpenUrl(String),
    OpenFolder(PathBuf),
    ModuleWindow(String, bool),
    BrowseFolder(String),
    Refresh,
    Complete(Value),
    Event(Value),
}

impl DesktopSession {
    pub fn open(path: &Path, server: bool) -> Result<Self, String> {
        let root = dunce::canonicalize(path).map_err(|e| e.to_string())?;
        if !shroudforge_loader_config::paths::is_game_root(&root)
            || shroudforge_loader_config::paths::is_dedicated_server(&root) != server
        {
            return Err("The selected folder is not the expected Enshrouded installation.".into());
        }
        Ok(Self {
            root,
            remote: None,
            server,
            runtime_p2p: false,
            catalog: Arc::new(Mutex::new(super::read_ui_snapshot::default_catalog_state())),
            catalog_order: Mutex::new([0; 3]),
        })
    }

    pub fn remote_workspace(root: PathBuf, id: String) -> Result<Self, String> {
        if !id
            .strip_prefix("remote-")
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err("Invalid server identity".into());
        }
        Ok(Self {
            root: root.join(&id),
            remote: Some(id),
            server: true,
            runtime_p2p: false,
            catalog: Arc::new(Mutex::new(super::read_ui_snapshot::default_catalog_state())),
            catalog_order: Mutex::new([0; 3]),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn runtime_p2p(&self) -> bool {
        self.runtime_p2p
    }

    pub fn with_runtime_p2p(mut self, enabled: bool) -> Result<Self, String> {
        if enabled && (self.server || self.remote.is_some()) {
            return Err("Steam P2P requires a local client installation".into());
        }
        self.runtime_p2p = enabled;
        Ok(self)
    }

    pub fn installation_id(&self) -> String {
        if let Some(id) = &self.remote {
            return id.clone();
        }
        #[cfg(windows)]
        let normalized = self.root.to_string_lossy().to_lowercase();
        #[cfg(windows)]
        let bytes = normalized.as_bytes();
        #[cfg(not(windows))]
        let bytes = self.root.as_os_str().as_encoded_bytes();
        let kind = if self.server { "server" } else { "client" };
        format!(
            "{kind}-{}",
            shroudforge_loader_config::config::revision(bytes)
        )
    }

    pub fn save_folder(&self, key: &str, path: &Path) -> Result<(), String> {
        let _lease = shroudforge_loader_config::client_profiles::acquire(&self.root, false)?;
        if key == "mods"
            && shroudforge_loader_config::client_profiles::identity(
                &shroudforge_loader_config::config::read_loader(&self.root)?,
            )["id"]
                != "default"
        {
            return Err("The mods folder is owned by the selected client profile".into());
        }
        super::save_loader_setting::save_setting(&self.root, "paths", None, key, &json!(path))
    }

    pub fn snapshot(&self) -> Result<Value, String> {
        let _lease = shroudforge_loader_config::client_profiles::acquire(&self.root, false)?;
        let root = &self.root;
        use super::read_ui_snapshot::SnapshotTarget;
        let central = shroudforge_loader_config::config::read_loader(root)?;
        let user = config::load_user_config(root);
        let mods =
            super::read_installed_mods::read_mods(root, user.locale.as_deref().unwrap_or("en-GB"));
        let release = Arc::new(Mutex::new(super::read_release_status::idle_release_status(
            root,
        )));
        let announcement = Arc::new(Mutex::new(
            super::read_missing_updater_announcement::read_cached(root),
        ));
        let (mut snapshot, _) = super::read_ui_snapshot::read_ui_snapshot(
            root,
            0,
            true,
            if self.server {
                SnapshotTarget::Server
            } else {
                SnapshotTarget::Client
            },
            false,
            &config::effective_provider(&user),
            &release,
            &announcement,
            &self.catalog,
            central,
            mods,
            &shroudforge_player_name::detect_active_character(root),
        );
        if self.remote.is_some() {
            snapshot.settings.paths.clear();
            snapshot.release["fileServer"] = true.into();
            snapshot.release["updaterAvailable"] = true.into();
            snapshot.settings.module_preferences["modloaderUi"]["startPage"] =
                "server-management".into();
        } else {
            let display = self.root.display().to_string();
            snapshot.settings.paths.insert(
                0,
                super::ui_snapshot_types::StoragePath {
                    id: "game".into(),
                    path: display.clone(),
                    default_path: display,
                },
            );
            snapshot.release["updaterAvailable"] = true.into();
        }
        let mut data = serde_json::to_value(snapshot).map_err(|e| e.to_string())?;
        if self.remote.is_some() {
            data["remoteModsReady"] = self
                .root
                .join("mods/.shroudforge-baseline.json")
                .is_file()
                .into();
        }
        data["installationId"] = self.installation_id().into();
        Ok(data)
    }

    pub fn dispatch(
        &self,
        input: Value,
        updater: impl FnOnce(&Path, &Value) -> Result<Value, String>,
    ) -> Result<DesktopAction, String> {
        let _lease = shroudforge_loader_config::client_profiles::acquire(&self.root, false)?;
        let catalog_sequence = input.get("catalogSequence").and_then(Value::as_u64);
        let value: UiCommand = serde_json::from_value(input).map_err(|e| e.to_string())?;
        let root = &self.root;
        let mut reply = json!({});
        let command =
            parse_ui_command(value, true, self.server).ok_or("Unsupported desktop command")?;
        // Language and window zoom belong to the desktop, not the remote server.
        if self.runtime_p2p
            && !matches!(&command, Command::SaveLanguage(..))
            && !matches!(&command, Command::SaveSetting(scope, _, key, _, _, _)
                if scope == "general" && key == "zoomPercent")
        {
            let config = shroudforge_loader_config::config::read_loader(root)?;
            let locale = shroudforge_loader_config::locale::resolve_ui_locale(
                config["general"]["locale"].as_str(),
            );
            if let Some(remote_command) = super::remote_ui_command::build(&command, &locale) {
                let before = self.snapshot()?;
                let peer = before["remoteServerPeer"].as_str();
                if before["remoteServerState"] != "connected" || peer.is_none() {
                    return Err(
                        "The game is not connected to a ShroudForge server over Steam P2P".into(),
                    );
                }
                let response = super::remote_ui_command::submit(root, &remote_command.payload)?;
                let after = self.snapshot()?;
                if after["remoteServerState"] != "connected"
                    || after["remoteServerPeer"].as_str() != peer
                {
                    return Err("The connected game server changed during the request".into());
                }
                if remote_command.action == "Assess server hotkey" {
                    let mut assessment = response["assessment"]
                        .as_object()
                        .cloned()
                        .unwrap_or_default();
                    assessment.entry("allowed").or_insert(Value::Bool(false));
                    assessment.insert(
                        "requestId".into(),
                        remote_command.payload["requestId"].clone(),
                    );
                    let mut event = json!({"assessment":assessment});
                    if response["success"] != true {
                        event["error"] = response["message"]
                            .as_str()
                            .unwrap_or("Server hotkey assessment failed")
                            .into();
                    }
                    return Ok(DesktopAction::Event(event));
                }
                if response["success"] != true {
                    return Err(response["message"]
                        .as_str()
                        .unwrap_or("Server Modloader request failed")
                        .to_owned());
                }
                let event = json!({
                    "reply": {
                        "message": if matches!(remote_command.action, "Load server mods" | "Load server rights") {
                            "mod.refreshed"
                        } else {
                            "settings.saved"
                        },
                        "groupName":response["groupName"],
                        "revision":response["mod"]["revision"],
                    },
                    "remoteData":response,
                });
                return Ok(DesktopAction::Event(event));
            }
            if let Command::SaveSetting(scope, module, key, value, _, request_id) = &command {
                if scope != "module"
                    || module.as_deref() == Some("modloaderUi") && key == "remoteTarget"
                {
                    return Err("This setting is unavailable for the Steam P2P server view".into());
                }
                let before = self.snapshot()?;
                let peer = before["remoteServerPeer"].as_str();
                if before["remoteServerState"] != "connected" || peer.is_none() {
                    return Err(
                        "The game is not connected to a ShroudForge server over Steam P2P".into(),
                    );
                }
                super::remote_ui_command::save_remote_setting(
                    root,
                    &shroudforge_loader_config::paths::remote_server_config(root),
                    scope,
                    module.as_deref(),
                    key,
                    value,
                    request_id,
                )?;
                let after = self.snapshot()?;
                if after["remoteServerState"] != "connected"
                    || after["remoteServerPeer"].as_str() != peer
                {
                    return Err("The connected game server changed during the request".into());
                }
                return Ok(DesktopAction::Event(
                    json!({"reply":{"message":"settings.saved","batchKey":"settings"}}),
                ));
            }
            if !matches!(
                &command,
                Command::Hide(..)
                    | Command::Drag(..)
                    | Command::MinimizeWindow
                    | Command::ToggleMaximizeWindow
                    | Command::Refresh(..)
                    | Command::UiReady
                    | Command::UiLog(..)
                    | Command::UiError(..)
                    | Command::OpenUrl(..)
            ) {
                return Err("This action is unavailable for the Steam P2P server view".into());
            }
        }
        if self.remote.is_some()
            && !matches!(&command,Command::UpdaterRequest(operation,_,_,_) if matches!(operation.as_str(),"enqueue-system-update"|"select-update-queue-items"|"remove-update-queue-item"|"cancel-update"|"update-mod"|"search-catalog"|"load-catalog-project"))
            && !matches!(&command,
            Command::SaveSetting(scope, Some(module), key, _, _, _) if scope == "module"
                && match module.as_str() {
                    "sentry" => key == "settings",
                    "updates" => key == "enabled",
                    "updates.automatic" => matches!(key.as_str(), "enabled" | "checkMinutes" | "queueUpdates"),
                    "updates.system" => key == "includePrereleases",
                    _ => false,
                })
            && !(root.join("mods/.shroudforge-baseline.json").is_file()
                && matches!(
                    &command,
                    Command::SetModEnabled(..)
                        | Command::SaveModSettings(..)
                        | Command::RefreshMod(..)
                ))
            && !matches!(
                &command,
                Command::Hide(..)
                    | Command::Drag(..)
                    | Command::MinimizeWindow
                    | Command::ToggleMaximizeWindow
                    | Command::Refresh(..)
                    | Command::UiReady
                    | Command::OpenUrl(..)
                    | Command::UiLog(..)
                    | Command::UiError(..)
            )
        {
            return Err("This operation requires an active server connection".into());
        }
        match command {
            Command::ManageSaves(action, value, _) => {
                if self.runtime_p2p || self.remote.is_some() {
                    return Err("Choose a local installation to manage save files".into());
                }
                match action.as_str() {
                    "pick-file" | "save-dialog" => {
                        return Ok(DesktopAction::SaveDialog(action == "save-dialog", value));
                    }
                    "editor_open_backups" => {
                        let directory = shroudforge_save_editor::backups_directory(root);
                        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
                        return Ok(DesktopAction::OpenFolder(directory));
                    }
                    "open-folder" => {
                        let path =
                            PathBuf::from(value["path"].as_str().ok_or("Missing save folder")?);
                        if !path.is_dir() {
                            return Err("The save folder does not exist".into());
                        }
                        return Ok(DesktopAction::OpenFolder(path));
                    }
                    _ => return Ok(DesktopAction::SaveRequest(action, value)),
                }
            }
            Command::Hide(_) => return Ok(DesktopAction::Close),
            Command::Drag(_) => return Ok(DesktopAction::Drag),
            Command::MinimizeWindow => return Ok(DesktopAction::Minimize),
            Command::ToggleMaximizeWindow => return Ok(DesktopAction::Maximize),
            Command::BrowsePath(key, _) => {
                super::read_storage_paths::storage_path(root, &key)?;
                return Ok(DesktopAction::BrowseFolder(key));
            }
            Command::OpenPath(key, _) if key == "game" => {
                return Ok(DesktopAction::OpenFolder(self.root.clone()));
            }
            Command::OpenPath(key, _) => {
                return Ok(DesktopAction::OpenFolder(
                    super::open_storage_folder::prepare_storage_path(root, &key)?,
                ));
            }
            Command::OpenUrl(url, _) if shroudforge_ui_resources::is_allowed_external_url(&url) => {
                return Ok(DesktopAction::OpenUrl(url));
            }
            Command::UiReady
            | Command::Refresh(_)
            | Command::RefreshMod(..)
            | Command::ReloadSettings(_) => return Ok(DesktopAction::Refresh),
            Command::UiLog(event) => {
                if let Some((message, _)) = super::record_ui_log::write_ui_log(root, event) {
                    return Err(message);
                }
                return Ok(DesktopAction::Event(Value::Null));
            }
            Command::UiError(error) => {
                super::record_ui_log::report_ui_error(root, "desktop", &error);
                let _ = shroudforge_logging::append(root, 'E', "modloader-ui", &error);
                return Ok(DesktopAction::Event(Value::Null));
            }
            Command::ResetWindowGeometry(module, part, _) => {
                shroudforge_window_management::reset_window_geometry(root, &module, &part)?;
                reply["message"] = if part == "size" {
                    "settings.modules.windowGeometry.sizeResetSuccess"
                } else {
                    "settings.modules.windowGeometry.positionResetSuccess"
                }
                .into();
            }
            Command::Diagnostics(action, job, _) => {
                shroudforge_runtime_diagnostics::request_job(root, &action, job.as_deref())?;
                reply["message"] = match action.as_str() {
                    "start" => "settings.diagnosticStarted",
                    "stop" => "settings.diagnosticStopped",
                    _ => "settings.snapshotRequested",
                }
                .into();
            }
            Command::RunModAction(id, action, _) => {
                shroudforge_package::queue_mod_action(root, &id, &action)?;
                reply["message"] = "mod.actionQueued".into();
            }
            Command::Manageblueprint(action, id, value, _) => {
                super::manage_blueprint::manage_blueprint(root, &action, &id, &value)?;
                reply["message"] = "blueprints.updated".into();
            }
            Command::ImportLocalPackage(kind, value, _) => {
                super::import_package::import_package(root, &kind, &value)?;
                reply["message"] = "mod.install.succeeded".into();
            }
            Command::AssessHotkey(target, id) => {
                let (payload, error) = super::hotkey_result::hotkey_result(
                    shroudforge_package::assess_hotkey_change(root, &target),
                    &id,
                );
                return Ok(DesktopAction::Event(
                    json!({"assessment":payload,"error":error}),
                ));
            }
            Command::SaveKeyReservation(id, key, device, reserved, _) => {
                shroudforge_package::save_key_reservation(root, &id, &key, device, reserved)?;
                reply["message"] = "settings.saved".into();
            }
            Command::CopyLogs(id) => {
                let path = super::read_activity_log::activity_log_path(root, false);
                let payload = match std::fs::read_to_string(path) {
                    Ok(text) => json!({"success":true,"text":text,"requestId":id}),
                    Err(e) => json!({"success":false,"error":e.to_string(),"requestId":id}),
                };
                return Ok(DesktopAction::Event(json!({"logs":payload})));
            }
            Command::SetModEnabled(id, enabled, revision, _) => {
                shroudforge_package::set_mod_enabled(root, &id, enabled, &revision)?;
                reply["revision"] =
                    shroudforge_package::read_mod_config_revision(root, &id)?.into();
                reply["message"] = if enabled {
                    "mod.enabledToast"
                } else {
                    "mod.disabledToast"
                }
                .into();
            }
            Command::SaveModSettings(id, values, revision, _) => {
                shroudforge_package::save_mod_settings(root, &id, &values, &revision)?;
                reply["revision"] =
                    shroudforge_package::read_mod_config_revision(root, &id)?.into();
                reply["message"] = "settings.saved".into();
            }
            Command::SaveLanguage(locale, _) => {
                super::save_language::save_language(root, &locale)?;
                reply["message"] = "settings.languageSaved".into();
            }
            Command::SaveSettings(settings, _) => {
                super::save_loader_settings::save_settings(root, &settings)?;
                reply["message"] = "settings.saved".into();
            }
            Command::SaveSetting(scope, module, key, value, target, _) => {
                if target.as_deref() == Some("server") && !self.server {
                    return Err("Wrong installation".into());
                }
                super::save_loader_setting::save_setting_to(
                    root,
                    &scope,
                    module.as_deref(),
                    &key,
                    &value,
                    None,
                )?;
                reply["message"] = "settings.saved".into();
                reply["batchKey"] = "settings".into();
            }
            Command::SetNewsRead(ids, read, server, _) => {
                if server != self.server {
                    return Err("Wrong installation".into());
                }
                if read {
                    shroudforge_news::mark_news_read_for_target(root, &ids, server)?;
                } else {
                    shroudforge_news::mark_news_unread_for_target(root, &ids, server)?;
                }
                reply["message"] = if read {
                    "news.markedReadToast"
                } else {
                    "news.markedUnreadToast"
                }
                .into();
            }
            Command::UpdaterRequest(operation, _, _, mut request) => {
                let report_result = request["reportResult"].as_bool().unwrap_or(true);
                if let Some(obj) = request.as_object_mut() {
                    if matches!(
                        operation.as_str(),
                        "search-catalog"
                            | "load-catalog-project"
                            | "preview-modpack"
                            | "install-mod"
                            | "install-mods"
                            | "update-mod"
                            | "update-blueprint"
                            | "update-modpack"
                    ) {
                        obj.insert(
                            "provider".into(),
                            config::effective_provider(&config::load_user_config(root)),
                        );
                    }
                    obj.remove("restartDesktopTarget");
                    if obj.get("command").and_then(Value::as_str) == Some("start-update-queue") {
                        obj.insert("showWindow".into(), false.into());
                    }
                    if self.remote.is_some() {
                        obj.remove("start");
                    }
                    obj.remove("reportResult");
                }
                let channel = match operation.as_str() {
                    "search-catalog" => Some((0, "", "state", "message")),
                    "load-catalog-project" => Some((1, "detail", "detailState", "detailError")),
                    "preview-modpack" => {
                        Some((2, "packPreview", "packPreviewState", "packPreviewError"))
                    }
                    _ => None,
                };
                let sequence = if let Some((index, _, _, _)) = channel {
                    let mut order = self.catalog_order.lock().map_err(|e| e.to_string())?;
                    let sequence =
                        catalog_sequence.unwrap_or_else(|| order[index].saturating_add(1));
                    if sequence <= order[index] {
                        return Ok(DesktopAction::Event(Value::Null));
                    }
                    order[index] = sequence;
                    sequence
                } else {
                    0
                };
                let result = updater(root, &request);
                if let Some((index, field, state, error)) = channel {
                    // Hold the generation guard until the snapshot is published.
                    let order = self.catalog_order.lock().map_err(|e| e.to_string())?;
                    if order[index] != sequence {
                        return Ok(DesktopAction::Event(Value::Null));
                    }
                    let mut catalog = self.catalog.lock().map_err(|e| e.to_string())?;
                    match &result {
                        Ok(data) => {
                            if field.is_empty() {
                                if let (Some(catalog), Some(result)) =
                                    (catalog.as_object_mut(), data.as_object())
                                {
                                    catalog.extend(result.clone());
                                }
                            } else {
                                catalog[field] = data.clone();
                            }
                            catalog[state] = "ready".into();
                            catalog[error] = Value::Null;
                        }
                        Err(message) => {
                            catalog[state] = "error".into();
                            catalog[error] = message.clone().into();
                        }
                    }
                }
                let result = result?;
                if report_result {
                    reply["message"] = result["successMessage"].clone();
                }
                reply["value"] = result;
            }
            Command::SetWindowVisibility(module, visible, _) => {
                if module == "modloaderUi" && !visible {
                    return Ok(DesktopAction::Close);
                }
                if !matches!(
                    module.as_str(),
                    "debugConsole" | "worldEditor" | "modloaderUi" | "updates"
                ) {
                    return Err("Unknown window".into());
                }
                if module == "updates" {
                    return Ok(DesktopAction::Event(json!({"updates":visible})));
                }
                let settings = shroudforge_loader_config::config::read_loader(root)?;
                if visible && settings["modules"][&module]["enabled"] != true {
                    return Err("Enable the module in Settings first".into());
                }
                if matches!(module.as_str(), "debugConsole" | "worldEditor") {
                    return Ok(DesktopAction::ModuleWindow(module, visible));
                }
                shroudforge_loader_config::config::request_window_visibility(
                    root, &module, visible,
                )?;
                reply["message"] = "settings.visibilityRequested".into();
            }
            Command::OpenUrl(..) => return Err("External link is not allowed".into()),
            Command::FetchServerMods(..)
            | Command::FetchServerRights(..)
            | Command::SaveServerRights(..)
            | Command::RemoteAdminLogin(..) => {
                return Err("This action requires a connected game session".into());
            }
        }
        Ok(DesktopAction::Complete(reply))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_catalog_search_cannot_overwrite_a_newer_result() {
        use std::{sync::mpsc::channel, time::Duration};

        let fixture = tempfile::tempdir().unwrap();
        std::fs::write(fixture.path().join("enshrouded.exe"), []).unwrap();
        let session = DesktopSession::open(fixture.path(), false).unwrap();
        let (started, running) = channel();
        let (finish, release) = channel();
        std::thread::scope(|scope| {
            let session = &session;
            let older = scope.spawn(move || {
                session.dispatch(
                    json!({"command":"search-catalog","query":"old","catalogSequence":1}),
                    |_, _| {
                        started.send(()).unwrap();
                        release.recv_timeout(Duration::from_secs(5)).unwrap();
                        Ok(json!({"query":"old","items":[]}))
                    },
                )
            });
            running.recv_timeout(Duration::from_secs(5)).unwrap();
            let later = session.dispatch(
                json!({"command":"search-catalog","query":"new","catalogSequence":2}),
                |_, _| Ok(json!({"query":"new","items":[]})),
            );
            finish.send(()).unwrap();
            assert!(matches!(later.unwrap(), DesktopAction::Complete(_)));
            assert!(matches!(
                older.join().unwrap().unwrap(),
                DesktopAction::Event(Value::Null)
            ));
            assert_eq!(session.snapshot().unwrap()["catalog"]["query"], "new");
        });
    }

    #[test]
    fn remote_profiles_do_not_inherit_game_or_admin_access() {
        let temp = tempfile::tempdir().unwrap();
        assert!(DesktopSession::remote_workspace(temp.path().into(), "../escape".into()).is_err());
        let id = format!("remote-{}", "a".repeat(64));
        let session = DesktopSession::remote_workspace(temp.path().into(), id.clone()).unwrap();
        let data = session.snapshot().unwrap();
        assert_eq!(data["installationId"], id);
        assert_eq!(data["settings"]["paths"], json!([]));
        assert_eq!(data["connected"], false);
        for command in [
            json!({"command":"fetch-server-rights"}),
            json!({"command":"open-path","key":"game"}),
            json!({"command":"check-updates"}),
        ] {
            assert!(session.dispatch(command, |_, _| unreachable!()).is_err());
        }
    }

    #[test]
    fn remote_mod_edits_use_the_existing_revision_and_settings_writer() {
        let temp = tempfile::tempdir().unwrap();
        let session = DesktopSession::remote_workspace(
            temp.path().into(),
            format!("remote-{}", "b".repeat(64)),
        )
        .unwrap();
        let dir = session.root().join("mods/example");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("mod.json"),
            br#"{"id":"example","name":"Example","version":"1.0.0"}"#,
        )
        .unwrap();
        std::fs::write(
            session.root().join("mods/.shroudforge-baseline.json"),
            b"{}",
        )
        .unwrap();
        let revision =
            shroudforge_package::read_mod_config_revision(session.root(), "example").unwrap();
        let enabled = session.snapshot().unwrap()["mods"][0]["enabled"]
            .as_bool()
            .unwrap();
        let request = json!({"command":"set-mod-enabled","modId":"example","enabled":!enabled,"revision":revision});
        session
            .dispatch(request.clone(), |_, _| unreachable!())
            .unwrap();
        assert_eq!(session.snapshot().unwrap()["mods"][0]["enabled"], !enabled);
        assert!(dir.join("extended.mod.json").is_file());
        assert!(session.dispatch(request, |_, _| unreachable!()).is_err());
    }

    #[test]
    fn changing_the_selection_does_not_redirect_a_pending_request() {
        let temp = tempfile::tempdir().unwrap();
        let create = |name: &str| {
            let path = temp.path().join(name);
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("enshrouded_server.exe"), []).unwrap();
            DesktopSession::open(&path, true).unwrap()
        };
        let first = create("A");
        let second = create("B");
        assert_ne!(first.installation_id(), second.installation_id());
        let again = DesktopSession::open(&temp.path().join("A/."), true).unwrap();
        assert_eq!(first.installation_id(), again.installation_id());
        first
            .dispatch(json!({"command":"check-updates"}), |root, _| {
                assert_eq!(
                    second.snapshot()?["installationId"],
                    second.installation_id()
                );
                assert_eq!(root, dunce::canonicalize(temp.path().join("A")).unwrap());
                Ok(json!({}))
            })
            .unwrap();
    }

    #[test]
    fn desktop_server_reads_its_own_settings_and_rejects_foreign_commands() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(root.join("enshrouded_server.exe"), []).unwrap();
        let session = DesktopSession::open(root, true).unwrap();
        let snapshot = session.snapshot().unwrap();
        assert_eq!(snapshot["installationTarget"], "server");
        assert_eq!(
            snapshot["settings"]["modulePreferences"]["modloaderUi"]["remoteTarget"],
            "server"
        );
        let config = shroudforge_loader_config::config::read_loader(root).unwrap();
        assert_eq!(
            snapshot["settings"]["configRevision"],
            shroudforge_package::config_revision(&config)
        );
        assert!(
            session
                .dispatch(
                    json!({"command":"set-news-read","target":"client"}),
                    |_, _| unreachable!()
                )
                .is_err()
        );
    }

    #[test]
    fn desktop_commands_use_the_selected_installation_without_a_window() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        assert!(DesktopSession::open(root, false).is_err());
        std::fs::write(root.join("enshrouded.exe"), []).unwrap();
        assert!(DesktopSession::open(root, true).is_err());
        let session = DesktopSession::open(root, false).unwrap();
        let snapshot = session.snapshot().unwrap();
        assert_eq!(snapshot["installationTarget"], "client");
        assert_eq!(snapshot["settings"]["paths"][0]["id"], "game");
        let result = session
            .dispatch(json!({"command":"check-updates"}), |path, request| {
                assert_eq!(path, dunce::canonicalize(root).unwrap());
                assert_eq!(request["command"], "check-system-update");
                Ok(json!({}))
            })
            .unwrap();
        assert!(matches!(result, DesktopAction::Complete(_)));
        assert!(
            session
                .dispatch(
                    json!({"command":"open-path","key":"../other"}),
                    |_, _| unreachable!()
                )
                .is_err()
        );
    }

    #[test]
    fn file_server_mod_update_uses_its_catalog_and_waits_for_a_reviewed_transfer() {
        let root = tempfile::tempdir().unwrap();
        let session = DesktopSession::remote_workspace(
            root.path().to_owned(),
            format!("remote-{}", "1".repeat(64)),
        )
        .unwrap();
        let result = session
            .dispatch(
                json!({"command":"update-mod","modId":"example","versionId":"abc123","start":true}),
                |path, request| {
                    assert_eq!(path, session.root());
                    assert_eq!(request["provider"]["kind"], "shroudedit");
                    assert_eq!(request["versionId"], "abc123");
                    assert!(request.get("start").is_none());
                    Ok(json!({}))
                },
            )
            .unwrap();
        assert!(matches!(result, DesktopAction::Complete(_)));
    }
}
