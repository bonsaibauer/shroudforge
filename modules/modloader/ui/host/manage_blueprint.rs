use base64::Engine as _;
pub(crate) fn manage_blueprint(
    root: &std::path::Path,
    action: &str,
    id: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    match action {
        "import" => {
            let encoded = value.as_str().ok_or("blueprint data is missing")?;
            let encoded = encoded.rsplit_once(',').map_or(encoded, |(_, data)| data);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|error| format!("blueprint data is invalid: {error}"))?;
            shroudforge_blueprints::blueprint_library::import_blueprint(root, id, &bytes)
        }
        "rename" => shroudforge_blueprints::blueprint_library::rename(
            root,
            id,
            value.as_str().ok_or("New blueprint name is missing")?,
        ),
        "duplicate" => shroudforge_blueprints::blueprint_library::duplicate(
            root,
            id,
            value.as_str().ok_or("New blueprint name is missing")?,
        ),
        "delete" => shroudforge_blueprints::blueprint_library::delete(root, id),
        "set-cover" => {
            let encoded = value.as_str().ok_or("Cover image data is missing")?;
            let encoded = encoded.rsplit_once(',').map_or(encoded, |(_, data)| data);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|error| format!("Cover image data is invalid: {error}"))?;
            shroudforge_blueprints::blueprint_library::set_cover(root, id, &bytes)
        }
        "undo-cover" => shroudforge_blueprints::blueprint_library::undo_cover(root, id),
        _ => Err("Unsupported blueprints action".into()),
    }
}
