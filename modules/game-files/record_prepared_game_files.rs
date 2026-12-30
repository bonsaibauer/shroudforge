//! The record of what the last startup asset pass left in the game folder.
//!
//! A start skipped the asset pass when state.json "assets" said `applied` with the current
//! preparation fingerprint (the enabled pregame packages, their files, the executable's size and
//! time). Two gaps made that guard both too weak and too strict:
//! - Nothing checked the game's own files. Another loader, Steam's file check or a restore could
//!   replace `<stem>.kfc` after the pass, and the record still said `applied`.
//! - While exports were on (the default), a pregame package with the `export` capability forced
//!   the whole restore-and-commit on every start, because nothing said whether what it exported
//!   was still there. That cost over two minutes per start on a Steam Deck, and 11 minutes with
//!   the EMF Beastmaster packs.
//!
//! This record closes both: it is embedded as `preparedFiles` in the canonical APPLIED
//! document (`state.json` / `assets`) by the loader after success. Writing `preparing`,
//! `failed`, or restoring originals invalidates it through the same existing writer.
//! There is no separate sidecar or preparation-state writer. The pass is skipped only when
//! everything in it is still what it was:
//! - the preparation fingerprint and the export switch the pass ran with,
//! - Steam's build id of the installation, when Steam's manifest is there,
//! - `<stem>.kfc` (size, time, SHA-256 of all of it: about 9 MB) and `<stem>.kfc_resources` (size,
//!   time, SHA-256 of its first and last MiB: about 200 MB is too much to read every start),
//! - both working backups (size and time),
//! - while exports are on: what the pass's packages used in the export folder, and nothing else
//!   there. The pass notes every path it wrote, read, looked for, renamed, copied or deleted
//!   through the export API, and every folder it listed (`ExportTouches`); the record keeps each
//!   one's state: a file's size and SHA-256 (of its first and last MiB plus its time when it is
//!   over 16 MiB), a folder, nothing there, or a listed folder's names; a link by where it leads
//!   and what is there, as the export API follows links. A pass that used a path the record cannot
//!   name leaves no record. Pregame exporters are not scoped to a folder of their own: they write
//!   flat files at the top of the export folder (XHL Area Harvest, Auto Loot Plus) as well as
//!   folders (Unified EML Tweaks), and runtime mods write next to them while the game runs
//!   (Unified Tweaks Live, World Editor, native DLLs, diagnostics). A record of the whole export
//!   folder would run the whole pass again after any such runtime write.
//!
//! Anything that cannot be read, a record of another scheme, or any difference means "apply".

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::{Arc, Mutex},
    time::UNIX_EPOCH,
};

const SCHEME: &str = "shroudforge-prepared 1";
/// The part of `<stem>.kfc_resources` hashed at each end.
const EDGE: u64 = 1 << 20;
/// A pass that used more paths of the export folder than this is not recorded: the next start
/// runs the pass as before.
const MAX_EXPORT_ENTRIES: usize = 50_000;
/// An export file larger than this is known by its size, time and the SHA-256 of its first and
/// last `EDGE` bytes instead of all of it.
const WHOLE_EXPORT_HASH: u64 = 16 << 20;

/// What the pass ran with, besides the game files.
pub struct PassInputs<'a> {
    /// `shroudforge_package::prepared::fingerprint` of the plan the pass applied.
    pub fingerprint: &'a str,
    /// loader config `exports.enabled` at the pass.
    pub exports_enabled: bool,
    /// The export folder, while exports are on (`exports.enabled`). Every pregame package may use
    /// the export API then, with the `export` capability or without it (the API checks the switch).
    /// Only what the pass used there (`ExportTouches`) is recorded and compared.
    pub exporters: Option<&'a Path>,
}

/// How the pass used a path below the export folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Touch {
    /// A file the pass wrote, read, looked for, renamed, copied or deleted.
    Path,
    /// A folder the pass listed.
    Listing,
}

/// What the startup pass did in the export folder through ShroudForge's export API (`io.export`,
/// `io.export_exists`, `io.read_export_to_string`, `io.export_list`, `io.export_rename`,
/// `io.export_copy`, `io.export_delete`): the paths relative to the export folder, `/` between
/// their parts. The loader hands one to the pass (`RunOptions::export_touches`) and records it.
#[derive(Clone, Debug, Default)]
pub struct ExportTouches(Arc<Mutex<Noted>>);

#[derive(Debug, Default)]
struct Noted {
    touched: BTreeSet<(Touch, String)>,
    /// The pass used a path the record cannot name (a part with `:`, such as an NTFS
    /// stream): `record` then writes no record, so the next start runs the pass.
    unnamed: bool,
}

impl ExportTouches {
    /// A path the pass wrote, read, looked for, renamed, copied or deleted.
    pub fn path(&self, relative: &str) {
        self.add(Touch::Path, relative);
    }

    /// A folder the pass listed (`""` is the export folder itself).
    pub fn listing(&self, relative: &str) {
        self.add(Touch::Listing, relative);
    }

    fn add(&self, touch: Touch, relative: &str) {
        let mut noted = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match normalized(relative) {
            Some(relative) => {
                if noted.touched.len() < MAX_EXPORT_ENTRIES {
                    noted.touched.insert((touch, relative));
                } else if !noted.touched.contains(&(touch, relative)) {
                    noted.unnamed = true;
                }
            }
            None => noted.unnamed = true,
        }
    }

    /// Everything noted so far.
    pub fn touched(&self) -> BTreeSet<(Touch, String)> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .touched
            .clone()
    }

    /// Whether the pass used a path that is not in `touched` because the record cannot name it.
    fn unnamed(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .unnamed
    }
}

/// A relative path's parts joined with `/`; None for a path that leaves the export folder.
fn normalized(relative: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in relative.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            part if part.contains(':') => return None,
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Capture the completed pass. The loader embeds this value in its single APPLIED write.
/// A failed capture leaves no reusable proof, while the applied mod status can still be shown.
pub fn record(
    root: &Path,
    file_name: &str,
    inputs: &PassInputs,
    touches: &ExportTouches,
) -> Result<Value, String> {
    let touched = touches.touched();
    if touches.unnamed() {
        return Err("the pass used a path of the export folder the record cannot name".into());
    }
    if touched.len() > MAX_EXPORT_ENTRIES {
        return Err(format!(
            "the pass used more than {MAX_EXPORT_ENTRIES} paths of the export folder"
        ));
    }
    capture(root, file_name, inputs, &touched)
}

/// `Ok` when the record is there and every part of it still holds; otherwise `Err` says what did
/// not. Whatever cannot be read or checked is an `Err` too: the caller then applies the asset mods
/// as before.
pub fn current(root: &Path, file_name: &str, inputs: &PassInputs) -> Result<(), String> {
    let applied = crate::config::read_document(root, crate::documents::APPLIED)?;
    if applied["status"] != "applied" || applied["target"] != file_name {
        return Err("the asset pass is not applied for this target".into());
    }
    let recorded = &applied["preparedFiles"];
    if recorded["scheme"] != SCHEME {
        return Err("the record is of another scheme".into());
    }
    // the paths the last pass used in the export folder, to be looked at again
    let touched = match (&inputs.exporters, recorded_touches(&recorded["exports"])) {
        (None, _) => BTreeSet::new(),
        (Some(_), Some(touched)) => touched,
        (Some(_), None) => return Err("exports differs from the last pass".into()),
    };
    let now = capture(root, file_name, inputs, &touched)?;
    for key in [
        "scheme",
        "target",
        "fingerprint",
        "exportsEnabled",
        "build",
        "files",
        "exports",
    ] {
        if recorded.get(key) != now.get(key) {
            return Err(format!("{key} differs from the last pass"));
        }
    }
    Ok(())
}

fn capture(
    root: &Path,
    file_name: &str,
    inputs: &PassInputs,
    touched: &BTreeSet<(Touch, String)>,
) -> Result<Value, String> {
    let file = |suffix: &str| root.join(format!("{file_name}.{suffix}"));
    Ok(json!({
        "scheme": SCHEME,
        "target": file_name,
        "fingerprint": inputs.fingerprint,
        "exportsEnabled": inputs.exports_enabled,
        "build": steam_build(root, file_name),
        "files": {
            "kfc": with_hash(&file("kfc"), None)?,
            "kfcResources": with_hash(&file("kfc_resources"), Some(EDGE))?,
            "kfcBackup": identity(&file("kfc.bak"))?,
            "kfcResourcesBackup": identity(&file("kfc_resources.bak"))?,
        },
        "exports": match inputs.exporters {
            Some(dir) => json!({"touched": export_state(dir, touched)?}),
            None => Value::Null,
        },
    }))
}

fn modified_nanos(metadata: &fs::Metadata) -> Result<String, String> {
    let time = metadata.modified().map_err(|error| error.to_string())?;
    // Before 1970 or unreadable: no stamp to trust.
    let since = time
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?;
    Ok(since.as_nanos().to_string())
}

/// Size and last-write time of a regular file; a missing file is recorded as missing.
fn identity(path: &Path) -> Result<Value, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(json!({
            "size": metadata.len(),
            "modified": modified_nanos(&metadata)?,
        })),
        Ok(_) => Err(format!("{} is not a regular file", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// `identity` plus a SHA-256 of the whole file, or of its first and last `edge` bytes.
fn with_hash(path: &Path, edge: Option<u64>) -> Result<Value, String> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    let mut file = fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut hash = Sha256::new();
    let mut take = |file: &mut fs::File, mut left: u64| -> Result<(), String> {
        let mut buffer = vec![0u8; 1 << 16];
        while left > 0 {
            let want = buffer
                .len()
                .min(usize::try_from(left).unwrap_or(usize::MAX));
            let count = file
                .read(&mut buffer[..want])
                .map_err(|error| format!("{}: {error}", path.display()))?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
            left -= count as u64;
        }
        Ok(())
    };
    let length = metadata.len();
    match edge {
        Some(edge) if length > edge * 2 => {
            take(&mut file, edge)?;
            file.seek(SeekFrom::End(-(edge as i64)))
                .map_err(|error| format!("{}: {error}", path.display()))?;
            take(&mut file, edge)?;
        }
        _ => take(&mut file, length)?,
    }
    // The file must not have changed while it was read.
    let after = fs::metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if after.len() != length || modified_nanos(&after)? != modified_nanos(&metadata)? {
        return Err(format!("{} changed while it was read", path.display()));
    }
    Ok(json!({
        "size": length,
        "modified": modified_nanos(&metadata)?,
        "sha256": format!("{:x}", hash.finalize()),
    }))
}

/// The (kind, path) pairs of a record's `exports.touched`; None when it has none (a record of a
/// pass without pregame exporters) or it is not that shape.
fn recorded_touches(exports: &Value) -> Option<BTreeSet<(Touch, String)>> {
    let mut touched = BTreeSet::new();
    let entries = exports.get("touched")?.as_array()?;
    if entries.len() > MAX_EXPORT_ENTRIES {
        return None;
    }
    for entry in entries {
        let touch = match entry.get(0)?.as_str()? {
            "path" => Touch::Path,
            "listing" => Touch::Listing,
            _ => return None,
        };
        touched.insert((touch, normalized(entry.get(1)?.as_str()?)?));
    }
    Some(touched)
}

/// For each path the pass used, sorted: [kind, path, state now].
fn export_state(dir: &Path, touched: &BTreeSet<(Touch, String)>) -> Result<Vec<Value>, String> {
    touched
        .iter()
        .map(|(touch, relative)| {
            let path = relative
                .split('/')
                .filter(|part| !part.is_empty())
                .fold(dir.to_path_buf(), |path, part| path.join(part));
            Ok(match touch {
                Touch::Path => json!(["path", relative, path_state(&path)?]),
                Touch::Listing => json!(["listing", relative, listing_state(&path)?]),
            })
        })
        .collect()
}

/// A file's size and SHA-256 (no time: a runtime mod or the pass writing the same bytes again is no
/// change), `"folder"`, a link by what it leads to (`linked`), `"other"`, or null when nothing is
/// there.
fn path_state(path: &Path) -> Result<Value, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => linked(path, path_state),
        Ok(metadata) if metadata.is_file() => {
            let large = metadata.len() > WHOLE_EXPORT_HASH;
            let hashed = with_hash(path, large.then_some(EDGE))?;
            Ok(if large {
                hashed
            } else {
                json!({"size": hashed["size"], "sha256": hashed["sha256"]})
            })
        }
        Ok(metadata) if metadata.is_dir() => Ok(Value::from("folder")),
        Ok(_) => Ok(Value::from("other")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// The export API follows links (`io.read_export_to_string` and `io.export_list` resolve them), so
/// a link is known by where it leads and the state of what is there; null where it leads nowhere.
/// The resolved path holds no link, so `state` does not come back here.
fn linked(path: &Path, state: fn(&Path) -> Result<Value, String>) -> Result<Value, String> {
    match fs::canonicalize(path) {
        Ok(target) => Ok(json!({"link": target.to_string_lossy(), "state": state(&target)?})),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(json!({"link": null})),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// The sorted names of a listed folder's entries, with their kind (a link with where it leads, as
/// `io.export_list` names it by that); null when it is not there, `"not a folder"` when something
/// else is, and a link to a folder by what it leads to (`linked`).
fn listing_state(path: &Path) -> Result<Value, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => return linked(path, listing_state),
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Ok(Value::from("not a folder")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))? {
        let entry = entry.map_err(|error| format!("{}: {error}", path.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        names.push(match entry.file_type() {
            Ok(kind) if kind.is_symlink() => {
                let target = fs::canonicalize(entry.path())
                    .ok()
                    .map(|target| target.to_string_lossy().into_owned());
                json!([name, "link", target])
            }
            Ok(kind) if kind.is_dir() => json!([name, "folder"]),
            Ok(kind) if kind.is_file() => json!([name, "file"]),
            Ok(_) => json!([name, "other"]),
            Err(error) => return Err(format!("{}: {error}", entry.path().display())),
        });
        if names.len() > MAX_EXPORT_ENTRIES {
            return Err(format!(
                "{} has more than {MAX_EXPORT_ENTRIES} entries",
                path.display()
            ));
        }
    }
    names.sort_by(|a, b| a[0].as_str().cmp(&b[0].as_str()));
    Ok(Value::from(names))
}

/// Steam's build id of the installation (`buildid` in `steamapps/appmanifest_<app>.acf`), or null
/// where Steam's manifest is not there (a server installed without Steam).
fn steam_build(root: &Path, file_name: &str) -> Value {
    let app = if file_name == "enshrouded_server" {
        "2278520"
    } else {
        "1203620"
    };
    let Some(steamapps) = root.parent().and_then(Path::parent) else {
        return Value::Null;
    };
    let Ok(text) = fs::read_to_string(steamapps.join(format!("appmanifest_{app}.acf"))) else {
        return Value::Null;
    };
    text.lines()
        .find_map(|line| {
            let mut parts = line.split('"').filter(|part| !part.trim().is_empty());
            (parts.next()?.eq_ignore_ascii_case("buildid"))
                .then(|| parts.next().map(str::to_owned))
                .flatten()
        })
        .map(Value::from)
        .unwrap_or(Value::Null)
}

#[cfg(test)]
#[path = "prepared_game_files_tests.rs"]
mod tests;
