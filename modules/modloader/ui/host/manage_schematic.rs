use base64::Engine as _;
pub(crate) fn manage_schematic(
    root: &std::path::Path,
    action: &str,
    id: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    match action {
        "import" => {
            let encoded = value.as_str().ok_or("Schematic data is missing")?;
            let encoded = encoded.rsplit_once(',').map_or(encoded, |(_, data)| data);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|error| format!("Schematic data is invalid: {error}"))?;
            shroudforge_schematics::schematic_library::import_schematic(root, id, &bytes)
        }
        "rename" => shroudforge_schematics::schematic_library::rename(
            root,
            id,
            value.as_str().ok_or("New schematic name is missing")?,
        ),
        "duplicate" => shroudforge_schematics::schematic_library::duplicate(
            root,
            id,
            value.as_str().ok_or("New schematic name is missing")?,
        ),
        "delete" => shroudforge_schematics::schematic_library::delete(root, id),
        "set-cover" => {
            let encoded = value.as_str().ok_or("Cover image data is missing")?;
            let encoded = encoded.rsplit_once(',').map_or(encoded, |(_, data)| data);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|error| format!("Cover image data is invalid: {error}"))?;
            shroudforge_schematics::schematic_library::set_cover(root, id, &bytes)
        }
        "undo-cover" => shroudforge_schematics::schematic_library::undo_cover(root, id),
        _ => Err("Unsupported Schematics action".into()),
    }
}
