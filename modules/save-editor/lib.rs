//! Offline save editor and save archives. Profile lifecycle and file publication
//! are supplied by loader-config, shared by every caller.
mod art;
mod manage_backups;
mod player_storage;
mod read_editor_art;
mod read_save_slots;
mod scan_world_envelope;
mod transfer_saves;
use base64::{Engine as _, engine::general_purpose::STANDARD};
pub use read_editor_art::{prepare as prepare_artwork, status as artwork_status};
use serde_json::{Value, json};
use shroudforge_loader_config::{config, paths, savegame_sets as sets};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) use sets::message;
pub(crate) fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing {key}"))
}
pub(crate) fn now() -> String {
    date(SystemTime::now())
}
pub(crate) fn date(time: SystemTime) -> String {
    chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339()
}
pub(crate) fn modified(path: &Path) -> f64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_millis() as f64)
}
pub fn backups_directory(root: &Path) -> PathBuf {
    paths::backups_dir(root).join("saves")
}
pub fn read_only(action: &str) -> bool {
    matches!(
        action,
        "editor_art_status"
            | "editor_art_file"
            | "editor_prepare_art"
            | "editor_cancel_art"
            | "saves_list"
            | "saves_slots"
            | "saves_old_copies"
            | "saves_backups"
            | "saves_archives"
            | "saves_archive_slots"
            | "saves_profile_status"
            | "saves_transfer_summary"
            | "saves_inspect_transfer"
            | "saves_voxel_envelope"
            | "editor_list_saves"
            | "editor_file_info"
            | "editor_read_file"
            | "editor_game_running"
            | "editor_list_backups"
            | "editor_storage_read"
            | "editor_zstd_compress"
            | "editor_zstd_decompress"
    )
}
fn binary(value: &Value, key: &str) -> Result<Vec<u8>, String> {
    let data: Vec<u8> = serde_json::from_value(value[key].clone()).map_err(message)?;
    if data.len() as u64 > sets::MAX_FILE_BYTES {
        return Err("Save data exceeds the size limit".into());
    }
    Ok(data)
}
pub fn selected_save(path: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ksd"))
    {
        return Err("Choose an Enshrouded .ksd save file".into());
    }
    sets::regular(&path)?;
    let path = path.canonicalize().map_err(message)?;
    Ok(path)
}
fn validate_save(data: &[u8]) -> Result<(), String> {
    let u32_at = |offset: usize| -> Result<usize, String> {
        Ok(u32::from_le_bytes(
            data.get(offset..offset + 4)
                .ok_or("Truncated save directory")?
                .try_into()
                .unwrap(),
        ) as usize)
    };
    if data.len() < 48 || &data[..4] != b"SV2C" {
        return Err("Invalid SV2C save file".into());
    }
    let dir = u32_at(40)?
        .checked_add(40)
        .ok_or("Invalid save directory")?;
    let count = u32_at(44)?;
    if count > 4096
        || dir
            .checked_add(count * 20)
            .is_none_or(|end| end > data.len())
    {
        return Err("Invalid save directory".into());
    }
    for index in 0..count {
        let at = dir + index * 20;
        let name = at.checked_add(u32_at(at)?).ok_or("Invalid save block")?;
        let length = u32_at(at + 4)?;
        if length > 256 || name.checked_add(length).is_none_or(|end| end > data.len()) {
            return Err("Invalid save block name".into());
        }
        let offset = u32_at(at + 8)?;
        let size = u32_at(at + 12)?;
        if size < 14
            || offset.checked_add(size).is_none_or(|end| end > data.len())
            || data.get(offset..offset + 4) != Some(b"S2BH")
        {
            return Err("Invalid save block".into());
        }
    }
    Ok(())
}

pub fn execute(
    root: &Path,
    action: &str,
    value: &Value,
    running: &dyn Fn() -> Result<bool, String>,
) -> Result<Value, String> {
    if shroudforge_loader_config::client_profile_saves::journal(root).exists() && running()? {
        return Err(
            "Close Enshrouded before recovering the pending client-profile save switch".into(),
        );
    }
    let _profile = shroudforge_loader_config::client_profiles::acquire(root, false)?;
    let _write = if read_only(action) {
        None
    } else {
        Some(config::installation_lock(root)?)
    };
    if !read_only(action) && running()? {
        return Err("Close Enshrouded before changing save files".into());
    }
    match action {
        "editor_art_status" => return read_editor_art::status(root),
        "editor_art_file" => return read_editor_art::read(root, text(value, "name")?),
        "editor_cancel_art" => return read_editor_art::cancel(root, text(value, "kind")?),
        "editor_prepare_art" => {
            if running()? {
                return Err("Close Enshrouded before preparing artwork".into());
            }
            return read_editor_art::prepare(root, text(value, "kind")?);
        }
        _ => {}
    }
    let locations = sets::locations(root)?;
    match action {
        "editor_game_running" => Ok(json!(running()?)),
        "editor_zstd_compress" => Ok(json!(
            STANDARD.encode(zstd::bulk::compress(&binary(value, "data")?, 19).map_err(message)?)
        )),
        "editor_zstd_decompress" => {
            let source = binary(value, "data")?;
            let decoder = zstd::stream::read::Decoder::new(source.as_slice()).map_err(message)?;
            let mut out = Vec::new();
            decoder
                .take(sets::MAX_FILE_BYTES + 1)
                .read_to_end(&mut out)
                .map_err(message)?;
            if out.len() as u64 > sets::MAX_FILE_BYTES {
                return Err("Decompressed save exceeds the size limit".into());
            }
            Ok(json!(STANDARD.encode(out)))
        }
        "editor_read_file" => Ok(json!(
            STANDARD.encode(sets::bytes(&selected_save(text(value, "path")?)?)?)
        )),
        "editor_file_info" => {
            Ok(json!({"modified":modified(&selected_save(text(value,"path")?)?)}))
        }
        "editor_list_saves" => Ok(json!(
            sets::files(&locations, true)?
                .into_iter()
                .filter(|(_, name, _)| name.starts_with("character")
                    && name.ends_with(".ksd")
                    && !name.contains('/'))
                .map(|(_, file, path)| json!({"file":file,"path":path,"modified":modified(&path)}))
                .collect::<Vec<_>>()
        )),
        "editor_write_save" => {
            let path = selected_save(text(value, "path")?)?;
            let expected = binary(value, "expectedSave")?;
            let data = binary(value, "data")?;
            validate_save(&data)?;
            if sets::bytes(&path)? != expected {
                return Err("This save changed on disk. Read it again before saving.".into());
            }
            manage_backups::backup_file(root, &path)?;
            if running()? || sets::bytes(&path)? != expected {
                return Err("This save changed while preparing the backup. Read it again.".into());
            }
            config::write_bytes(&path, &data)?;
            Ok(Value::Null)
        }
        "editor_backup_file" => Ok(json!(manage_backups::backup_file(
            root,
            &selected_save(text(value, "path")?)?
        )?)),
        "editor_list_backups" => {
            manage_backups::editor_backups(root, &selected_save(text(value, "target")?)?)
        }
        "editor_restore_backup" => manage_backups::restore_editor(root, value, running),
        "editor_storage_read" => player_storage::read(root, value),
        "editor_return_storage" => player_storage::return_items(root, value, running),
        "editor_look_write" => Err(
            "This operation requires the character's ShroudForge data and its matching runtime"
                .into(),
        ),
        "saves_list" => read_save_slots::raw(&locations),
        "saves_slots" => read_save_slots::logical(&locations),
        "saves_old_copies" => read_save_slots::old_copies(&locations),
        "saves_profile_status" => {
            let profiles = shroudforge_loader_config::client_profiles::snapshot(root)?;
            let active = profiles["active"].as_str().unwrap_or("default");
            let name = profiles["entries"]
                .as_array()
                .and_then(|entries| entries.iter().find(|entry| entry["id"] == active))
                .map(|entry| entry["name"].clone());
            Ok(
                json!({"gameId":value["gameId"],"activeProfileId":active,"activeProfileName":name,"isolated":true,"liveOwner":{"kind":"profile","profileId":active},"steamCloud":locations.iter().any(|location| location.steam_id.is_some()),"pendingRecovery":false,"stashedProfiles":[]}),
            )
        }
        "saves_backups"
        | "saves_backup"
        | "saves_restore"
        | "saves_delete"
        | "saves_archives"
        | "saves_archive"
        | "saves_archive_delete"
        | "saves_archive_slots"
        | "saves_archive_restore" => {
            manage_backups::execute(root, action, value, &locations, running)
        }
        "saves_transfer_summary"
        | "saves_export_transfer"
        | "saves_inspect_transfer"
        | "saves_import_transfer" => {
            transfer_saves::execute(root, action, value, &locations, running)
        }
        "saves_voxel_envelope" => {
            serde_json::to_value(scan_world_envelope::scan_dirs(&locations)).map_err(message)
        }
        _ => Err("Unsupported save action".into()),
    }
}
