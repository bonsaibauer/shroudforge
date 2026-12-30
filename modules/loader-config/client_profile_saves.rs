//! Save ownership follows the existing client-profile lifecycle and lease.
use crate::savegame_sets as sets;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn journal(root: &Path) -> PathBuf {
    crate::paths::config_dir(root).join(".client-profile-saves.json")
}
pub fn store(root: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("Invalid client profile ID".into());
    }
    sets::safe_child(
        &crate::paths::data_dir(root),
        &format!("client-profiles/{id}/saves"),
    )
}
pub fn initialize(root: &Path, config: &Value) -> Result<(), String> {
    let locations = sets::locations(root)?;
    let inputs = sets::files(&locations, true)?;
    for entry in config["clientProfiles"]["entries"]
        .as_array()
        .ok_or("Invalid client profiles")?
    {
        let target = store(
            root,
            entry["id"].as_str().ok_or("Missing client profile ID")?,
        )?;
        // Existing shared saves seed existing profiles once. Creating a new profile writes its empty set explicitly.
        if !target.join("snapshot.json").exists() {
            sets::capture(&target, &inputs)?;
        }
    }
    Ok(())
}
pub fn prepare_new(root: &Path, path: &Path, copy: bool) -> Result<(), String> {
    let inputs = if copy {
        sets::files(&sets::locations(root)?, true)?
    } else {
        Vec::new()
    };
    sets::capture(&path.join("saves"), &inputs)?;
    Ok(())
}
pub fn begin(root: &Path, from: &str, to: &str) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    let locations = sets::locations(root)?;
    let inputs = sets::files(&locations, true)?;
    sets::capture(&store(root, from)?, &inputs)?;
    validate_profile_set(&store(root, to)?)?;
    crate::config::write_json(
        &journal(root),
        &json!({"schemaVersion":1,"from":from,"to":to}),
    )?;
    sets::restore(&store(root, to)?, &locations, true)
}
pub fn recover(root: &Path) -> Result<(), String> {
    if !journal(root).exists() {
        return Ok(());
    }
    let _lease = crate::client_profile_lease::acquire_recovery(root)?;
    recover_locked(root)
}
pub(crate) fn recover_locked(root: &Path) -> Result<(), String> {
    if !journal(root).exists() {
        return Ok(());
    }
    let pending: Value =
        serde_json::from_slice(&sets::bytes(&journal(root))?).map_err(sets::message)?;
    if pending["schemaVersion"] != 1 {
        return Err("Invalid pending client-profile save switch".into());
    }
    let config = crate::config::read_loader(root)?;
    let active = config["clientProfiles"]["active"]
        .as_str()
        .ok_or("Missing active client profile")?;
    if pending["from"] != active && pending["to"] != active {
        return Err("Pending save switch does not match the active client profile".into());
    }
    let locations = sets::locations(root)?;
    validate_profile_set(&store(root, active)?)?;
    let safety = crate::paths::backups_dir(root).join("saves");
    fs::create_dir_all(&safety).map_err(sets::message)?;
    let backup = tempfile::Builder::new()
        .prefix("profile-recovery-")
        .tempdir_in(&safety)
        .map_err(sets::message)?;
    sets::capture(backup.path(), &sets::files(&locations, true)?)?;
    let _ = backup.keep();
    sets::restore(&store(root, active)?, &locations, true)?;
    finish(root)
}
pub fn finish(root: &Path) -> Result<(), String> {
    if journal(root).exists() {
        fs::remove_file(journal(root)).map_err(sets::message)?;
    }
    Ok(())
}

fn validate_profile_set(store: &Path) -> Result<(), String> {
    for entry in sets::read(store)?.entries {
        if !sets::managed(
            Path::new(&entry.file)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default(),
        ) {
            return Err("A client-profile save set cannot replace shared game settings".into());
        }
    }
    Ok(())
}
