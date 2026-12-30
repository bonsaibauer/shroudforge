//! Named client mod setups use the existing active configuration and mods path.
//! Inactive settings live in the same config document. No second loader exists.
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub use crate::client_profile_lease::{Lease, acquire};

pub fn identity(config: &Value) -> Value {
    json!({"id":config["clientProfiles"]["active"].as_str().unwrap_or("default"),
        "revision":config["clientProfiles"]["revision"].as_u64().unwrap_or(0)})
}

pub fn snapshot(root: &Path) -> Result<Value, String> {
    let config = crate::config::read_loader(root)?;
    let profiles = &config["clientProfiles"];
    Ok(
        json!({"active":profiles["active"], "revision":profiles["revision"],
        "entries":profiles["entries"].as_array().ok_or("Invalid client profiles")?.iter()
            .map(|entry| json!({"id":entry["id"],"name":entry["name"],
                "vanillaClient":if entry["id"] == profiles["active"] {
                    config["modules"]["modloaderUi"]["vanillaClient"].as_bool().unwrap_or(false)
                } else { entry["settings"]["vanillaClient"].as_bool().unwrap_or(false) }})).collect::<Vec<_>>() }),
    )
}

fn settings(config: &Value) -> Value {
    json!({"modsPath":config["paths"]["mods"], "dllManager":config["modules"]["dllManager"],
        "modDetection":config["modules"]["modDetection"],
        "vanillaClient":config["modules"]["modloaderUi"]["vanillaClient"]})
}

fn apply(config: &mut Value, settings: &Value) {
    if settings["modsPath"].is_null() {
        config["paths"].as_object_mut().unwrap().remove("mods");
    } else {
        config["paths"]["mods"] = settings["modsPath"].clone();
    }
    for key in ["dllManager", "modDetection"] {
        config["modules"][key] = settings[key].clone();
    }
    config["modules"]["modloaderUi"]["vanillaClient"] =
        settings["vanillaClient"].as_bool().unwrap_or(false).into();
}

pub fn validate(root: &Path, config: &Value) -> Result<(), String> {
    let Some(profiles) = config.get("clientProfiles") else {
        return Ok(());
    };
    let mut ids = std::collections::HashSet::new();
    for entry in profiles["entries"]
        .as_array()
        .ok_or("Invalid client profiles")?
    {
        let id = entry["id"].as_str().ok_or("Missing client profile ID")?;
        if !ids.insert(id) {
            return Err("Duplicate client profile ID".into());
        }
        if id != "default"
            && entry["settings"]["modsPath"] != format!("shroudforge/client-profiles/{id}/mods")
        {
            return Err("A client profile must use its own mods folder".into());
        }
    }
    if !ids.contains("default") || !ids.contains(profiles["active"].as_str().unwrap_or("")) {
        return Err("The default or active client profile is missing".into());
    }
    let active = profiles["active"].as_str().unwrap_or("default");
    if active != "default"
        && config["paths"]["mods"] != format!("shroudforge/client-profiles/{active}/mods")
    {
        return Err("The active client profile and mods folder do not match".into());
    }
    let default = profiles["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "default")
        .unwrap();
    let default_path = if active == "default" {
        &config["paths"]["mods"]
    } else {
        &default["settings"]["modsPath"]
    };
    let path = default_path
        .as_str()
        .and_then(|path| crate::paths::storage_path(root, path))
        .unwrap_or_else(|| root.join("mods"));
    let path = path.canonicalize().unwrap_or(path);
    let base = root
        .canonicalize()
        .unwrap_or_else(|_| root.to_path_buf())
        .join("shroudforge/client-profiles");
    let base = base.canonicalize().unwrap_or(base);
    if profiles["entries"].as_array().unwrap().len() > 1
        && (path.starts_with(&base) || base.starts_with(&path))
    {
        return Err(
            "The default mods folder and client profile storage must be separate folders".into(),
        );
    }
    Ok(())
}

fn safe_tree(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("Profile folders cannot contain reparse points".into());
        }
    }
    if metadata.file_type().is_symlink() || (!metadata.is_file() && !metadata.is_dir()) {
        return Err("Profile folders cannot contain links or special files".into());
    }
    if metadata.is_dir() {
        for entry in fs::read_dir(path).map_err(|error| error.to_string())? {
            safe_tree(&entry.map_err(|error| error.to_string())?.path())?;
        }
    }
    Ok(())
}

fn copy_tree(source: &Path, target: &Path) -> Result<(), String> {
    fs::create_dir_all(target).map_err(|error| error.to_string())?;
    if !source.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let dest = target.join(entry.file_name());
        if entry
            .file_type()
            .map_err(|error| error.to_string())?
            .is_dir()
        {
            copy_tree(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn owned_profile_directory(root: &Path, path: &Path) -> Result<(), String> {
    let data = crate::paths::data_dir(root)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let resolved = path.canonicalize().map_err(|error| error.to_string())?;
    if resolved.parent() != Some(data.join("client-profiles").as_path()) {
        return Err("The client profile directory is outside its owned storage".into());
    }
    Ok(())
}

/// The caller checks platform process discovery as well, covering older loaders
/// which do not yet acquire the lifetime lease.
pub fn change(
    root: &Path,
    action: &str,
    id: &str,
    name: &str,
    prepare: impl FnOnce(&Value, &Path, Option<&str>) -> Result<(), String>,
) -> Result<(), String> {
    if !root.join("enshrouded.exe").is_file() {
        return Err("Client profiles require a client installation".into());
    }
    let _lease = acquire(root, true)?;
    let mut created: Option<PathBuf> = None;
    let mut removed: Option<PathBuf> = None;
    let original = crate::config::read_loader(root)?;
    crate::client_profile_saves::initialize(root, &original)?;
    let mut next = original.clone();
    let result = (|| {
        let config = &mut next;
        let active = config["clientProfiles"]["active"]
            .as_str()
            .ok_or("Missing active profile")?
            .to_owned();
        let current = settings(config);
        let mut profiles = config["clientProfiles"].clone();
        let entries = profiles["entries"]
            .as_array_mut()
            .ok_or("Invalid profiles")?;
        let active_index = entries
            .iter()
            .position(|entry| entry["id"] == active)
            .ok_or("Missing active profile")?;
        entries[active_index]["settings"] = current.clone();
        let name = name.trim();
        if matches!(action, "create" | "copy" | "rename")
            && (name.is_empty() || name.chars().count() > 80)
        {
            return Err("Use a profile name with 1 to 80 characters".into());
        }
        match action {
            "create" | "copy" => {
                let copy_source_id = id.to_owned();
                if entries.len() >= 64 {
                    return Err("At most 64 client profiles are supported".into());
                }
                let base = crate::paths::data_dir(root).join("client-profiles");
                fs::create_dir_all(&base).map_err(|error| error.to_string())?;
                if !base
                    .canonicalize()
                    .map_err(|error| error.to_string())?
                    .starts_with(
                        crate::paths::data_dir(root)
                            .canonicalize()
                            .map_err(|error| error.to_string())?,
                    )
                {
                    return Err(
                        "Client profile storage must stay inside the ShroudForge data folder"
                            .into(),
                    );
                }
                let temporary = tempfile::Builder::new()
                    .prefix("profile-")
                    .tempdir_in(&base)
                    .map_err(|error| error.to_string())?;
                let id = temporary
                    .path()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                let mut selected = if action == "copy" {
                    entries.iter().find(|entry| entry["id"] == copy_source_id)
                        .map(|entry| entry["settings"].clone())
                        .ok_or("Unknown source client profile")?
                } else {
                    settings(&crate::config::read_loader_defaults()?)
                };
                let source = selected["modsPath"].as_str()
                    .and_then(|path| crate::paths::storage_path(root, path))
                    .unwrap_or_else(|| crate::paths::mods_dir(root));
                if base
                    .canonicalize()
                    .map_err(|error| error.to_string())?
                    .starts_with(source.canonicalize().unwrap_or(source.clone()))
                {
                    return Err(
                        "The mods folder must not contain the profile storage folder".into(),
                    );
                }
                if action == "copy" {
                    if source.exists() {
                        safe_tree(&source)?;
                    }
                    copy_tree(&source, &temporary.path().join("mods"))?;
                    let source_saves = crate::client_profile_saves::store(root, &copy_source_id)?;
                    safe_tree(&source_saves)?;
                    copy_tree(&source_saves, &temporary.path().join("saves"))?;
                } else {
                    fs::create_dir(temporary.path().join("mods"))
                        .map_err(|error| error.to_string())?;
                    crate::client_profile_saves::prepare_new(root, temporary.path(), false)?;
                }
                selected["modsPath"] = format!("shroudforge/client-profiles/{id}/mods").into();
                entries.push(json!({"id":id,"name":name,"settings":selected}));
                prepare(entries.last().unwrap(), temporary.path(), (action == "copy").then_some(copy_source_id.as_str()))?;
                created = Some(temporary.keep());
            }
            "rename" => {
                let entry = entries
                    .iter_mut()
                    .find(|entry| entry["id"] == id)
                    .ok_or("Unknown client profile")?;
                entry["name"] = name.into();
            }
            "mode" => {
                let vanilla = match name {
                    "vanilla" => true,
                    "mods" => false,
                    _ => return Err("Unknown client profile game mode".into()),
                };
                let entry = entries
                    .iter_mut()
                    .find(|entry| entry["id"] == id)
                    .ok_or("Unknown client profile")?;
                entry["settings"]["vanillaClient"] = vanilla.into();
                if id == active {
                    apply(config, &entry["settings"].clone());
                }
            }
            "select" => {
                if id == active {
                    return Ok(());
                }
                let entry = entries
                    .iter()
                    .find(|entry| entry["id"] == id)
                    .ok_or("Unknown client profile")?;
                let selected = entry["settings"].clone();
                if id != "default"
                    && !root
                        .join(
                            selected["modsPath"]
                                .as_str()
                                .ok_or("Missing profile mods path")?,
                        )
                        .is_dir()
                {
                    return Err("The selected profile's mods folder is missing".into());
                }
                if id != "default" {
                    owned_profile_directory(
                        root,
                        &crate::paths::data_dir(root)
                            .join("client-profiles")
                            .join(id),
                    )?;
                }
                apply(config, &selected);
                crate::client_profile_saves::begin(root, &active, id)?;
                profiles["active"] = id.into();
                profiles["revision"] = profiles["revision"]
                    .as_u64()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or("Profile revision exhausted")?
                    .into();
            }
            "delete" => {
                if id == "default" || id == active {
                    return Err("The default and active profile cannot be deleted".into());
                }
                let index = entries
                    .iter()
                    .position(|entry| entry["id"] == id)
                    .ok_or("Unknown client profile")?;
                let source = crate::paths::data_dir(root)
                    .join("client-profiles")
                    .join(id);
                if source.exists() {
                    owned_profile_directory(root, &source)?;
                    safe_tree(&source)?;
                    prepare(&entries[index], &source, None)?;
                    removed = Some(source);
                }
                entries.remove(index);
            }
            _ => return Err("Unknown client profile action".into()),
        }
        config["clientProfiles"] = profiles;
        crate::config::update_loader(root, |stored| {
            if stored["clientProfiles"] != original["clientProfiles"]
                || settings(stored) != settings(&original)
            {
                return Err("Client profile settings changed. Try again.".into());
            }
            stored["clientProfiles"] = config["clientProfiles"].clone();
            if action == "select" || (action == "mode" && id == active) {
                apply(stored, &settings(config));
            }
            if action == "select" {
                for name in [
                    "refreshMod",
                    "installMod",
                    "updateMod",
                    "runModAction",
                    "removeMod",
                ] {
                    if stored["control"]["actions"][name] == true {
                        stored["control"]["actions"][name] = false.into();
                        stored["control"]["results"][name]["state"] = "failed".into();
                        stored["control"]["results"][name]["result"] =
                            "The client profile changed before this mod command ran. Submit it again in the intended profile.".into();
                    }
                }
                for module in ["mods", "modpacks"] {
                    stored["modules"]["updates"][module]["lastCheckAt"] = 0.into();
                    stored["modules"]["updates"][module]["latestUpdates"] = json!([]);
                    if let Some(settings) = stored["modules"]["updates"][module].as_object_mut() {
                        settings.remove("lastCheckResult");
                    }
                }
            }
            Ok(())
        })
    })();
    if crate::client_profile_saves::journal(root).exists() {
        if result.is_ok() { crate::client_profile_saves::finish(root)?; }
        else { crate::client_profile_saves::recover_locked(root)?; }
    }
    if result.is_err() {
        if let Some(path) = created {
            owned_profile_directory(root, &path)?;
            fs::remove_dir_all(path).map_err(|error| error.to_string())?;
        }
    } else if let Some(source) = removed {
        // The caller has verified the recycle-bin backup before metadata is
        // committed. A crash leaves extra files, never a profile without data.
        owned_profile_directory(root, &source)?;
        fs::remove_dir_all(&source).map_err(|error| {
            format!(
                "Profile removed, but its files remain at {}: {error}",
                source.display()
            )
        })?;
    }
    result
}
