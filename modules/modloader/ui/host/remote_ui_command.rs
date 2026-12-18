use super::parse_ui_command::Command;
use serde_json::{Value, json};
use shroudforge_package::HotkeyAssessmentTarget;

pub(crate) struct RemoteUiCommand {
    pub(crate) payload: Value,
    pub(crate) action: &'static str,
}

pub(crate) fn build(command: &Command, locale: &str) -> Option<RemoteUiCommand> {
    let (payload, action) = match command {
        Command::RemoteAdminLogin(password, id) => (
            json!({"type":"admin-login","requestId":id,"password":password}),
            "Sign in to server Modloader",
        ),
        Command::FetchServerMods(server_locale, id) => (
            json!({"type":"mods-list","requestId":id,"locale":server_locale}),
            "Load server mods",
        ),
        Command::FetchServerRights(id) => (
            json!({"type":"server-rights-list","requestId":id}),
            "Load server rights",
        ),
        Command::SaveServerRights(values, id) => (
            json!({"type":"server-rights-update","requestId":id,"values":values}),
            "Save server rights",
        ),
        Command::RefreshMod(_, id) => (
            json!({"type":"mods-list","requestId":id,"locale":locale}),
            "Load server mods",
        ),
        Command::SetModEnabled(id, enabled, revision, request_id) => (
            json!({"type":"mod-operation","operation":"set-enabled","requestId":request_id,
                "modId":id,"enabled":enabled,"revision":revision,"locale":locale}),
            if *enabled {
                "Enable server mod"
            } else {
                "Disable server mod"
            },
        ),
        Command::SaveModSettings(id, values, revision, request_id) => (
            json!({"type":"mod-operation","operation":"save-settings","requestId":request_id,
                "modId":id,"values":values,"revision":revision,"locale":locale}),
            "Save server mod settings",
        ),
        Command::SaveKeyReservation(id, key, device, reserved, request_id) => (
            json!({"type":"mod-operation","operation":"key-reservation","requestId":request_id,
                "modId":id,"key":key,"device":match device {
                    shroudforge_hotkeys::InputDevice::Keyboard => "keyboard",
                    shroudforge_hotkeys::InputDevice::Mouse => "mouse",
                },"reserved":reserved,"locale":locale}),
            "Save server key reservation",
        ),
        Command::AssessHotkey(HotkeyAssessmentTarget::Mod { id, key, values }, request_id) => (
            json!({"type":"mod-operation","operation":"assess-hotkey","requestId":request_id,
                "modId":id,"key":key,"values":values,"locale":locale}),
            "Assess server hotkey",
        ),
        Command::RunModAction(id, action, request_id) => (
            json!({"type":"mod-operation","operation":"run-action","requestId":request_id,
                "modId":id,"action":action,"locale":locale}),
            "Run server mod action",
        ),
        _ => return None,
    };
    Some(RemoteUiCommand { payload, action })
}

pub(crate) fn submit(root: &std::path::Path, payload: &Value) -> Result<Value, String> {
    shroudforge_steam_networking::request_remote_ui(root, payload)
}

use std::{path::PathBuf, sync::Mutex};

static REMOTE_SETTING_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn save_remote_setting(
    root: &std::path::Path,
    remote_config: &PathBuf,
    scope: &str,
    module: Option<&str>,
    key: &str,
    setting: &serde_json::Value,
    request_id: &str,
) -> Result<(), String> {
    let _guard = REMOTE_SETTING_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let before = shroudforge_loader_config::config::read_loader_file(root, remote_config)?;
    let expected_modules = before
        .get("modules")
        .filter(|modules| modules.is_object())
        .cloned()
        .ok_or("server Modloader configuration has no modules")?;
    super::save_loader_setting::save_setting_to(
        root,
        scope,
        module,
        key,
        setting,
        Some(remote_config),
    )?;
    let updated = shroudforge_loader_config::config::read_loader_file(root, remote_config)?;
    let modules = updated
        .get("modules")
        .filter(|modules| modules.is_object())
        .cloned()
        .ok_or("server Modloader configuration has no modules")?;
    let response = submit(
        root,
        &serde_json::json!({
            "type": "config-setting",
            "requestId": request_id,
            "expectedModules": expected_modules,
            "modules": modules
        }),
    );
    match response {
        Ok(response) if response["success"] == true => Ok(()),
        Ok(response) => {
            if response["mirrorUpdated"] == false {
                restore_mirror_if_unchanged(root, remote_config, &updated, &before);
            }
            Err(response["message"]
                .as_str()
                .unwrap_or("Server rejected the settings update")
                .to_owned())
        }
        Err(error) => {
            restore_mirror_if_unchanged(root, remote_config, &updated, &before);
            Err(error)
        }
    }
}

fn restore_mirror_if_unchanged(
    root: &std::path::Path,
    path: &std::path::Path,
    candidate: &serde_json::Value,
    previous: &serde_json::Value,
) {
    let _ = shroudforge_loader_config::config::update_loader_file(root, path, |current| {
        if current == candidate {
            *current = previous.clone();
        }
        Ok(())
    });
}
