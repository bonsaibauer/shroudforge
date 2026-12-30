use super::loader_settings_input::UiSettings;
use super::record_ui_log::UiLogEvent;
use serde::{Deserialize, Serialize};
use shroudforge_package::HotkeyAssessmentTarget;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UiCommand {
    #[serde(default)]
    pub(crate) revision: Option<String>,
    pub(crate) command: String,
    #[serde(default)]
    pub(crate) settings: Option<UiSettings>,
    #[serde(default)]
    pub(crate) url: Option<String>,
    #[serde(default)]
    pub(crate) mod_id: Option<String>,
    #[serde(default)]
    pub(crate) id: Option<String>,
    #[serde(default)]
    pub(crate) values: Option<serde_json::Value>,
    #[serde(default)]
    pub(crate) query: Option<String>,
    #[serde(default)]
    pub(crate) loader: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) category: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) game_version: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) environment: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) project_type: Option<String>,
    #[serde(default)]
    pub(crate) content_type: Option<String>,
    #[serde(default)]
    pub(crate) sort: Option<String>,
    #[serde(default)]
    pub(crate) page: Option<usize>,
    #[serde(default)]
    pub(crate) limit: Option<usize>,
    #[serde(default)]
    pub(crate) locale: Option<String>,
    #[serde(default)]
    pub(crate) action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) report_result: Option<bool>,
    #[serde(default)]
    pub(crate) job_id: Option<String>,
    #[serde(default)]
    pub(crate) enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) device: Option<shroudforge_hotkeys::InputDevice>,
    #[serde(default)]
    pub(crate) ids: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) selected: Option<bool>,
    #[serde(default)]
    pub(crate) start: Option<bool>,
    #[serde(default)]
    pub(crate) remove_mods: Option<bool>,
    #[serde(default)]
    pub(crate) restore_gamefiles: Option<bool>,
    #[serde(default)]
    pub(crate) reset_user_settings: Option<bool>,
    #[serde(default)]
    pub(crate) purge_data: Option<bool>,
    #[serde(default)]
    pub(crate) read: Option<bool>,
    #[serde(default)]
    pub(crate) target: Option<String>,
    #[serde(default)]
    pub(crate) project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) mods: Option<Vec<UiModInstall>>,
    #[serde(default)]
    pub(crate) version_id: Option<String>,
    #[serde(default)]
    pub(crate) optional_mods: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) title: Option<String>,
    #[serde(default)]
    pub(crate) message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) event: Option<UiLogEvent>,
    #[serde(default)]
    pub(crate) scope: Option<String>,
    #[serde(default)]
    pub(crate) module: Option<String>,
    #[serde(default)]
    pub(crate) geometry_part: Option<String>,
    #[serde(default)]
    pub(crate) key: Option<String>,
    #[serde(default)]
    pub(crate) value: serde_json::Value,
    #[serde(default, skip_serializing)]
    pub(crate) password: Option<String>,
    #[serde(default)]
    pub(crate) request_id: Option<String>,
    #[serde(default)]
    pub(crate) visible: Option<bool>,
    #[serde(default)]
    pub(crate) wait_for_game: Option<bool>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UiModInstall {
    pub(crate) project_id: String,
    pub(crate) title: String,
}

pub(crate) enum Command {
    Hide(String),
    Drag(String),
    MinimizeWindow,
    ToggleMaximizeWindow,
    ResetWindowGeometry(String, String, String),
    Refresh(Option<String>),
    CopyLogs(String),
    FetchServerMods(String, String),
    FetchServerRights(String),
    SaveServerRights(serde_json::Value, String),
    RefreshMod(String, String),
    ReloadSettings(String),
    OpenUrl(String, String),
    SetModEnabled(String, bool, String, String),
    SaveKeyReservation(
        String,
        String,
        shroudforge_hotkeys::InputDevice,
        bool,
        String,
    ),
    SaveModSettings(String, serde_json::Value, String, String),
    AssessHotkey(HotkeyAssessmentTarget, String),
    SaveSettings(UiSettings, String),
    SaveSetting(
        String,
        Option<String>,
        String,
        serde_json::Value,
        Option<String>,
        String,
    ),
    RemoteAdminLogin(String, String),
    BrowsePath(String, String),
    OpenPath(String, String),
    SetWindowVisibility(String, bool, String),
    SaveLanguage(String, String),
    RunModAction(String, String, String),
    Manageblueprint(String, String, serde_json::Value, String),
    ImportLocalPackage(String, serde_json::Value, String),
    ManageSaves(String, serde_json::Value, String),
    UpdaterRequest(String, String, String, serde_json::Value),
    SetNewsRead(Vec<String>, bool, bool, String),
    Diagnostics(String, Option<String>, String),
    UiReady,
    UiError(String),
    UiLog(UiLogEvent),
}

pub(crate) fn parse_ui_command(value: UiCommand, desktop: bool, server: bool) -> Option<Command> {
    if let Some(command) = parse_updater_request(&value, desktop, server) {
        return Some(command);
    }
    Some(match value.command.as_str() {
        "manage-saves" => {
            let action = value.action?;
            if !matches!(
                action.as_str(),
                "pick-file" | "save-dialog" | "open-folder" | "editor_open_backups"
            ) && !action.starts_with("editor_")
                && !action.starts_with("saves_")
            {
                return None;
            }
            if value.value.to_string().len() > 96 * 1024 * 1024 {
                return None;
            }
            Command::ManageSaves(action, value.value, value.request_id.unwrap_or_default())
        }
        "diagnostics" => Command::Diagnostics(
            value.action.unwrap_or_default(),
            value.job_id,
            value.request_id.unwrap_or_default(),
        ),
        "hide" => Command::Hide(value.request_id.unwrap_or_default()),
        "drag" => Command::Drag(value.request_id.unwrap_or_default()),
        "minimize-window" => Command::MinimizeWindow,
        "toggle-maximize-window" => Command::ToggleMaximizeWindow,
        "reset-window-geometry" => match (value.module, value.geometry_part) {
            (Some(module), Some(component)) => Command::ResetWindowGeometry(
                module,
                component,
                value.request_id.unwrap_or_default(),
            ),
            _ => return None,
        },
        "refresh" => Command::Refresh(value.request_id),
        "copy-logs" => Command::CopyLogs(value.request_id.unwrap_or_default()),
        "fetch-server-mods" => Command::FetchServerMods(
            value.locale.unwrap_or_else(|| "en-GB".into()),
            value.request_id.unwrap_or_default(),
        ),
        "fetch-server-rights" => Command::FetchServerRights(value.request_id.unwrap_or_default()),
        "save-server-rights" => match value.values {
            Some(values) => Command::SaveServerRights(values, value.request_id.unwrap_or_default()),
            None => return None,
        },
        "refresh-mod" => match value.mod_id {
            Some(id) => Command::RefreshMod(id, value.request_id.unwrap_or_default()),
            None => return None,
        },
        "reload-settings" => Command::ReloadSettings(value.request_id.unwrap_or_default()),
        "save-language" => match value.locale {
            Some(locale) => Command::SaveLanguage(locale, value.request_id.unwrap_or_default()),
            None => return None,
        },
        "open-url" => match value.url {
            Some(url) => Command::OpenUrl(url, value.request_id.unwrap_or_default()),
            None => return None,
        },
        "save-mod-settings" => match (value.mod_id, value.values) {
            (Some(id), Some(values)) => Command::SaveModSettings(
                id,
                values,
                value.revision.unwrap_or_default(),
                value.request_id.unwrap_or_default(),
            ),
            _ => return None,
        },
        "save-key-reservation" => match (value.mod_id, value.key, value.device, value.enabled) {
            (Some(id), Some(key), Some(device), Some(reserved)) => Command::SaveKeyReservation(
                id,
                key,
                device,
                reserved,
                value.request_id.unwrap_or_default(),
            ),
            _ => return None,
        },
        "assess-hotkey" => {
            let target = match value.scope.as_deref() {
                Some("module") if value.key.as_deref() == Some("toggleKey") => {
                    HotkeyAssessmentTarget::Module {
                        module: value.module?,
                        binding: value.value,
                    }
                }
                Some("mod") => HotkeyAssessmentTarget::Mod {
                    id: value.mod_id?,
                    key: value.key?,
                    values: value.values?,
                },
                _ => return None,
            };
            Command::AssessHotkey(target, value.request_id.unwrap_or_default())
        }
        "set-mod-enabled" => match (value.mod_id, value.enabled) {
            (Some(id), Some(enabled)) => Command::SetModEnabled(
                id,
                enabled,
                value.revision.unwrap_or_default(),
                value.request_id.unwrap_or_default(),
            ),
            _ => return None,
        },
        "save-settings" => match value.settings {
            Some(settings) => Command::SaveSettings(settings, value.request_id.unwrap_or_default()),
            None => return None,
        },
        "save-setting" => match (value.scope, value.key) {
            (Some(scope), Some(key)) => {
                if value
                    .target
                    .as_deref()
                    .is_some_and(|target| !matches!(target, "local" | "server"))
                {
                    return None;
                }
                Command::SaveSetting(
                    scope,
                    value.module,
                    key,
                    value.value,
                    value.target,
                    value.request_id.unwrap_or_default(),
                )
            }
            _ => return None,
        },
        "remote-admin-login" => match value.password {
            Some(password) if !password.is_empty() && password.len() <= 1024 => {
                Command::RemoteAdminLogin(password, value.request_id.unwrap_or_default())
            }
            _ => return None,
        },
        "browse-path" => match value.key {
            Some(key) => Command::BrowsePath(key, value.request_id.unwrap_or_default()),
            None => return None,
        },
        "open-path" => match value.key {
            Some(key) => Command::OpenPath(key, value.request_id.unwrap_or_default()),
            None => return None,
        },
        "set-window-visibility" => match (value.module, value.visible) {
            (Some(module), Some(visible)) => {
                Command::SetWindowVisibility(module, visible, value.request_id.unwrap_or_default())
            }
            _ => return None,
        },
        "run-mod-action" => match (value.mod_id, value.action) {
            (Some(id), Some(action)) => {
                Command::RunModAction(id, action, value.request_id.unwrap_or_default())
            }
            _ => return None,
        },
        "manage-blueprint" => match (value.action, value.id) {
            (Some(action), Some(id))
                if matches!(
                    action.as_str(),
                    "import" | "rename" | "duplicate" | "delete" | "set-cover" | "undo-cover"
                ) && shroudforge_blueprints::blueprint_library::valid_name(&id)
                    && value.value.to_string().len() <= 96 * 1024 * 1024 =>
            {
                Command::Manageblueprint(
                    action,
                    id,
                    value.value,
                    value.request_id.unwrap_or_default(),
                )
            }
            _ => return None,
        },
        "import-package" => match value.action {
            Some(kind)
                if matches!(kind.as_str(), "mod" | "modpack")
                    && value
                        .value
                        .as_str()
                        .is_some_and(|data| data.len() <= 128 * 1024 * 1024) =>
            {
                Command::ImportLocalPackage(kind, value.value, value.request_id.unwrap_or_default())
            }
            _ => return None,
        },
        "set-news-read" => Command::SetNewsRead(
            value.ids.unwrap_or_default(),
            value.read.unwrap_or(true),
            match value.target.as_deref().unwrap_or("client") {
                "client" => false,
                "server" => true,
                _ => return None,
            },
            value.request_id.unwrap_or_default(),
        ),
        "ui-ready" => Command::UiReady,
        "ui-log" => Command::UiLog(value.event?),
        "ui-error" => Command::UiError(
            value
                .message
                .unwrap_or_else(|| "Unknown WebView error".into()),
        ),
        _ => return None,
    })
}

fn parse_updater_request(value: &UiCommand, desktop: bool, server: bool) -> Option<Command> {
    let (operation, command, subject) = match value.command.as_str() {
        "check-updates" => (
            "check-system-update",
            "check-system-update",
            "Updates".into(),
        ),
        "check-all-updates" => ("check-all-updates", "check-all-updates", "Updates".into()),
        "check-mod-updates" => (
            "check-mod-updates",
            "check-mod-updates",
            "ShroudEdit mods".into(),
        ),
        "check-blueprint-updates" => (
            "check-blueprint-updates",
            "check-blueprint-updates",
            "ShroudEdit blueprints".into(),
        ),
        "check-modpack-updates" => (
            "check-modpack-updates",
            "check-modpack-updates",
            "ShroudEdit modpacks".into(),
        ),
        "stage-update" => (
            "stage-system-update",
            "stage-system-update",
            "Updates".into(),
        ),
        "queue-system-update" => (
            "enqueue-system-update",
            "enqueue-system-update",
            "Updates".into(),
        ),
        "queue-latest-installation" => (
            "queue-latest-installation",
            "queue-latest-installation",
            "ShroudForge installation".into(),
        ),
        "queue-uninstall" => (
            "queue-uninstall",
            "queue-uninstall",
            "ShroudForge uninstallation".into(),
        ),
        "select-update-queue-items" if value.selected.is_some() => (
            "select-update-queue-items",
            "select-update-queue-items",
            "Updates".into(),
        ),
        "remove-update-queue-item" => (
            "remove-update-queue-item",
            "remove-update-queue-item",
            value.key.clone()?,
        ),
        "start-update-queue" => ("start-update-queue", "start-update-queue", "Updates".into()),
        "clear-update-queue" => ("clear-update-queue", "clear-update-queue", "Updates".into()),
        "cancel-update" => ("cancel-update", "cancel-update", "Updates".into()),
        "restore-gamefiles" => (
            "restore-gamefiles",
            "restore-gamefiles",
            "Backup Management".into(),
        ),
        "capture-gamefile-originals" => (
            "capture-verified-gamefile-originals",
            "capture-verified-gamefile-originals",
            "Backup Management".into(),
        ),
        "search-catalog" => ("search-catalog", "search-catalog", value.query.clone()?),
        "clear-catalog-cache" => (
            "clear-catalog-cache",
            "clear-catalog-cache",
            "ShroudEdit catalog cache".into(),
        ),
        "load-catalog-project" => (
            "load-catalog-project",
            "load-catalog-project",
            value.project_id.clone()?,
        ),
        "preview-modpack" => (
            "preview-modpack",
            "preview-modpack",
            value.project_id.clone()?,
        ),
        "install-mod" => ("install-mod", "install-mod", value.project_id.clone()?),
        "install-selected-mods" => {
            if value.mods.as_ref().is_none_or(Vec::is_empty) {
                return None;
            }
            (
                "install-mods",
                "install-mods",
                "Selected ShroudForge mods".into(),
            )
        }
        "update-mod" => ("update-mod", "update-mod", value.mod_id.clone()?),
        "update-blueprint" | "update-modpack" => (
            value.command.as_str(),
            value.command.as_str(),
            value.project_id.clone()?,
        ),
        "remove-mod" => ("remove-mod", "recycle-mod", value.mod_id.clone()?),
        "remove-modpack" => ("remove-modpack", "recycle-modpack", value.mod_id.clone()?),
        "updater-request" => {
            let action = value.action.as_deref()?;
            if !matches!(
                action,
                "recycle-bin-list"
                    | "recycle-bin-restore"
                    | "recycle-bin-delete"
                    | "recycle-bin-empty"
                    | "convert-blueprint"
                    | "convert-automatic-blueprints"
            ) || (matches!(
                action,
                "recycle-bin-restore" | "recycle-bin-delete" | "convert-blueprint"
            ) && value.id.is_none())
            {
                return None;
            }
            (action, action, value.id.clone().unwrap_or_default())
        }
        _ => return None,
    };
    let mut request = serde_json::to_value(value).ok()?;
    request["command"] = command.into();
    match value.command.as_str() {
        "check-updates"
        | "check-all-updates"
        | "check-mod-updates"
        | "check-blueprint-updates"
        | "check-modpack-updates" => request["manual"] = true.into(),
        "stage-update" => request["waitForGame"] = value.wait_for_game.unwrap_or(!desktop).into(),
        "start-update-queue" => {
            request["waitForGame"] = false.into();
            request["showWindow"] = false.into();
            if desktop {
                request["restartDesktopTarget"] = if server { "server" } else { "client" }.into();
            }
        }
        "remove-update-queue-item" => request["id"] = value.key.clone()?.into(),
        "capture-gamefile-originals" => {
            request["target"] = if server { "server" } else { "client" }.into();
        }
        _ => {}
    }
    Some(Command::UpdaterRequest(
        operation.into(),
        subject,
        value.request_id.clone().unwrap_or_default(),
        request,
    ))
}
