//! Local artwork lifecycle and transport for the migrated Kiln extractors.
use crate::{art, message};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use shroudforge_loader_config::{paths, savegame_sets as sets};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

#[derive(Default)]
struct Work {
    active: bool,
    progress: Option<f32>,
    error: Option<String>,
    canceled: bool,
}
static WORK: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<Work>>>>> = LazyLock::new(Default::default);
fn identity(root: &Path) -> Result<String, String> {
    let mut stamp = root.canonicalize().map_err(message)?.display().to_string();
    for file in [
        "enshrouded.exe",
        "enshrouded.kfc",
        "enshrouded.kfc_resources",
    ] {
        let metadata = fs::metadata(root.join(file)).map_err(message)?;
        stamp.push_str(&format!(
            "/{file}/{}/{:?}",
            metadata.len(),
            metadata.modified().map_err(message)?
        ));
    }
    stamp.push_str(&format!(
        "/{}/{}",
        art::editor::RECIPE,
        art::character::RECIPE
    ));
    Ok(sets::hash(stamp.as_bytes()))
}
fn directory(root: &Path) -> Result<PathBuf, String> {
    Ok(paths::cache_dir(root)
        .join("save-editor")
        .join(identity(root)?))
}
fn work(directory: &Path) -> Result<Arc<Mutex<Work>>, String> {
    Ok(WORK
        .lock()
        .map_err(message)?
        .entry(directory.into())
        .or_default()
        .clone())
}
fn externally_busy(directory: &Path) -> bool {
    let Ok(file) = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(directory.join(".prepare.lock"))
    else {
        return false;
    };
    file.try_lock().is_err()
}
pub fn status(root: &Path) -> Result<Value, String> {
    let can_extract =
        root.join("enshrouded.exe").is_file() && root.join("enshrouded.kfc").is_file();
    let cache = if can_extract {
        Some(directory(root)?)
    } else {
        None
    };
    let kind = |name: &str| -> Result<Value, String> {
        let Some(cache) = &cache else {
            return Ok(json!({"present":false,"canExtract":false}));
        };
        let directory = cache.join(name);
        let info = art::read_source(&directory);
        let present = info.is_some()
            && if name == "character" {
                directory.join("index.json").is_file()
            } else {
                directory.join("icons").is_dir()
            };
        let state = work(&directory)?;
        let state = state.lock().map_err(message)?;
        Ok(
            json!({"present":present,"current":present,"canExtract":true,"preparing":state.active || externally_busy(&directory),"progress":state.progress,"error":state.error,"problems":info.as_ref().map(|info| &info.problems),"extracted":info.as_ref().map(|info| &info.extracted)}),
        )
    };
    Ok(json!({"editor":kind("editor")?,"character":kind("character")?}))
}
struct Progress(Arc<Mutex<Work>>);
impl art::Progress for Progress {
    fn report(&mut self, progress: Option<f32>, _message: &str) {
        if let Ok(mut state) = self.0.lock() {
            state.progress = progress;
        }
    }
    fn canceled(&self) -> bool {
        self.0.lock().map_or(true, |state| state.canceled)
    }
}
pub fn cancel(root: &Path, kind: &str) -> Result<Value, String> {
    if !matches!(kind, "editor" | "character") {
        return Err("Invalid editor artwork kind".into());
    }
    work(&directory(root)?.join(kind))?
        .lock()
        .map_err(message)?
        .canceled = true;
    Ok(Value::Null)
}
pub fn prepare(root: &Path, kind: &str) -> Result<Value, String> {
    if !matches!(kind, "editor" | "character") {
        return Err("Invalid editor artwork kind".into());
    }
    let directory = directory(root)?.join(kind);
    fs::create_dir_all(&directory).map_err(message)?;
    let cache_lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(directory.join(".prepare.lock"))
        .map_err(message)?;
    if cache_lock.try_lock().is_err() {
        return Ok(Value::Null);
    }
    let state = work(&directory)?;
    {
        let mut current = state.lock().map_err(message)?;
        if current.active {
            return Ok(Value::Null);
        }
        current.active = true;
        current.progress = Some(0.0);
        current.error = None;
        current.canceled = false;
    }
    let root = root.to_owned();
    let kind = kind.to_owned();
    let output = directory.clone();
    let launch = std::thread::Builder::new()
        .name("save-editor-artwork".into())
        .spawn(move || {
            let _cache_lock = cache_lock;
            let mut progress = Progress(state.clone());
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if kind == "editor" {
                    art::extract_editor(&root, &output, &Default::default(), None, &mut progress)
                } else {
                    art::extract_character(&root, &output, &Default::default(), None, &mut progress)
                }
            }));
            if let Ok(mut current) = state.lock() {
                current.error = match result {
                    Ok(Ok(_)) => None,
                    Ok(Err(error)) if error.code == art::ErrorCode::Canceled => None,
                    Ok(Err(error)) => Some(error.message),
                    Err(_) => Some("Game artwork decoder failed".into()),
                };
                current.active = false;
                current.progress = Some(1.0);
            }
        });
    if let Err(error) = launch {
        let state = work(&directory)?;
        let mut state = state.lock().map_err(message)?;
        state.active = false;
        state.error = Some(error.to_string());
        return Err(error.to_string());
    }
    Ok(Value::Null)
}
pub fn read(root: &Path, name: &str) -> Result<Value, String> {
    let Some((kind, name)) = name.split_once('/') else {
        return Err("Invalid editor artwork name".into());
    };
    if !matches!(kind, "editor" | "character") {
        return Err("Invalid editor artwork kind".into());
    }
    let directory = directory(root)?.join(kind);
    let file = sets::safe_child(&directory, name)?;
    let mime = match file.extension().and_then(|extension| extension.to_str()) {
        Some("webp") => "image/webp",
        Some("json") => "application/json",
        Some("wav") => "audio/wav",
        Some("bin") => "application/octet-stream",
        Some("ktx2") => "image/ktx2",
        _ => return Err("Unsupported artwork file".into()),
    };
    if !file.exists() {
        return Ok(Value::Null);
    }
    let bytes = sets::bytes(&file)?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err("Editor artwork file exceeds the size limit".into());
    }
    Ok(json!({"mime":mime,"data":STANDARD.encode(bytes)}))
}
