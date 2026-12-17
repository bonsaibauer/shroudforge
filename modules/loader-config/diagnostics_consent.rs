use serde_json::Value;
use std::path::Path;

pub const SENTRY_CONSENT_VERSION: u64 = 2;

pub fn save_sentry_settings(
    root: &Path,
    value: &Value,
    remote_config: Option<&Path>,
) -> Result<(), String> {
    let value = normalize_sentry_settings(value)?;
    if remote_config.is_none() {
        match std::fs::read(crate::paths::version_file(root)) {
            Ok(bytes) => {
                let manifest: Value =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                if manifest.get("package").is_none() && manifest["version"].is_string() {
                    return Err("Migrate this installation to ShroudForge 1.9.0 before saving diagnostic consent. Its legacy programs cannot read the new consent format.".into());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    let update = |config: &mut Value| {
        config["modules"]["sentry"] = value.clone();
        Ok(())
    };
    match remote_config {
        Some(path) => crate::config::update_loader_file(root, path, update),
        None => crate::config::update_loader(root, update),
    }
}

pub fn normalize_sentry_settings(value: &Value) -> Result<Value, String> {
    if value.get("consentVersion").and_then(Value::as_u64)
        != Some(SENTRY_CONSENT_VERSION)
    {
        return Err("Sentry consent version is invalid".into());
    }
    let enabled = value
        .get("enabled")
        .and_then(Value::as_bool)
        .ok_or("Sentry enabled state is missing")?;
    let categories = value
        .get("categories")
        .and_then(Value::as_object)
        .ok_or("Sentry categories are missing")?;
    const KEYS: [&str; 4] = [
        "applicationErrors",
        "modStartupErrors",
        "updateFailures",
        "selectedWarnings",
    ];
    if categories.len() != KEYS.len()
        || KEYS.iter().any(|key| !categories.get(*key).is_some_and(Value::is_boolean))
    {
        return Err("Sentry categories are invalid".into());
    }
    Ok(serde_json::json!({
        "enabled": enabled,
        "consentVersion": SENTRY_CONSENT_VERSION,
        "categories": categories
    }))
}

#[test]
fn legacy_installation_rejects_new_consent_without_changing_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::create_dir_all(root.join("shroudforge/config")).unwrap();
    std::fs::write(crate::paths::version_file(root), br#"{"version":"1.8.6"}"#).unwrap();
    let config = root.join("shroudforge/config/modloader-config.json");
    let original = br#"{"modules":{"sentry":{"consentVersion":1}}}"#;
    std::fs::write(&config, original).unwrap();
    let consent = serde_json::json!({
        "enabled": true, "consentVersion": 2,
        "categories": {"applicationErrors":true, "modStartupErrors":true,
            "updateFailures":true, "selectedWarnings":true}
    });
    assert!(
        save_sentry_settings(root, &consent, None)
            .unwrap_err()
            .contains("Migrate")
    );
    assert_eq!(std::fs::read(config).unwrap(), original);
}
