//! Archives and editor safety copies share one verified save-set store.
use crate::{backups_directory, message, modified, now, read_save_slots, selected_save, text};
use serde_json::{Value, json};
use shroudforge_loader_config::{config, savegame_sets as sets};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(crate) fn new_backup(
    root: &Path,
    inputs: &[(String, String, PathBuf)],
    mut metadata: Value,
) -> Result<Value, String> {
    let base = backups_directory(root);
    fs::create_dir_all(&base).map_err(message)?;
    let temporary = tempfile::Builder::new()
        .prefix("save-")
        .tempdir_in(&base)
        .map_err(message)?;
    let id = temporary
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let set = sets::capture(temporary.path(), inputs)?;
    metadata["id"] = id.into();
    metadata["created"] = now().into();
    metadata["files"] = set.entries.len().into();
    metadata["bytes"] = set
        .entries
        .iter()
        .map(|entry| entry.size)
        .sum::<u64>()
        .into();
    metadata["profileId"] = config::read_loader(root)?["clientProfiles"]["active"].clone();
    metadata["manifestSha256"] = sets::hash(&serde_json::to_vec(&set).map_err(message)?).into();
    config::write_json(&temporary.path().join("metadata.json"), &metadata)?;
    let _ = temporary.keep();
    Ok(metadata)
}
pub(crate) fn store(root: &Path, id: &str) -> Result<PathBuf, String> {
    if id.contains('/') || !id.starts_with("save-") {
        return Err("Invalid save backup ID".into());
    }
    sets::safe_child(&backups_directory(root), id)
}
fn metadata(root: &Path, id: &str) -> Result<Value, String> {
    serde_json::from_slice(&sets::bytes(&store(root, id)?.join("metadata.json"))?).map_err(message)
}
pub(crate) fn list(root: &Path, archive: bool) -> Result<Vec<Value>, String> {
    let base = backups_directory(root);
    if !base.is_dir() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for entry in fs::read_dir(base).map_err(message)? {
        let entry = entry.map_err(message)?;
        let id = entry.file_name().to_string_lossy().into_owned();
        if !id.starts_with("save-") {
            continue;
        }
        let data = metadata(root, &id)?;
        if data["archived"].as_bool().unwrap_or(false) == archive {
            result.push(data);
        }
    }
    result.sort_by(|left, right| right["created"].as_str().cmp(&left["created"].as_str()));
    Ok(result)
}
pub fn backup_file(root: &Path, path: &Path) -> Result<String, String> {
    let source = path.canonicalize().map_err(message)?;
    let file = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid save filename")?
        .to_owned();
    let result = new_backup(
        root,
        &[("editor".into(), file, source.clone())],
        json!({"reason":"manual","source":source,"archived":false}),
    )?;
    Ok(result["id"].as_str().unwrap().into())
}
pub fn editor_backups(root: &Path, target: &Path) -> Result<Value, String> {
    let canonical = target.canonicalize().map_err(message)?;
    let mut result = Vec::new();
    for backup in list(root, false)? {
        if backup["source"]
            .as_str()
            .is_some_and(|source| Path::new(source) == canonical)
        {
            let id = backup["id"].as_str().unwrap();
            result.push(json!({"kind":"folder","label":backup["created"],"path":id,"modified":chrono::DateTime::parse_from_rfc3339(backup["created"].as_str().unwrap()).map(|date|date.timestamp_millis()).unwrap_or(0),"group":"matching"}));
        }
    }
    let folder = canonical.parent().unwrap().join("backup");
    if folder.is_dir() {
        sets::regular(&folder)?;
        let prefix = format!(
            "{}.backup-",
            canonical.file_name().unwrap().to_string_lossy()
        );
        for item in fs::read_dir(folder).map_err(message)? {
            let item = item.map_err(message)?;
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with(&prefix) && sets::regular(&item.path())? {
                result.push(json!({"kind":"game","label":name,"path":item.path(),"modified":modified(&item.path()),"group":"matching"}));
            }
        }
    }
    Ok(json!(result))
}
pub fn restore_editor(
    root: &Path,
    value: &Value,
    running: &dyn Fn() -> Result<bool, String>,
) -> Result<Value, String> {
    let target = selected_save(text(value, "target")?)?;
    let source = text(value, "src")?;
    let (data, storage_sidecar) = if source.starts_with("save-") {
        let meta = metadata(root, source)?;
        if meta["source"].as_str().map(Path::new) != Some(target.as_path()) {
            return Err("This backup belongs to a different character".into());
        }
        let store = store(root, source)?;
        let set = sets::read(&store)?;
        if set.entries.len() == 1 {
            let entry = &set.entries[0];
            (
                sets::bytes(&store.join("objects").join(&entry.sha256))?,
                None,
            )
        } else if set.entries.len() == 2 {
            let character = target.file_name().unwrap().to_string_lossy();
            let save = set
                .entries
                .iter()
                .find(|entry| entry.dir == "editor" && entry.file == character)
                .ok_or("Invalid character and storage backup")?;
            let sidecar = set
                .entries
                .iter()
                .find(|entry| entry.dir == "editor" && entry.file == "storage-sidecar.json")
                .ok_or("Invalid character and storage backup")?;
            (
                sets::bytes(&store.join("objects").join(&save.sha256))?,
                Some(sets::bytes(&store.join("objects").join(&sidecar.sha256))?),
            )
        } else {
            return Err("Invalid character backup".into());
        }
    } else {
        let source = Path::new(source).canonicalize().map_err(message)?;
        let folder = target
            .parent()
            .unwrap()
            .join("backup")
            .canonicalize()
            .map_err(message)?;
        let prefix = format!("{}.backup-", target.file_name().unwrap().to_string_lossy());
        if source.parent() != Some(folder.as_path())
            || !source
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(&prefix))
        {
            return Err("This rolling backup belongs to a different save".into());
        }
        (sets::bytes(&source)?, None)
    };
    super::validate_save(&data)?;
    if running()? {
        return Err("Close Enshrouded before restoring a save".into());
    }
    if let Some(sidecar) = storage_sidecar {
        super::player_storage::restore_pair(root, &target, &data, &sidecar)?;
    } else {
        backup_file(root, &target)?;
        config::write_bytes(&target, &data)?;
    }
    Ok(Value::Null)
}
fn delete(root: &Path, id: &str) -> Result<Value, String> {
    let store = store(root, id)?;
    sets::read(&store)?;
    // Only the validated, generated backup folder can be removed.
    if !store
        .canonicalize()
        .map_err(message)?
        .starts_with(backups_directory(root).canonicalize().map_err(message)?)
    {
        return Err("Invalid backup location".into());
    }
    fs::remove_dir_all(store).map_err(message)?;
    Ok(Value::Null)
}
pub fn execute(
    root: &Path,
    action: &str,
    value: &Value,
    locations: &[sets::Location],
    running: &dyn Fn() -> Result<bool, String>,
) -> Result<Value, String> {
    match action {
        "saves_backups" => Ok(json!(list(root, false)?)),
        "saves_archives" => Ok(json!(list(root, true)?)),
        "saves_backup" => new_backup(
            root,
            &sets::files(locations, false)?,
            json!({"reason":"manual","note":value["note"],"archived":false}),
        ),
        "saves_delete" => delete(root, text(value, "backupId")?),
        "saves_archive_delete" => delete(root, text(value, "archiveId")?),
        "saves_restore" => {
            let id = text(value, "backupId")?;
            let source = store(root, id)?;
            sets::read(&source)?;
            new_backup(
                root,
                &sets::files(locations, false)?,
                json!({"reason":"restore","archived":false}),
            )?;
            if running()? {
                return Err("Close Enshrouded before restoring saves".into());
            }
            sets::restore(&source, locations, true)?;
            Ok(Value::Null)
        }
        "saves_archive" => {
            let path = Path::new(text(value, "path")?)
                .canonicalize()
                .map_err(message)?;
            let rows = read_save_slots::logical(locations)?;
            let row = rows
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["primaryPath"].as_str().map(Path::new) == Some(path.as_path()))
                .ok_or("Save slot changed. Refresh the list.")?;
            let key = row["slotKey"].as_str().unwrap();
            let dir = row["dirLabel"].as_str().unwrap();
            let inputs = sets::files(locations, true)?
                .into_iter()
                .filter(|(label, name, _)| {
                    label == dir
                        && read_save_slots::slot(name.trim_start_matches("backup/"))
                            .trim_end_matches(".ksd")
                            == key
                })
                .collect::<Vec<_>>();
            let free = value["freeSlot"].as_bool().unwrap_or(false);
            let archive = new_backup(
                root,
                &inputs,
                json!({"archived":true,"gameId":value["gameId"],"name":text(value,"name")?,"note":value["note"],"kind":row["kind"],"slotFormat":row["format"],"originalSlot":key,"originalSlotIndex":row["slotIndex"],"sourceDirLabel":dir,"sourceSubdir":"","steamId":row["steamId"],"hasKilnData":false,"freedSlot":free}),
            )?;
            let mut freed = Vec::new();
            if free {
                if running()? {
                    return Err("Close Enshrouded before freeing a save slot".into());
                }
                let set = sets::read(&store(root, archive["id"].as_str().unwrap())?)?;
                for (dir, name, path) in &inputs {
                    let entry = set
                        .entries
                        .iter()
                        .find(|entry| &entry.dir == dir && &entry.file == name)
                        .unwrap();
                    if sets::hash(&sets::bytes(path)?) != entry.sha256 {
                        return Err("Save changed while archiving. The archive is kept and the slot remains in use.".into());
                    }
                }
                for (_, _, path) in inputs {
                    fs::remove_file(&path).map_err(message)?;
                    freed.push(path);
                }
            }
            Ok(json!({"archive":archive,"freedFiles":freed,"steamCloudWarning":row["steamCloud"]}))
        }
        "saves_archive_slots" => {
            let archive = metadata(root, text(value, "archiveId")?)?;
            let dir = text(&archive, "sourceDirLabel")?;
            let location = locations
                .iter()
                .find(|location| location.key == dir)
                .ok_or("Original save folder is unavailable")?;
            let original = text(&archive, "originalSlot")?;
            let mut result = Vec::new();
            let keys = if archive["slotFormat"] == "ksd" {
                (0..64)
                    .map(|index| format!("{}{index}", archive["kind"].as_str().unwrap()))
                    .collect()
            } else {
                vec![original.to_owned()]
            };
            let mut recommended = false;
            for key in keys {
                let file = if archive["slotFormat"] == "ksd" {
                    format!("{key}.ksd")
                } else {
                    key.clone()
                };
                let occupied = location.path.join(&file).exists();
                let recommend = !recommended && !occupied;
                recommended |= recommend;
                result.push(json!({"slotKey":key,"slotIndex":key.trim_start_matches(archive["kind"].as_str().unwrap()).parse::<u32>().ok(),"file":file,"occupied":occupied,"existingFile":if occupied{Some(file.clone())}else{None},"isOriginal":key==original,"recommended":recommend,"targetDirLabel":dir,"steamCloud":location.steam_id.is_some()}));
            }
            Ok(json!(result))
        }
        "saves_archive_restore" => {
            let id = text(value, "archiveId")?;
            let archive = metadata(root, id)?;
            let source = store(root, id)?;
            let mut set = sets::read(&source)?;
            let original = text(&archive, "originalSlot")?;
            let target = value["targetSlot"].as_str().unwrap_or(original);
            if archive["slotFormat"] == "ksd" {
                let prefix = text(&archive, "kind")?;
                if !target.strip_prefix(prefix).is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                }) {
                    return Err("Invalid target save slot".into());
                }
            } else if target != original {
                return Err("Legacy save slots must keep their original name".into());
            }
            let dir = text(&archive, "sourceDirLabel")?;
            let location = locations
                .iter()
                .find(|location| location.key == dir)
                .ok_or("Original save location is unavailable")?;
            let mut destinations = Vec::new();
            for entry in &mut set.entries {
                entry.file = entry.file.replacen(original, target, 1);
                let path = sets::safe_child(&location.path, &entry.file)?;
                if path.exists() && value["allowOverwrite"] != true {
                    return Err("Confirm overwriting the occupied slot".into());
                }
                destinations.push((entry.clone(), path));
            }
            let safety = new_backup(
                root,
                &sets::files(locations, true)?,
                json!({"reason":"restore","archived":false}),
            )?;
            if running()? {
                return Err("Close Enshrouded before restoring an archive".into());
            }
            let mut restored = Vec::new();
            for (entry, path) in destinations {
                config::write_bytes(
                    &path,
                    &sets::bytes(&source.join("objects").join(&entry.sha256))?,
                )?;
                restored.push(path);
            }
            Ok(
                json!({"archiveId":id,"restoredSlot":target,"restoredFiles":restored,"backupId":safety["id"],"steamCloudWarning":location.steam_id.is_some()}),
            )
        }
        _ => Err("Unsupported save backup action".into()),
    }
}
