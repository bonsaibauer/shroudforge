//! Verified save sets shared by client-profile switching and the save editor.
//! Profile identity stays in clientProfiles. Atomic publication stays in config.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_SET_BYTES: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Location {
    pub key: String,
    pub path: PathBuf,
    pub steam_id: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub dir: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSet {
    pub schema_version: u32,
    pub entries: Vec<Entry>,
}

pub fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}
pub fn regular(path: &Path) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(message(error)),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("Save paths cannot contain reparse points".into());
        }
    }
    if meta.file_type().is_symlink() || (!meta.is_file() && !meta.is_dir()) {
        return Err("Save paths cannot contain links or special files".into());
    }
    Ok(meta.is_file())
}
pub fn safe_child(base: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty()
        || relative.contains(['\\', ':'])
        || relative.chars().any(char::is_control)
    {
        return Err("Invalid save path".into());
    }
    let path = Path::new(relative);
    if !path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err("Invalid save path".into());
    }
    let mut result = base.to_owned();
    for part in path.components() {
        result.push(part);
        regular(&result)?;
    }
    Ok(result)
}
pub fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    if !regular(path)? {
        return Err(format!("Save file is missing: {}", path.display()));
    }
    let mut result = Vec::new();
    fs::File::open(path)
        .map_err(message)?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut result)
        .map_err(message)?;
    if result.len() as u64 > MAX_FILE_BYTES {
        return Err("Save file exceeds the size limit".into());
    }
    Ok(result)
}
pub fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn managed(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = name.split(".backup-").next().unwrap_or(&name);
    let stem = name.split('.').next().unwrap_or(name);
    if name.ends_with(".ksd") {
        return ["world", "character"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        });
    }
    if name == "characters"
        || name == "characters-index"
        || name
            .strip_prefix("characters-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return true;
    }
    let stem = name.split(['-', '_']).next().unwrap_or(name);
    stem.len() == 8 && stem.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn locations(root: &Path) -> Result<Vec<Location>, String> {
    let mut result = Vec::new();
    let mut add = |key: String, path: PathBuf, steam_id: Option<String>| -> Result<(), String> {
        if !path.exists() {
            return Ok(());
        }
        regular(&path)?;
        let path = path.canonicalize().map_err(message)?;
        if !result.iter().any(|entry: &Location| entry.path == path) {
            result.push(Location {
                key,
                path,
                steam_id,
            });
        }
        Ok(())
    };
    if crate::paths::is_dedicated_server(root) {
        let config: serde_json::Value = serde_json::from_slice(
            &fs::read(root.join("enshrouded_server.json")).map_err(message)?,
        )
        .map_err(message)?;
        let path = config["saveDirectory"].as_str().unwrap_or("./savegame");
        if let Some(path) = crate::paths::storage_path(root, path) {
            add("server".into(), path, None)?;
        }
        return Ok(result);
    }
    for steam in crate::paths::steam_roots() {
        let users = steam.join("userdata");
        if !users.is_dir() {
            continue;
        }
        for user in fs::read_dir(&users).map_err(message)? {
            let user = user.map_err(message)?;
            let id = user.file_name().to_string_lossy().into_owned();
            if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                add(
                    format!("steam-{id}"),
                    user.path().join("1203620/remote"),
                    Some(id),
                )?;
            }
        }
    }
    let local = if cfg!(windows) {
        std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Saved Games"))
    } else {
        crate::paths::proton_prefix(root).map(|p| p.join("drive_c/users/steamuser/Saved Games"))
    };
    if let Some(local) = local {
        add("local".into(), local.join("keen games/Enshrouded"), None)?;
        add("local-legacy".into(), local.join("Enshrouded"), None)?;
    }
    result.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(result)
}
pub fn files(
    locations: &[Location],
    managed_only: bool,
) -> Result<Vec<(String, String, PathBuf)>, String> {
    let mut out = Vec::new();
    for location in locations {
        regular(&location.path)?;
        for item in fs::read_dir(&location.path).map_err(message)? {
            let item = item.map_err(message)?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| "Invalid save filename")?;
            if regular(&item.path())?
                && (managed(&name)
                    || !managed_only && (name.ends_with(".ksd") || name == "user_settings.json"))
            {
                out.push((location.key.clone(), name.clone(), item.path()));
            }
            if name == "backup" && item.path().is_dir() {
                for backup in fs::read_dir(item.path()).map_err(message)? {
                    let backup = backup.map_err(message)?;
                    let name = backup
                        .file_name()
                        .into_string()
                        .map_err(|_| "Invalid backup filename")?;
                    if regular(&backup.path())? && managed(&name) {
                        out.push((
                            location.key.clone(),
                            format!("backup/{name}"),
                            backup.path(),
                        ));
                    }
                }
            }
        }
    }
    if out.len() > 20_000 {
        return Err("Too many save files".into());
    }
    out.sort();
    Ok(out)
}
pub fn capture(store: &Path, inputs: &[(String, String, PathBuf)]) -> Result<SaveSet, String> {
    regular(store)?;
    fs::create_dir_all(store.join("objects")).map_err(message)?;
    let mut set = SaveSet {
        schema_version: 1,
        entries: Vec::new(),
    };
    let mut total = 0;
    for (dir, file, path) in inputs {
        let data = bytes(path)?;
        total += data.len() as u64;
        if total > MAX_SET_BYTES {
            return Err("Save set exceeds the size limit".into());
        }
        let sha256 = hash(&data);
        let object = safe_child(store, &format!("objects/{sha256}"))?;
        if object.exists() {
            if hash(&bytes(&object)?) != sha256 {
                return Err("Stored save checksum mismatch".into());
            }
        } else {
            crate::config::write_bytes(&object, &data)?;
        }
        set.entries.push(Entry {
            dir: dir.clone(),
            file: file.clone(),
            size: data.len() as u64,
            sha256,
        });
    }
    crate::config::write_json(
        &store.join("snapshot.json"),
        &serde_json::to_value(&set).map_err(message)?,
    )?;
    Ok(set)
}
pub fn read(store: &Path) -> Result<SaveSet, String> {
    let set: SaveSet =
        serde_json::from_slice(&bytes(&store.join("snapshot.json"))?).map_err(message)?;
    if set.schema_version != 1 || set.entries.len() > 20_000 {
        return Err("Invalid save set".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut total = 0;
    for entry in &set.entries {
        if !seen.insert((&entry.dir, &entry.file))
            || entry.sha256.len() != 64
            || !entry.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Invalid save-set entry".into());
        }
        let path = safe_child(store, &format!("objects/{}", entry.sha256))?;
        let data = bytes(&path)?;
        total += data.len() as u64;
        if total > MAX_SET_BYTES || data.len() as u64 != entry.size || hash(&data) != entry.sha256 {
            return Err("Save set checksum mismatch".into());
        }
    }
    Ok(set)
}
pub fn restore(store: &Path, locations: &[Location], replace_managed: bool) -> Result<(), String> {
    let set = read(store)?;
    let mut targets = Vec::new();
    for entry in &set.entries {
        let location = locations
            .iter()
            .find(|location| location.key == entry.dir)
            .ok_or_else(|| format!("Save location {} is unavailable", entry.dir))?;
        let target = safe_child(&location.path, &entry.file)?;
        targets.push((entry, target));
    }
    for (entry, target) in &targets {
        crate::config::write_bytes(target, &bytes(&store.join("objects").join(&entry.sha256))?)?;
    }
    if replace_managed {
        for (dir, name, path) in files(locations, true)? {
            if !set
                .entries
                .iter()
                .any(|entry| entry.dir == dir && entry.file == name)
            {
                fs::remove_file(path).map_err(message)?;
            }
        }
    }
    Ok(())
}
