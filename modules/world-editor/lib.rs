#[path = "ui/render_editor_document.rs"]
mod render_editor_document;
pub use render_editor_document::render_editor_document;

#[cfg(windows)]
#[path = "ui/mod.rs"]
mod host;

#[cfg(windows)]
pub fn run_module() -> Result<(), Box<dyn std::error::Error>> {
    host::window::run_module()
}

#[cfg(not(windows))]
pub fn run_module() -> Result<(), Box<dyn std::error::Error>> {
    Err("World Editor UI is supported on Windows only".into())
}

mod blueprint_library;
#[cfg(windows)]
mod log_editor_action;
mod panel_layout;
mod queue_editor_action;

#[path = "ui/parse_editor_message.rs"]
mod parse_editor_message;

pub fn desktop_snapshot(root: &std::path::Path) -> Result<serde_json::Value, String> {
    let snapshot = blueprint_library::view_state(root).map_err(|error| error.to_string())?;
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

pub fn desktop_action(root: &std::path::Path, command: &str) -> Result<(), String> {
    let Some(parse_editor_message::Command::Action { action, value }) =
        parse_editor_message::parse_editor_message(command)
    else {
        return Ok(());
    };
    let config = shroudforge_loader_config::config::read_loader(root)?;
    if config["modules"]["worldEditor"]["enabled"] != true
        || shroudforge_loader_config::runtime_status::runtime_pid(root).is_none()
    {
        return Err("The World Editor requires a running Enshrouded session".into());
    }
    queue_editor_action::dispatch_action(root, &action, &value).map_err(|error| error.to_string())
}
