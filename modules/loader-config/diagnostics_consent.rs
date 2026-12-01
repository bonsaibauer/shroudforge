use serde_json::Value;
use std::path::Path;

pub const SENTRY_CONSENT_VERSION: u64 = 1;

pub fn save_sentry_settings(
    root: &Path,
    value: &Value,
    remote_config: Option<&Path>,
) -> Result<(), String> {
    let value = normalize_sentry_settings(value)?;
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
