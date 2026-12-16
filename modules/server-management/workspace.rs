//! A per-profile copy of mod metadata. Never mirror game data or server executables.
use crate::{Connection, Package, Result, Server, message, package::hash, read_limited};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const INDEX: &str = ".shroudforge-baseline.json";
const MAX: u64 = 2 * 1024 * 1024;
type Index = BTreeMap<String, String>;

pub(crate) fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 150
        && !name.starts_with('.')
        && !name.ends_with([' ', '.'])
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !matches!(
            name.split('.')
                .next()
                .unwrap()
                .trim()
                .to_uppercase()
                .as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
}

impl Server {
    fn mods_path(&self, base: &Path) -> PathBuf {
        base.join(self.id()).join("mods")
    }
    pub fn pull_mods(&self, base: &Path, connection: &mut Connection) -> Result<()> {
        let dest = self.mods_path(base);
        let parent = dest.parent().unwrap();
        fs::create_dir_all(parent).map_err(message)?;
        let base_state = {
            let _guard = shroudforge_loader_config::config::installation_lock(parent)?;
            read_baseline_revision(&dest)?
        };
        let stage = tempfile::tempdir_in(parent).map_err(message)?;
        let next = stage.path().join("mods");
        fs::create_dir(&next).map_err(message)?;
        let mut baseline = Index::new();
        let mut remaining = 32 * 1024 * 1024u64;
        let status = connection.status()?;
        if status.recovery_required || status.mods.len() > 1024 {
            return Err("Cannot safely refresh server files".into());
        }
        for name in status.mods {
            if !valid(&name) || name.to_ascii_lowercase().ends_with(".zip") {
                continue;
            }
            let folder = format!("mods/{name}");
            let listing = connection.list(&folder)?;
            if !listing.iter().any(|n| n == "mod.json") {
                continue;
            }
            let local = next.join(&name);
            fs::create_dir(&local).map_err(message)?;
            for file in ["mod.json", "extended.mod.json"] {
                if !listing.iter().any(|n| n == file) {
                    continue;
                }
                let path = format!("{folder}/{file}");
                let data = connection.read(&path, MAX.min(remaining))?;
                remaining -= data.len() as u64;
                if !serde_json::from_slice::<Value>(&data)
                    .map_err(message)?
                    .is_object()
                {
                    return Err(format!("Invalid metadata: {path}"));
                }
                baseline.insert(path, hash(&data));
                fs::write(local.join(file), data).map_err(message)?;
            }
        }
        fs::write(
            next.join(INDEX),
            serde_json::to_vec(&baseline).map_err(message)?,
        )
        .map_err(message)?;
        // The metadata was collected without holding up local UI edits. Verify
        // the saved baseline again under the same lock used by those edits.
        let _guard = shroudforge_loader_config::config::installation_lock(parent)?;
        if read_baseline_revision(&dest)? != base_state {
            return Err("The local server workspace changed during refresh. Try again.".into());
        }
        let old = stage.path().join("previous");
        if dest.exists() {
            if !self.mod_changes(base)?.is_empty() {
                return Err("Pending local mod changes".into());
            }
            fs::rename(&dest, &old).map_err(message)?;
        }
        if let Err(e) = fs::rename(next, &dest) {
            if old.exists() && fs::rename(&old, &dest).is_err() {
                return Err(format!("{e}. Recover from {}", stage.keep().display()));
            }
            return Err(message(e));
        }
        Ok(())
    }

    pub fn mod_changes(&self, base: &Path) -> Result<Package> {
        let dir = self.mods_path(base);
        let index = dir.join(INDEX);
        let baseline: Index =
            serde_json::from_slice(&fs::read(&index).map_err(message)?).map_err(message)?;
        let mut files = BTreeMap::new();
        for path in baseline.keys() {
            let Some(name) = path
                .strip_prefix("mods/")
                .and_then(|s| s.strip_suffix("/mod.json"))
            else {
                continue;
            };
            if !valid(name) {
                return Err("Invalid mod folder".into());
            }
            let local = dir.join(name).join("extended.mod.json");
            let remote = format!("mods/{name}/extended.mod.json");
            if !local.try_exists().map_err(message)? && !baseline.contains_key(&remote) {
                continue;
            }
            if dir.join(name).is_symlink() || local.is_symlink() {
                return Err("Invalid mod link".into());
            }
            let data = read_limited(fs::File::open(local).map_err(message)?, MAX)?;
            if baseline.get(&remote) != Some(&hash(&data)) {
                if !serde_json::from_slice::<Value>(&data)
                    .map_err(message)?
                    .is_object()
                {
                    return Err("Invalid mod settings".into());
                }
                files.insert(remote, data);
            }
        }
        Ok(Package::settings(files, baseline, index))
    }
}

fn read_baseline_revision(mods: &Path) -> Result<Option<String>> {
    match fs::File::open(mods.join(INDEX)) {
        Ok(file) => Ok(Some(hash(&read_limited(file, 2 * 1024 * 1024)?))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(message(error)),
    }
}

#[test]
fn rejects_unsafe_names() {
    for name in ["..", "COM1.json", "a/b", "a\\b", "a:", "bad.", "abc\r\n"] {
        assert!(!valid(name))
    }
    assert!(valid("Mein Mod 1.0"));
}
