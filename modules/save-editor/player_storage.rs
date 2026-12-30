//! Read and safely return per-character storage saved by compatible mods.
use crate::{manage_backups, message, selected_save, text};
use serde::Serialize;
use serde_json::{json, Value};
use shroudforge_loader_config::{config, savegame_sets as sets};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_SIDECAR: usize = 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    character: String,
    game_id: String,
    text: Option<String>,
    local: bool,
}

fn character_id(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() < 48 || &bytes[..4] != b"SV2C" {
        return Err("Invalid SV2C character save".into());
    }
    let b = &bytes[12..28];
    let hex = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{}-{}",
        b[3],
        b[2],
        b[1],
        b[0],
        b[5],
        b[4],
        b[7],
        b[6],
        hex(&b[8..10]),
        hex(&b[10..16])
    ))
}

fn sidecar_path(root: &Path, id: &str) -> Result<PathBuf, String> {
    let compact: String = id.chars().filter(|c| *c != '-').collect();
    if compact.len() != 32 || !compact.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid character ID".into());
    }
    let base = root.join("kiln");
    let dir = base.join("data/characters");
    sets::regular(&base)?;
    sets::regular(&base.join("data"))?;
    sets::regular(&dir)?;
    Ok(dir.join(format!("{compact}.json")))
}

fn is_local(path: &Path, locations: &[sets::Location]) -> bool {
    locations.iter().any(|location| {
        location.key.starts_with("local")
            && location.path.join("0") == path.parent().unwrap_or(Path::new(""))
    })
}

pub fn read(root: &Path, value: &Value) -> Result<Value, String> {
    let path = selected_save(text(value, "path")?)?;
    let bytes = sets::bytes(&path)?;
    let id = character_id(&bytes)?;
    let side = sidecar_path(root, &id)?;
    let text = if sets::regular(&side)? {
        if fs::metadata(&side).map_err(message)?.len() > MAX_SIDECAR as u64 {
            return Err("ShroudForge character data exceeds the size limit".into());
        }
        Some(String::from_utf8(fs::read(&side).map_err(message)?).map_err(message)?)
    } else {
        None
    };
    let locations = sets::locations(root)?;
    Ok(serde_json::to_value(Snapshot {
        character: id,
        game_id: value["gameId"].as_str().unwrap_or("current").to_owned(),
        text,
        local: is_local(&path, &locations),
    })
    .map_err(message)?)
}

fn ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    i
}
fn string_end(bytes: &[u8], mut i: usize) -> usize {
    i += 1;
    while bytes[i] != b'"' {
        i += if bytes[i] == b'\\' { 2 } else { 1 };
    }
    i + 1
}
fn value_end(bytes: &[u8], mut i: usize) -> usize {
    match bytes[i] {
        b'"' => string_end(bytes, i),
        b'{' | b'[' => {
            let mut depth = 0usize;
            loop {
                match bytes[i] {
                    b'"' => {
                        i = string_end(bytes, i);
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return i + 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        }
        _ => {
            while i < bytes.len()
                && !matches!(bytes[i], b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
            {
                i += 1;
            }
            i
        }
    }
}
fn member(text: &str, at: usize, wanted: &str) -> Result<(usize, usize), String> {
    let bytes = text.as_bytes();
    if bytes.get(at) != Some(&b'{') {
        return Err(format!("Character data is missing {wanted}"));
    }
    let mut i = ws(bytes, at + 1);
    let mut found = None;
    while bytes.get(i) == Some(&b'"') {
        let name_end = string_end(bytes, i);
        let name: String = serde_json::from_str(&text[i..name_end]).map_err(message)?;
        let start = ws(bytes, ws(bytes, name_end) + 1);
        let end = value_end(bytes, start);
        if name == wanted {
            if found.is_some() {
                return Err(format!("Character data repeats {wanted}"));
            }
            found = Some((start, end));
        }
        i = ws(bytes, end);
        if bytes.get(i) == Some(&b',') {
            i = ws(bytes, i + 1);
        }
    }
    found.ok_or_else(|| format!("Character data is missing {wanted}"))
}
fn revision(value: &Value) -> Result<u64, String> {
    value
        .as_u64()
        .filter(|n| *n < 9_007_199_254_740_991)
        .ok_or_else(|| "Invalid storage revision".into())
}
fn valid_witness(value: &str) -> bool {
    value.len() == 21
        && value.starts_with("xxh3:")
        && value[5..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
fn sidecar_with_return(
    original: &str,
    planned: &Value,
    old_witness: &str,
    new_witness: &str,
) -> Result<String, String> {
    let old: Value = serde_json::from_str(original).map_err(message)?;
    if old["format"] != 1 || !old["mods"]["kiln-items"]["storage"].is_object() {
        return Err("This character has no readable ShroudForge item storage".into());
    }
    let old_doc = &old["mods"]["kiln-items"]["storage"];
    if planned["v"] != 1
        || planned["character"] != old_doc["character"]
        || planned["current"]["witness"] != new_witness
    {
        return Err("Storage return does not match this character".into());
    }
    let next_revision = revision(&planned["revision"])?;
    if next_revision <= revision(&old_doc["revision"])? {
        return Err("Storage revision did not advance".into());
    }
    let history = planned["history"]
        .as_array()
        .ok_or("Invalid storage history")?;
    let old_history = std::iter::once(&old_doc["current"])
        .chain(old_doc["history"].as_array().into_iter().flatten());
    let old_pair = old_history
        .flat_map(|entry| {
            std::iter::once(entry).chain(entry["pairs"].as_array().into_iter().flatten())
        })
        .find(|entry| entry["witness"] == old_witness)
        .ok_or("This character no longer matches its saved storage")?;
    let preserved = history.iter().find(|entry| entry["witness"] == old_witness);
    if history.len() > 8
        || !preserved.is_some_and(|entry| {
            entry["storages"] == old_pair["storages"] && entry["parked"] == old_pair["parked"]
        })
    {
        return Err("Storage return does not preserve the original character pair".into());
    }
    let mut doc = old_doc.clone();
    for key in ["revision", "current", "history"] {
        doc[key] = planned[key].clone();
    }
    let mut returns = match &old_doc["returns"] {
        Value::Null => Vec::new(),
        Value::Array(values) => values.clone(),
        _ => return Err("Invalid storage return history".into()),
    };
    let mut newest_marker = 0;
    for marker in &returns {
        let from = marker["fromWitness"]
            .as_str()
            .ok_or("Invalid storage return history")?;
        let to = marker["toWitness"]
            .as_str()
            .ok_or("Invalid storage return history")?;
        let marked_revision = revision(&marker["revision"])?;
        if !valid_witness(from) || !valid_witness(to) || from == to || marked_revision == 0 {
            return Err("Invalid storage return history".into());
        }
        newest_marker = newest_marker.max(marked_revision);
    }
    if next_revision <= newest_marker {
        return Err("Storage revision does not advance its return history".into());
    }
    returns
        .push(json!({"revision":next_revision,"fromWitness":old_witness,"toWitness":new_witness}));
    returns.sort_by(|a, b| {
        revision(&b["revision"])
            .unwrap_or(0)
            .cmp(&revision(&a["revision"]).unwrap_or(0))
    });
    returns.dedup_by(|a, b| a == b);
    returns.truncate(8);
    doc["returns"] = Value::Array(returns);
    let envelope_revision = revision(&old["revision"])?
        .checked_add(1)
        .ok_or("Storage revision overflow")?;
    let mods = member(original, ws(original.as_bytes(), 0), "mods")?;
    let items = member(original, mods.0, "kiln-items")?;
    let root = ws(original.as_bytes(), 0);
    let mut replacements = vec![
        (
            member(original, root, "revision")?,
            envelope_revision.to_string(),
        ),
        (
            member(original, items.0, "storage")?,
            serde_json::to_string(&doc).map_err(message)?,
        ),
    ];
    replacements.sort_by_key(|((start, _), _)| *start);
    let mut out = String::with_capacity(original.len() + 1024);
    let mut at = 0;
    for ((start, end), value) in replacements {
        out.push_str(&original[at..start]);
        out.push_str(&value);
        at = end;
    }
    out.push_str(&original[at..]);
    Ok(out)
}

pub fn return_items(
    root: &Path,
    value: &Value,
    running: &dyn Fn() -> Result<bool, String>,
) -> Result<Value, String> {
    if running()? {
        return Err("Close Enshrouded before returning storage".into());
    }
    let path = selected_save(text(value, "path")?)?;
    let locations = sets::locations(root)?;
    if !is_local(&path, &locations) {
        return Err("Storage can only be returned to LOCAL characters".into());
    }
    let actual = sets::bytes(&path)?;
    let expected: Vec<u8> =
        serde_json::from_value(value["expectedSave"].clone()).map_err(message)?;
    if actual != expected {
        return Err("Character changed on disk. Read it again before returning storage.".into());
    }
    let id = character_id(&actual)?;
    let data: Vec<u8> = serde_json::from_value(value["data"].clone()).map_err(message)?;
    super::validate_save(&data)?;
    if character_id(&data)? != id {
        return Err("Returned save changed the character identity".into());
    }
    let side = sidecar_path(root, &id)?;
    if !sets::regular(&side)? {
        return Err("ShroudForge character data is missing".into());
    }
    if fs::metadata(&side).map_err(message)?.len() > MAX_SIDECAR as u64 {
        return Err("ShroudForge character data exceeds the size limit".into());
    }
    let side_bytes = sets::bytes(&side)?;
    if side_bytes != text(value, "expectedSidecar")?.as_bytes() {
        return Err("Storage changed on disk. Read it again.".into());
    }
    let old_witness = text(value, "oldWitness")?;
    let new_witness = text(value, "newWitness")?;
    if old_witness == new_witness || !valid_witness(old_witness) || !valid_witness(new_witness) {
        return Err("Invalid inventory witness".into());
    }
    let planned: Value = serde_json::from_str(text(value, "storage")?).map_err(message)?;
    let next_side = sidecar_with_return(
        text(value, "expectedSidecar")?,
        &planned,
        old_witness,
        new_witness,
    )?;
    let backup = manage_backups::new_backup(
        root,
        &[
            (
                "editor".into(),
                path.file_name().unwrap().to_string_lossy().into_owned(),
                path.clone(),
            ),
            ("editor".into(), "storage-sidecar.json".into(), side.clone()),
        ],
        json!({"reason":"manual","source":path,"archived":false,"note":"ShroudForge player storage return"}),
    )?;
    if running()? || sets::bytes(&path)? != actual || sets::bytes(&side)? != side_bytes {
        return Err("Character or storage changed during backup. Read it again.".into());
    }
    config::write_bytes(&side, next_side.as_bytes())?;
    if running()? || sets::bytes(&path)? != actual || sets::bytes(&side)? != next_side.as_bytes() {
        return Err("Character or storage changed during return. Read it again.".into());
    }
    config::write_bytes(&path, &data)?;
    Ok(json!({"backup":backup["id"]}))
}

pub fn restore_pair(root: &Path, path: &Path, save: &[u8], sidecar: &[u8]) -> Result<(), String> {
    let locations = sets::locations(root)?;
    if !is_local(path, &locations) {
        return Err("Storage can only be restored to LOCAL characters".into());
    }
    let id = character_id(save)?;
    let document: Value = serde_json::from_slice(sidecar).map_err(message)?;
    let same_id = |value: &Value| {
        value.as_str().is_some_and(|value| {
            value
                .replace('-', "")
                .eq_ignore_ascii_case(&id.replace('-', ""))
        })
    };
    if document["format"] != 1
        || !same_id(&document["character"])
        || !same_id(&document["mods"]["kiln-items"]["storage"]["character"])
    {
        return Err("Character and storage backup do not match".into());
    }
    if sidecar.len() > MAX_SIDECAR {
        return Err("Character storage exceeds the size limit".into());
    }
    let side = sidecar_path(root, &id)?;
    let before_save = sets::bytes(path)?;
    let before_side = if sets::regular(&side)? {
        Some(sets::bytes(&side)?)
    } else {
        None
    };
    let mut inputs = vec![(
        "editor".into(),
        path.file_name().unwrap().to_string_lossy().into_owned(),
        path.to_owned(),
    )];
    if before_side.is_some() {
        inputs.push(("editor".into(), "storage-sidecar.json".into(), side.clone()));
    }
    manage_backups::new_backup(
        root,
        &inputs,
        json!({"reason":"restore","source":path,"archived":false,"note":"ShroudForge storage pair restore"}),
    )?;
    let after_side = if sets::regular(&side)? {
        Some(sets::bytes(&side)?)
    } else {
        None
    };
    if sets::bytes(path)? != before_save || after_side != before_side {
        return Err("Character or storage changed during backup. Read it again.".into());
    }
    config::write_bytes(&side, sidecar)?;
    config::write_bytes(path, save)?;
    Ok(())
}
