use super::format_report;
use crate::LoaderError;
use std::path::Path;

/// Reuse the last pass only while the existing applied fingerprint and its embedded
/// game-file/export evidence still match. An export capability alone does not force a rewrite.
pub(super) fn already_applied(game_directory: &Path, file_name: &str) -> Result<bool, LoaderError> {
    let game_utf8 = game_directory.to_str().ok_or_else(|| {
        LoaderError::Environment(format!(
            "game directory is not valid UTF-8: {}",
            game_directory.display()
        ))
    })?;
    let environment = shroudforge_package::ModEnvironment::load(game_utf8)
        .map_err(|report| LoaderError::Environment(format_report(&report)))?;
    let server = file_name == "enshrouded_server";
    let has_startup_mods = environment
        .plan(server, shroudforge_api::API_VERSION)
        .iter()
        .any(|item| item.info().requires_pregame());
    let has_previous_apply = shroudforge_loader_config::config::read_document(
        game_directory,
        shroudforge_game_assets::documents::APPLIED,
    )
    .ok()
    .is_some_and(|value| {
        matches!(
            value["status"].as_str(),
            Some("applied" | "preparing" | "failed")
        )
    });
    if !has_startup_mods && !has_previous_apply {
        return Ok(true);
    }
    let fingerprint = shroudforge_package::prepared::fingerprint(
        &environment,
        server,
        shroudforge_api::API_VERSION,
    )
    .map_err(LoaderError::Pregame)?;
    if !shroudforge_package::prepared::matches(game_directory, &fingerprint) {
        return Ok(false);
    }
    let exports_enabled = shroudforge_loader_config::config::read_loader(game_directory)
        .map_err(LoaderError::Pregame)?
        .pointer("/exports/enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let exports = shroudforge_loader_config::paths::export_dir(game_directory);
    // While exports are on, any pregame package may have used the export API (it checks the switch,
    // not the `export` capability), so the record's export part is compared then, as the pass
    // records it (apply_asset_mods.rs).
    let inputs = shroudforge_game_assets::prepared_stamp::PassInputs {
        fingerprint: &fingerprint,
        exports_enabled,
        exporters: exports_enabled.then_some(exports.as_path()),
    };
    match shroudforge_game_assets::prepared_stamp::current(game_directory, file_name, &inputs) {
        Ok(()) => Ok(true),
        Err(reason) => {
            tracing::info!(target: "shroudforge::startup", target = file_name, %reason,
                "Startup asset mods are applied again");
            Ok(false)
        }
    }
}
