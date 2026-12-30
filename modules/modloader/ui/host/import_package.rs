use base64::Engine as _;
use serde_json::Value;
use std::path::Path;

pub(crate) fn import_package(root: &Path, kind: &str, value: &Value) -> Result<String, String> {
    let encoded = value.as_str().ok_or("Package data is missing")?;
    let encoded = encoded.rsplit_once(',').map_or(encoded, |(_, data)| data);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| format!("Package data is invalid: {error}"))?;
    if bytes.len() > 95 * 1024 * 1024 {
        return Err("The selected package exceeds 95 MiB".into());
    }
    shroudforge_updater::import_local_package(root, kind, &bytes)
}
