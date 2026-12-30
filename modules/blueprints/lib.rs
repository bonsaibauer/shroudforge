pub mod convert_blueprint_v7;
pub mod blueprint_library;
pub mod validate_blueprint_v8;

#[cfg(feature = "lua-api")]
pub mod lua_api;

pub fn enabled(root: &std::path::Path) -> Result<bool, String> {
    let config = shroudforge_loader_config::config::read_loader(root)?;
    Ok(config["modules"]["blueprints"]["enabled"]
        .as_bool()
        .unwrap_or(true))
}

pub fn require_enabled(root: &std::path::Path) -> Result<(), String> {
    if enabled(root)? {
        Ok(())
    } else {
        Err("blueprints is disabled in Settings > Modules".into())
    }
}
