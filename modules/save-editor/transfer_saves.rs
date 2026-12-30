use crate::{manage_backups, message, now, read_save_slots, text};
use serde_json::{Value, json};
use shroudforge_loader_config::{config, savegame_sets as sets};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MANIFEST: &str = "shroudforge-save-transfer.json";
fn shared(name: &str) -> bool {
    name == "global.ksd" || name == "user_settings.json"
}
fn counts(entries: &[sets::Entry]) -> (usize, usize, usize) {
    (
        entries
            .iter()
            .filter(|entry| read_save_slots::kind(&entry.file) == "character")
            .count(),
        entries
            .iter()
            .filter(|entry| read_save_slots::kind(&entry.file) == "world")
            .count(),
        entries.iter().filter(|entry| shared(&entry.file)).count(),
    )
}
fn mapped<'a>(locations: &'a [sets::Location], key: &str) -> Result<&'a sets::Location, String> {
    if let Some(location) = locations.iter().find(|location| location.key == key) {
        return Ok(location);
    }
    let candidates = locations
        .iter()
        .filter(|location| location.key.starts_with("steam-") == key.starts_with("steam-"))
        .collect::<Vec<_>>();
    if candidates.len() == 1 {
        Ok(candidates[0])
    } else {
        Err(format!(
            "Save location {key} has no unambiguous destination"
        ))
    }
}
fn inspect(path: &Path, locations: &[sets::Location]) -> Result<(Value, sets::SaveSet), String> {
    if fs::metadata(path).map_err(message)?.len() > sets::MAX_SET_BYTES {
        return Err("Save transfer archive is too large".into());
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(path).map_err(message)?).map_err(message)?;
    let mut manifest = Vec::new();
    zip.by_name(MANIFEST)
        .map_err(message)?
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut manifest)
        .map_err(message)?;
    if manifest.len() > 8 * 1024 * 1024 {
        return Err("Save transfer manifest is too large".into());
    }
    let metadata: Value = serde_json::from_slice(&manifest).map_err(message)?;
    let set: sets::SaveSet =
        serde_json::from_value(metadata["saveSet"].clone()).map_err(message)?;
    if metadata["schemaVersion"] != 1 || set.schema_version != 1 || set.entries.len() > 20_000 {
        return Err("Unsupported save transfer format".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut total = 0;
    for entry in &set.entries {
        if !seen.insert((&entry.dir, &entry.file))
            || entry.dir.contains(['/', '\\', ':'])
            || !(sets::managed(
                Path::new(&entry.file)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default(),
            ) || shared(&entry.file))
        {
            return Err("Invalid file in save transfer".into());
        }
        let location = mapped(locations, &entry.dir)?;
        sets::safe_child(&location.path, &entry.file)?;
        let key = format!("payload/{}/{}", entry.dir, entry.file);
        let mut file = zip.by_name(&key).map_err(message)?;
        if file.size() != entry.size || entry.size > sets::MAX_FILE_BYTES {
            return Err("Invalid transfer file size".into());
        }
        total += entry.size;
        if total > sets::MAX_SET_BYTES {
            return Err("Save transfer exceeds the size limit".into());
        }
        let mut data = Vec::new();
        file.by_ref()
            .take(sets::MAX_FILE_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(message)?;
        if data.len() as u64 != entry.size || sets::hash(&data) != entry.sha256 {
            return Err("Save transfer checksum mismatch".into());
        }
    }
    Ok((metadata, set))
}
pub fn execute(
    root: &Path,
    action: &str,
    value: &Value,
    locations: &[sets::Location],
    running: &dyn Fn() -> Result<bool, String>,
) -> Result<Value, String> {
    if action == "saves_transfer_summary" {
        let inputs = sets::files(locations, false)?;
        let mut characters = 0;
        let mut character_bytes = 0;
        let mut worlds = 0;
        let mut world_bytes = 0;
        let mut settings = 0;
        let mut settings_bytes = 0;
        for (_, name, path) in inputs {
            let size = fs::metadata(path).map_err(message)?.len();
            match read_save_slots::kind(&name) {
                "character" => {
                    characters += 1;
                    character_bytes += size
                }
                "world" => {
                    worlds += 1;
                    world_bytes += size
                }
                _ => {
                    settings += 1;
                    settings_bytes += size
                }
            }
        }
        return Ok(
            json!({"characterDataFiles":characters,"characterDataBytes":character_bytes,"worldDataFiles":worlds,"worldDataBytes":world_bytes,"vanillaSaveFiles":settings,"vanillaSaveBytes":settings_bytes,"steamCloud":locations.iter().any(|location|location.steam_id.is_some())}),
        );
    }
    let path = PathBuf::from(text(value, "path")?);
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
    {
        return Err("Choose a .zip save transfer".into());
    }
    if action == "saves_export_transfer" {
        let scope = value["scope"].as_str().unwrap_or("kiln-only");
        let inputs = sets::files(locations, scope != "full")?;
        let snapshot = tempfile::tempdir().map_err(message)?;
        let set = sets::capture(snapshot.path(), &inputs)?;
        let parent = path
            .parent()
            .filter(|path| path.is_dir())
            .ok_or("Choose an existing export folder")?;
        let mut output = tempfile::NamedTempFile::new_in(parent).map_err(message)?;
        let mut zip = zip::ZipWriter::new(output.as_file_mut());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(MANIFEST, options).map_err(message)?;
        zip.write_all(&serde_json::to_vec_pretty(&json!({"schemaVersion":1,"scope":scope,"created":now(),"sourceOs":std::env::consts::OS,"saveSet":set})).map_err(message)?).map_err(message)?;
        for entry in &set.entries {
            zip.start_file(format!("payload/{}/{}", entry.dir, entry.file), options)
                .map_err(message)?;
            zip.write_all(&sets::bytes(
                &snapshot.path().join("objects").join(&entry.sha256),
            )?)
            .map_err(message)?;
        }
        zip.finish().map_err(message)?;
        output.as_file().sync_all().map_err(message)?;
        if running()? {
            return Err("Close Enshrouded before exporting saves".into());
        }
        output.persist(&path).map_err(message)?;
        let (characters, worlds, settings) = counts(&set.entries);
        return Ok(
            json!({"path":path,"scope":scope,"files":set.entries.len(),"bytes":set.entries.iter().map(|entry|entry.size).sum::<u64>(),"archiveBytes":fs::metadata(&path).map_err(message)?.len(),"characterDataFiles":characters,"worldDataFiles":worlds,"vanillaSaveFiles":settings}),
        );
    }
    let (metadata, set) = inspect(&path, locations)?;
    let (characters, worlds, settings) = counts(&set.entries);
    let overwrite = set
        .entries
        .iter()
        .filter_map(|entry| {
            let location = mapped(locations, &entry.dir).ok()?;
            let path = sets::safe_child(&location.path, &entry.file).ok()?;
            path.exists().then(|| path.display().to_string())
        })
        .collect::<Vec<_>>();
    if action == "saves_inspect_transfer" {
        return Ok(
            json!({"format":1,"scope":metadata["scope"],"created":metadata["created"],"sourceOs":metadata["sourceOs"],"sourcePlatform":metadata["sourceOs"],"sourceGameId":"","totalFiles":set.entries.len(),"totalBytes":set.entries.iter().map(|entry|entry.size).sum::<u64>(),"characterDataFiles":characters,"worldDataFiles":worlds,"vanillaSaveFiles":settings,"overwriteCount":overwrite.len(),"overwriteFiles":overwrite,"steamCloudWarning":locations.iter().any(|location|location.steam_id.is_some()),"crossPlatform":metadata["sourceOs"]!=std::env::consts::OS}),
        );
    }
    if action != "saves_import_transfer" {
        return Err("Unsupported save transfer action".into());
    }
    if !overwrite.is_empty() && value["allowOverwrite"] != true {
        return Err("Confirm overwriting existing save files".into());
    }
    let stage = tempfile::tempdir().map_err(message)?;
    fs::create_dir(stage.path().join("objects")).map_err(message)?;
    let mut zip = zip::ZipArchive::new(fs::File::open(&path).map_err(message)?).map_err(message)?;
    let mut incoming = set.clone();
    for entry in &mut incoming.entries {
        let source = format!("payload/{}/{}", entry.dir, entry.file);
        let mut data = Vec::new();
        zip.by_name(&source)
            .map_err(message)?
            .take(sets::MAX_FILE_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(message)?;
        if sets::hash(&data) != entry.sha256 {
            return Err("Transfer changed during inspection".into());
        }
        config::write_bytes(&stage.path().join("objects").join(&entry.sha256), &data)?;
        entry.dir = mapped(locations, &entry.dir)?.key.clone();
    }
    config::write_json(
        &stage.path().join("snapshot.json"),
        &serde_json::to_value(&incoming).map_err(message)?,
    )?;
    let safety = manage_backups::new_backup(
        root,
        &sets::files(locations, false)?,
        json!({"reason":"restore","note":"Before importing save transfer","archived":false}),
    )?;
    if running()? {
        return Err("Close Enshrouded before importing saves".into());
    }
    sets::restore(stage.path(), locations, false)?;
    Ok(
        json!({"scope":metadata["scope"],"importedFiles":set.entries.len(),"importedBytes":set.entries.iter().map(|entry|entry.size).sum::<u64>(),"characterDataFiles":characters,"worldDataFiles":worlds,"vanillaSaveFiles":settings,"overwrittenFiles":overwrite.len(),"backupId":safety["id"],"steamCloudWarning":locations.iter().any(|location|location.steam_id.is_some())}),
    )
}
