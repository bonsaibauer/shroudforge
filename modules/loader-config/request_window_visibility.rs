use crate::config::update_state_section;
use serde_json::{Value, json};
use std::path::Path;

pub fn request_window_visibility(root: &Path, module: &str, visible: bool) -> Result<(), String> {
    if !matches!(
        module,
        "modloaderUi" | "debugConsole" | "worldEditor" | "updates"
    ) {
        return Err("unknown window module".into());
    }
    update_state_section(root, "windows", |existing| {
        let mut state = existing.cloned().unwrap_or_else(|| json!({}));
        let current = state.get(module).cloned().unwrap_or_else(|| json!({}));
        let request_id = current
            .get("requestId")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .saturating_add(1);
        let mut window = current.as_object().cloned().unwrap_or_default();
        window.insert(
            "visible".into(),
            json!(
                current
                    .get("visible")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            ),
        );
        window.insert("requestedVisible".into(), json!(visible));
        window.insert("requestId".into(), json!(request_id));
        state[module] = Value::Object(window);
        Ok(state)
    })?;
    // The existing request is also the on-demand activation of the installed
    // desktop. No additional in-game UI process or polling daemon is needed.
    if visible
        && module != "updates"
        && crate::desktop::managed_client(root)
        && std::env::current_exe().ok().is_some_and(|path| {
            path.file_name().is_some_and(|name| {
                name.to_string_lossy()
                    .eq_ignore_ascii_case("enshrouded.exe")
            })
        })
    {
        crate::desktop::open(root, module)?;
    }
    Ok(())
}
