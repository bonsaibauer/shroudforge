use crate::{Connection, Result, message, read_limited};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    path::Path,
};

const MANIFEST: &str = "shroudforge/version.json";
const DLL: &str = "dinput8.dll";
const MAX: u64 = 256 * 1024 * 1024;
const UPLOAD: &str = "shroudforge/.upload";

fn allowed(name: &str) -> bool {
    if matches!(name, MANIFEST | DLL | "shroudforge/licenses/SDL3.txt") {
        return true;
    }
    (name.starts_with("shroudforge/runtime/profiles/enshrouded/server/")
        || name.starts_with("shroudforge/runtime/profiles/mod-profiles/"))
        && (name.ends_with(".json") || name.ends_with(".md"))
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.ends_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Serialize, PartialEq)]
pub struct Plan {
    pub version: String,
    pub build: String,
    pub changes: Vec<String>,
    pub removed: Vec<String>,
    pub added: Vec<String>,
    pub bytes: usize,
    previous: BTreeMap<String, String>,
    published: BTreeMap<String, Option<String>>,
    server_release: [Option<String>; 3],
    bootstrap: String,
}

const MOD_CONFIGS: [&str; 2] = ["mod.json", "extended.mod.json"];

#[derive(PartialEq)]
struct ModTarget {
    id: String,
    previous: Option<[Option<String>; 2]>,
}

pub struct Package {
    mods: BTreeMap<String, ModTarget>,
    files: BTreeMap<String, Vec<u8>>,
    manifest: Value,
    index: Option<std::path::PathBuf>,
    repair: bool,
}

impl Package {
    pub fn new_mod(id: &str, path: &Path) -> Result<Self> {
        if !crate::workspace::valid(id) {
            return Err("Invalid mod ID".into());
        }
        let mut files = BTreeMap::new();
        let mut pending = vec![(path.to_owned(), format!("mods/{id}"))];
        let mut remaining = MAX;
        let mut seen = BTreeSet::new();
        while let Some((dir, prefix)) = pending.pop() {
            for entry in std::fs::read_dir(dir).map_err(message)? {
                let entry = entry.map_err(message)?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "Invalid filename")?;
                let key = format!("{prefix}/{name}");
                if !crate::workspace::valid(&name)
                    || !seen.insert(key.to_lowercase())
                    || seen.len() > 4096
                {
                    return Err(format!("Invalid mod path: {key}"));
                }
                let kind = entry.file_type().map_err(message)?;
                if kind.is_dir() {
                    pending.push((entry.path(), key));
                } else if kind.is_file() {
                    let bytes =
                        read_limited(File::open(entry.path()).map_err(message)?, remaining)?;
                    remaining -= bytes.len() as u64;
                    files.insert(key, bytes);
                } else {
                    return Err("Unsupported file type".into());
                }
            }
        }
        let manifest: Value = serde_json::from_slice(
            files
                .get(&format!("mods/{id}/mod.json"))
                .ok_or("Missing mod.json")?,
        )
        .map_err(message)?;
        if manifest["id"] != id {
            return Err("Unexpected mod identity".into());
        }
        Ok(Self {
            files,
            manifest: serde_json::json!({"version":id,"build":manifest["version"]}),
            mods: BTreeMap::from([(
                id.to_owned(),
                ModTarget {
                    id: id.to_owned(),
                    previous: None,
                },
            )]),
            index: None,
            repair: false,
        })
    }

    pub fn replace_mod(mut self, previous: &Path) -> Result<Self> {
        let (_, mut target) = self.mods.pop_first().ok_or("Missing staged mod identity")?;
        if !self.mods.is_empty() || target.previous.is_some() {
            return Err("Select one staged mod to replace".into());
        }
        let id = &target.id;
        let name = previous
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| crate::workspace::valid(name))
            .ok_or("Invalid existing mod folder")?;
        let installed: Value = serde_json::from_slice(&read_limited(
            File::open(previous.join("mod.json")).map_err(message)?,
            2 * 1024 * 1024,
        )?)
        .map_err(message)?;
        if installed["id"] != id.as_str() {
            return Err("The installed mod and selected package have different IDs".into());
        }
        let prefix = format!("mods/{id}/");
        self.files = self
            .files
            .into_iter()
            .map(|(key, data)| (format!("mods/{name}/{}", &key[prefix.len()..]), data))
            .collect();
        let fingerprint = |file: &str| {
            let path = previous.join(file);
            if path.exists() {
                let bytes = read_limited(File::open(path).map_err(message)?, 2 * 1024 * 1024)?;
                Ok::<_, String>(Some(hash(&bytes)))
            } else {
                Ok(None)
            }
        };
        target.previous = Some([fingerprint(MOD_CONFIGS[0])?, fingerprint(MOD_CONFIGS[1])?]);
        self.mods.insert(name.to_owned(), target);
        Ok(self)
    }

    pub fn merge_mod(&mut self, package: Self) -> Result<()> {
        if package.mods.is_empty()
            || package.index.is_some()
            || package.manifest["package"].is_string()
        {
            return Err("Expected staged server mods".into());
        }
        for (folder, target) in &package.mods {
            if self.mods.iter().any(|(name, previous)| {
                (name.eq_ignore_ascii_case(folder) || previous.id == target.id)
                    && (name != folder || previous != target)
            }) {
                return Err(format!("Conflicting mod target: {folder}"));
            }
        }
        if package.files.iter().any(|(path, bytes)| {
            self.files
                .get(path)
                .is_some_and(|existing| existing != bytes)
        }) {
            return Err("Mod installation paths overlap with different contents".into());
        }
        let extra = package
            .files
            .iter()
            .filter(|(path, _)| !self.files.contains_key(*path));
        let bytes = self.files.values().map(Vec::len).sum::<usize>()
            + extra.clone().map(|(_, bytes)| bytes.len()).sum::<usize>();
        if bytes as u64 > MAX || self.files.len() + extra.count() > 4096 {
            return Err("Server mod batch exceeds the transfer limit".into());
        }
        self.mods.extend(package.mods);
        self.files.extend(package.files);
        Ok(())
    }

    pub fn open(path: &Path, sha256: &str) -> Result<Self> {
        let data = read_limited(File::open(path).map_err(message)?, MAX)?;
        if !hash(&data).eq_ignore_ascii_case(sha256) {
            return Err("ZIP SHA-256 mismatch".into());
        }
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(message)?;
        if archive.len() > 4096 {
            return Err("Too many files".into());
        }
        let mut files = BTreeMap::new();
        let mut names = BTreeSet::new();
        let mut remaining = MAX;
        for i in 0..archive.len() {
            let item = archive.by_index(i).map_err(message)?;
            let name = item.name().map_err(message)?.into_owned();
            if !allowed(&name) || !names.insert(name.to_ascii_lowercase()) || !item.is_file() {
                return Err(format!("Unexpected server package entry: {name}"));
            }
            let bytes = read_limited(item, remaining)?;
            remaining -= bytes.len() as u64;
            files.insert(name, bytes);
        }
        let manifest: Value =
            serde_json::from_slice(files.get(MANIFEST).ok_or("Missing version.json")?)
                .map_err(message)?;
        let managed = manifest["managedPaths"]
            .as_array()
            .ok_or("Missing managedPaths")?;
        if manifest["package"] != "server"
            || manifest["updaterIncluded"] != false
            || !files.contains_key(DLL)
            || !files.keys().any(|k| k.contains("/enshrouded/server/"))
            || managed.len() != files.len()
            || files
                .keys()
                .any(|key| !managed.iter().any(|m| m.as_str() == Some(key)))
        {
            return Err("Invalid server manifest".into());
        }
        for (name, data) in &files {
            if name != MANIFEST && manifest["files"][name] != hash(data) {
                return Err(format!("Invalid hash: {name}"));
            }
        }
        Ok(Self {
            files,
            manifest,
            mods: BTreeMap::new(),
            index: None,
            repair: false,
        })
    }

    pub(crate) fn settings(
        files: BTreeMap<String, Vec<u8>>,
        base: BTreeMap<String, String>,
        index: std::path::PathBuf,
    ) -> Self {
        Self {
            files,
            manifest: serde_json::json!({"version":"Mods","build":"","files":base}),
            mods: BTreeMap::new(),
            index: Some(index),
            repair: false,
        }
    }

    /// An explicitly reviewed repair may replace damaged managed program files.
    pub fn for_repair(mut self) -> Self {
        self.repair = true;
        self
    }
    pub fn version(&self) -> Option<(&str, u64)> {
        let version = self.manifest["version"].as_str()?;
        let build = &self.manifest["build"];
        Some((
            version,
            build.as_u64().or_else(|| build.as_str()?.parse().ok())?,
        ))
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
    fn record_uploaded(&self) -> Result<()> {
        if let Some(index) = &self.index {
            let workspace = index
                .parent()
                .and_then(Path::parent)
                .ok_or("Missing server workspace")?;
            let _guard = shroudforge_loader_config::config::installation_lock(workspace)?;
            let baseline = self.manifest["files"]
                .as_object()
                .ok_or("Missing package baseline")?;
            let file = match File::open(index) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(message(error)),
            };
            let current = read_limited(file, 2 * 1024 * 1024)?;
            let mut hashes: BTreeMap<String, String> =
                serde_json::from_slice(&current).map_err(message)?;
            for (name, data) in &self.files {
                let previous = baseline.get(name).and_then(Value::as_str);
                let manifest = format!(
                    "{}/mod.json",
                    name.rsplit_once('/').ok_or("Missing mod folder")?.0
                );
                if hashes.get(name).map(String::as_str) == previous
                    && hashes.get(&manifest).map(String::as_str)
                        == baseline.get(&manifest).and_then(Value::as_str)
                {
                    hashes.insert(name.clone(), hash(data));
                }
            }
            let tmp = tempfile::NamedTempFile::new_in(index.parent().unwrap()).map_err(message)?;
            serde_json::to_writer(tmp.as_file(), &hashes).map_err(message)?;
            tmp.persist(index).map_err(message)?;
        }
        Ok(())
    }
    pub fn confirmation(&self, server: &crate::Server, plan: &Plan) -> Result<String> {
        Ok(hash(
            &serde_json::to_vec(&(
                server,
                plan,
                self.files
                    .iter()
                    .map(|(k, v)| (k, hash(v)))
                    .collect::<Vec<_>>(),
            ))
            .map_err(message)?,
        ))
    }

    pub fn plan(&self, server: &mut Connection) -> Result<Plan> {
        self.plan_with_lease(server, false)
    }

    fn plan_with_lease(&self, server: &mut Connection, owns_staging: bool) -> Result<Plan> {
        let (status, installed) = server.status_with_manifest()?;
        if status.recovery_required && !owns_staging {
            return Err("Previous upload incomplete. Inspect shroudforge/.upload/plan.json before continuing.".into());
        }
        for (folder, target) in &self.mods {
            if let Some(previous) = &target.previous {
                let directory = format!("mods/{folder}");
                let list = server.list(&directory)?;
                for (file, expected) in MOD_CONFIGS.into_iter().zip(previous) {
                    let actual = if list.iter().any(|entry| entry == file) {
                        Some(hash(
                            &server.read(&format!("{directory}/{file}"), 2 * 1024 * 1024)?,
                        ))
                    } else {
                        None
                    };
                    if &actual != expected {
                        return Err(format!("Mod changed on the server: {folder}"));
                    }
                }
            } else if status
                .mods
                .iter()
                .any(|name| name.eq_ignore_ascii_case(folder))
            {
                return Err(format!("Mod folder already exists: {folder}"));
            }
        }
        let server_release = self.manifest["package"] == "server";
        let repairing_files = self.repair && status.installed && server_release;
        let old = if self.index.is_some() {
            self.manifest.clone()
        } else if server_release {
            if installed["package"] == "client"
                || (installed.get("package").is_none() && installed["version"].is_string())
            {
                return Err("Cannot replace a standalone installation".into());
            }
            installed
        } else {
            Value::Null
        };
        let mut listings = BTreeMap::new();
        listings.insert(String::new(), server.list("")?);
        let mut bootstrap = DLL;
        if server_release {
            let root_files = &listings[""];
            if root_files.iter().any(|name| name == "dinput8-chain.ini") {
                let bytes = server.read("dinput8-chain.ini", 256 * 1024)?;
                if shroudforge_loader_config::dinput8_chain::parse_bytes(&bytes, "Kiln")?
                    .into_iter().any(|entry| entry.is_ok_and(|entry| entry.eq_ignore_ascii_case("shroudforge-loader.dll"))) {
                    bootstrap = "shroudforge-loader.dll";
                }
            }
            if bootstrap == DLL && root_files.iter().any(|name| name == DLL)
                && shroudforge_loader_config::dinput8_chain::is_kiln_proxy(&server.read(DLL, MAX)?) {
                return Err("Kiln owns dinput8.dll. Add shroudforge-loader.dll to dinput8-chain.ini [Chain] before remote deployment".into());
            }
        }
        let mut plan = Plan {
            version: self.manifest["version"]
                .as_str()
                .ok_or("Invalid version")?
                .to_owned(),
            build: self.manifest["build"]
                .as_str()
                .ok_or("Invalid build")?
                .to_owned(),
            changes: vec![],
            removed: vec![],
            added: vec![],
            bytes: 0,
            previous: BTreeMap::new(),
            published: BTreeMap::new(),
            server_release: [status.version, status.build, status.game_version],
            bootstrap: bootstrap.into(),
        };
        for (artifact, data) in &self.files {
            let path = if artifact == DLL { &plan.bootstrap } else { artifact };
            let mut dir = String::new();
            let mut exists = true;
            for part in path.split('/') {
                if !listings.contains_key(&dir) {
                    listings.insert(dir.clone(), server.list(&dir)?);
                }
                if !listings[&dir].iter().any(|name| name == part) {
                    exists = false;
                    break;
                }
                if !dir.is_empty() {
                    dir.push('/');
                }
                dir.push_str(part);
            }
            if self.index.is_some() {
                let folder = path.rsplit_once('/').unwrap().0;
                let identity = format!("{folder}/mod.json");
                if old["files"][&identity] != hash(&server.read(&identity, 2097152)?)
                    || (!exists && old["files"].get(path).is_some())
                {
                    return Err(format!("Server mod changed: {folder}"));
                }
            }
            if exists {
                let digest = hash(&server.read(path, MAX)?);
                if digest == hash(data) {
                    continue;
                }
                let replaces_selected_mod = path
                    .strip_prefix("mods/")
                    .and_then(|path| path.split_once('/'))
                    .and_then(|(folder, _)| self.mods.get(folder))
                    .is_some_and(|target| target.previous.is_some());
                if path != MANIFEST
                    && !replaces_selected_mod
                    && old["files"][artifact] != digest
                    && !(repairing_files && allowed(path))
                {
                    return Err(format!("Unmanaged or locally modified file: {path}"));
                }
                plan.previous.insert(path.clone(), digest);
            } else {
                plan.added.push(path.clone());
            }
            plan.published.insert(path.clone(), Some(hash(data)));
            plan.changes.push(path.clone());
            plan.bytes += data.len();
        }
        if self.manifest["package"] == "server"
            && let Some(paths) = old["managedPaths"].as_array()
        {
            for path in paths.iter().filter_map(Value::as_str) {
                if (!allowed(path) && !matches!(path, "dbghelp.dll" | "winmm.dll"))
                    || self.files.contains_key(path)
                {
                    continue;
                }
                let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
                if !listings.contains_key(parent) {
                    // Older profile folders may have been removed by the operator.
                    let Ok(entries) = server.list(parent) else {
                        continue;
                    };
                    listings.insert(parent.to_owned(), entries);
                }
                if !listings[parent].iter().any(|entry| entry == name) {
                    continue;
                }
                let digest = hash(&server.read(path, MAX)?);
                if old["files"][path] != digest {
                    if repairing_files {
                        continue;
                    }
                    return Err(format!("Locally modified obsolete file: {path}"));
                }
                plan.previous.insert(path.to_owned(), digest);
                plan.published.insert(path.to_owned(), None);
                plan.changes.push(path.to_owned());
                plan.removed.push(path.to_owned());
            }
        }
        plan.removed.sort();
        plan.changes.sort_by_key(|s| match s.as_str() {
            MANIFEST => 3,
            DLL => 2,
            name if name.ends_with("/mod.json") => 1,
            _ => 0,
        });
        Ok(plan)
    }

    /// The caller confirms the stopped server and this exact plan before writing.
    pub fn deploy(&self, server: &mut Connection, confirmed: &Plan) -> Result<()> {
        if self.plan(server)? != *confirmed {
            return Err("Server changed. Review the plan again.".into());
        }
        if confirmed.changes.is_empty() {
            return self.record_uploaded();
        }
        if !server.list("")?.iter().any(|name| name == "shroudforge") {
            server.mkdir("shroudforge")?;
        }
        let staging = UPLOAD;
        server
            .mkdir(staging)
            .map_err(|e| format!("Check for a previous incomplete upload: {e}"))?;
        let staged = (|| {
            let plan = serde_json::to_vec(confirmed).map_err(message)?;
            server.upload(&format!("{staging}/plan.json"), &plan)?;
            for (i, path) in confirmed.changes.iter().enumerate() {
                let artifact = if path == &confirmed.bootstrap { DLL } else { path.as_str() };
                let Some(data) = self.files.get(artifact) else {
                    continue;
                };
                let tmp = format!("{staging}/{i}.new");
                server.upload(&tmp, data)?;
                if server.read(&tmp, data.len() as u64)? != *data {
                    return Err(format!("Upload verification failed: {path}"));
                }
            }
            if self.plan_with_lease(server, true)? != *confirmed {
                return Err("Server changed during staging. Review the plan again.".into());
            }
            let mut dirs = BTreeSet::new();
            for path in &confirmed.changes {
                let mut dir = String::new();
                for component in path.split('/').take(path.matches('/').count()) {
                    let next = if dir.is_empty() {
                        component.into()
                    } else {
                        format!("{dir}/{component}")
                    };
                    if dirs.insert(next.clone())
                        && !server.list(&dir)?.iter().any(|entry| entry == component)
                    {
                        server.mkdir(&next)?;
                    }
                    dir = next;
                }
            }
            Ok::<_, String>(())
        })();
        if let Err(error) = staged {
            return Err(discard_staging(server, confirmed, error));
        }
        let mut journal = vec![];
        let result = (|| {
            for (i, path) in confirmed.changes.iter().enumerate() {
                let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
                let exists = server.list(parent)?.iter().any(|p| p == name);
                if let Some(expected) = confirmed.previous.get(path) {
                    if !exists || hash(&server.read(path, MAX)?) != *expected {
                        return Err(format!("Server changed during transfer: {path}"));
                    }
                    let backup = format!("{staging}/{i}.old");
                    server.rename(path, &backup)?;
                    journal.push((path.clone(), backup.clone(), None));
                    if hash(&server.read(&backup, MAX)?) != *expected {
                        return Err(format!("Server changed while backing up: {path}"));
                    }
                } else if exists {
                    return Err(format!("Destination appeared during transfer: {path}"));
                }
                let artifact = if path == &confirmed.bootstrap { DLL } else { path.as_str() };
                let Some(expected) = self.files.get(artifact) else {
                    continue;
                };
                let temp = format!("{staging}/{i}.new");
                server.rename(&temp, path)?;
                journal.push((temp, path.clone(), Some(hash(expected))));
                if server.read(path, expected.len() as u64)? != *expected {
                    return Err(format!("Published file verification failed: {path}"));
                }
            }
            Ok::<_, String>(())
        })();
        if let Err(error) = result {
            for (from, to, digest) in journal.into_iter().rev() {
                let rollback = (|| {
                    let (parent, name) = from.rsplit_once('/').unwrap_or(("", &from));
                    if server.list(parent)?.iter().any(|entry| entry == name) {
                        return Err(format!("Destination changed during rollback: {from}"));
                    }
                    if let Some(digest) = digest
                        && hash(&server.read(&to, MAX)?) != digest
                    {
                        return Err(format!("Published file changed during rollback: {to}"));
                    }
                    server.rename(&to, &from)
                })();
                if let Err(rollback) = rollback {
                    return Err(format!(
                        "{error}. Recovery required in {staging}: {rollback}"
                    ));
                }
            }
            if !self
                .plan_with_lease(server, true)
                .is_ok_and(|plan| plan == *confirmed)
            {
                return Err(format!("{error}. Recovery required in {staging}."));
            }
            return Err(discard_staging(
                server,
                confirmed,
                format!("{error}. Previous files restored."),
            ));
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(message)?
            .as_nanos();
        server
            .rename(staging, &format!("shroudforge/backup-{stamp}"))
            .map_err(|e| format!("Installed. Backup remains in {staging}: {e}"))?;
        self.record_uploaded()
    }
}

fn discard_staging(server: &mut Connection, plan: &Plan, error: String) -> String {
    let cleanup = (|| {
        let files = server.list(UPLOAD)?;
        for name in &files {
            if name != "plan.json"
                && !name
                    .strip_suffix(".new")
                    .and_then(|i| i.parse::<usize>().ok())
                    .is_some_and(|i| i < plan.changes.len())
            {
                return Err(format!("Unexpected staged file: {name}"));
            }
        }
        for name in files {
            server.remove_file(&format!("{UPLOAD}/{name}"))?;
        }
        server.remove_empty_dir(UPLOAD)
    })();
    match cleanup {
        Ok(()) => error,
        Err(cleanup) => format!("{error}. Inspect {UPLOAD}: {cleanup}"),
    }
}

#[test]
fn catalog_packages_reuse_the_existing_folder_and_reject_overlaps() {
    let fixture = tempfile::tempdir().unwrap();
    let make = |folder: &str, id: &str| {
        let path = fixture.path().join(folder);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(
            path.join("mod.json"),
            serde_json::json!({"id":id,"version":"1.0.0"}).to_string(),
        )
        .unwrap();
        path
    };
    let old = make("Example-previous", "example");
    let new = make("example", "example");
    let dependency = make("dep", "dep");
    let unrelated = make("other", "other");
    assert!(
        Package::new_mod("example", &new)
            .unwrap()
            .replace_mod(&unrelated)
            .is_err()
    );
    let mut batch = Package::new_mod("example", &new)
        .unwrap()
        .replace_mod(&old)
        .unwrap();
    batch
        .merge_mod(Package::new_mod("dep", &dependency).unwrap())
        .unwrap();
    assert!(batch.files.contains_key("mods/Example-previous/mod.json"));
    assert!(batch.files.contains_key("mods/dep/mod.json"));
    batch
        .merge_mod(Package::new_mod("dep", &dependency).unwrap())
        .unwrap();
    std::fs::write(
        dependency.join("mod.json"),
        r#"{"id":"dep","version":"2.0.0"}"#,
    )
    .unwrap();
    assert!(
        batch
            .merge_mod(Package::new_mod("dep", &dependency).unwrap())
            .is_err()
    );
}

#[test]
fn upload_receipt_keeps_a_newer_workspace_baseline_and_other_mods() {
    let workspace = tempfile::tempdir().unwrap();
    let mods = workspace.path().join("mods");
    std::fs::create_dir(&mods).unwrap();
    let index = mods.join(".shroudforge-baseline.json");
    let path = "mods/example/extended.mod.json";
    let manifest = "mods/example/mod.json";
    let other = "mods/other/mod.json";
    let baseline = BTreeMap::from([
        (path.into(), hash(b"old")),
        (manifest.into(), hash(b"manifest")),
    ]);
    let package = Package::settings(
        BTreeMap::from([(path.into(), b"uploaded".to_vec())]),
        baseline.clone(),
        index.clone(),
    );
    let mut latest = baseline;
    latest.insert(path.into(), hash(b"newer"));
    latest.insert(other.into(), hash(b"unrelated"));
    std::fs::write(&index, serde_json::to_vec(&latest).unwrap()).unwrap();
    package.record_uploaded().unwrap();
    let saved: BTreeMap<String, String> =
        serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    assert_eq!(saved, latest);
}
