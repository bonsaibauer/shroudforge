#[path = "ui/render_console_document.rs"]
mod render_console_document;
pub use render_console_document::render_console_document;

#[cfg(windows)]
#[path = "ui/mod.rs"]
mod host;

#[cfg(windows)]
pub fn run_module() -> Result<(), Box<dyn std::error::Error>> {
    host::window::run()
}

#[cfg(not(windows))]
pub fn run_module() -> Result<(), Box<dyn std::error::Error>> {
    Err(std::io::Error::other("ShroudForge Debug Console is available on Windows only").into())
}

mod read_log_tail;
mod save_console_preferences;
#[cfg(windows)]
mod scan_log_for_alert;

#[derive(Default)]
pub struct DesktopConsole {
    game: read_log_tail::LogFollower,
    loader: read_log_tail::LogFollower,
}

impl DesktopConsole {
    pub fn snapshot(&mut self, root: &std::path::Path) -> Result<serde_json::Value, String> {
        use shroudforge_loader_config::{config, paths};
        let config = config::read_loader(root)?;
        let preferences = &config["modules"]["debugConsole"];
        let server = paths::is_dedicated_server(root);
        let game = root.join(if server {
            "enshrouded_server.log"
        } else {
            "enshrouded.log"
        });
        let loader = paths::current_log(root);
        let limit = preferences["tailBytes"]
            .as_u64()
            .unwrap_or(1_048_576)
            .clamp(4096, 8_388_608);
        Ok(serde_json::json!({
            "game": self.game.read(&game, limit),
            "loader": self.loader.read(&loader, limit),
            "paths": {"game":game, "loader":loader},
            "target": if server {"server"} else {"client"},
            "connected": shroudforge_loader_config::runtime_status::runtime_pid(root).is_some(),
            "preferences": preferences,
            "minimumLevel": config["logging"]["minimumLevel"]
        }))
    }

    pub fn save_preferences(root: &std::path::Path, body: &str) -> Result<(), String> {
        let mut patch: serde_json::Value =
            serde_json::from_str(body).map_err(|error| error.to_string())?;
        if let Some(fields) = patch.as_object_mut() {
            fields.remove("remoteTarget");
        }
        save_console_preferences::apply_console_preferences(root, &patch)
    }
}
