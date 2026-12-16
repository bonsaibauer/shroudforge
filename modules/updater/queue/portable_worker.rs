//! Native Unix process and locking adapters for the shared queue.
pub(crate) use crate::check_update_cancelled::check_update_cancelled;
pub(crate) use crate::clear_staged_update::clear_system_update;
pub(crate) use crate::system_stage::stage_system_update;
pub(crate) use crate::write_update_status::write_status;
use std::{
    fs::{self, File},
    path::Path,
    process::Command,
};

pub(crate) fn try_lock(root: &Path, name: &str) -> Result<Option<File>, String> {
    let dir = shroudforge_loader_config::paths::updates_dir(root);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(name))
        .map_err(|e| e.to_string())?;
    match fs2::FileExt::try_lock_exclusive(&file) {
        Ok(()) => Ok(Some(file)),
        Err(error) if error.kind() == fs2::lock_contended_error().kind() => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) fn acquire_queue_worker_mutex(root: &Path) -> Result<Option<File>, String> {
    try_lock(root, ".queue-worker.lock")
}

pub(crate) fn start_system_waiter(root: &Path, token: &str) -> Result<(), String> {
    use std::process::Stdio;
    let exe = if cfg!(target_os = "linux") {
        std::env::var_os("APPIMAGE")
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_file())
    } else {
        None
    }
    .map(Ok)
    .unwrap_or_else(std::env::current_exe)
    .map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .args(["--run-queue", "--root"])
        .arg(root)
        .args(["--run-id", token])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn run_scheduled_worker() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 5 || args[0] != "--run-queue" || args[1] != "--root" || args[3] != "--run-id" {
        return Err("Invalid queue arguments".into());
    }
    let root = Path::new(&args[2]);
    let token = args[4]
        .to_str()
        .filter(|s| !s.is_empty())
        .ok_or("Missing run token")?;
    if !crate::installation::is_game_root(root) {
        return Err("Invalid game root".into());
    }
    let start = std::time::Instant::now();
    let lease = loop {
        if let Some(lock) = acquire_queue_worker_mutex(root)? {
            break lock;
        }
        if start.elapsed().as_secs() >= 30 {
            return Err("Queue worker busy".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let queue = crate::update_queue_storage::try_read_update_queue_value(root)?;
    if queue["run"]["state"] != "running"
        || crate::update_queue_storage::update_queue_run_token(&queue["run"]).as_deref()
            != Some(token)
    {
        return Ok(());
    }
    let _ = shroudforge_logging::initialize(root, false);
    if let Err(e) = crate::run_update_queue(root) {
        crate::record_queue_worker_failure(root, token, &e)?;
        return Err(e);
    }
    drop(lease);
    crate::maintenance_jobs::run_after_install(root)
}

#[derive(Debug)]
pub(crate) struct GameProcess {
    // When the image or working directory could be resolved to this installation.
    pub(crate) exact: bool,
    pub(crate) latest_start_time: Option<u64>,
    pub(crate) prefix: Option<std::path::PathBuf>,
}

fn elapsed_seconds(value: &str) -> Option<u64> {
    let (days, clock) = value.split_once('-').unwrap_or(("0", value));
    let days = days.parse::<u64>().ok()?;
    let fields = clock
        .split(':')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let (hours, minutes, seconds) = match fields.as_slice() {
        [minutes, seconds] => (0, *minutes, *seconds),
        [hours, minutes, seconds] => (*hours, *minutes, *seconds),
        _ => return None,
    };
    (minutes < 60 && seconds < 60).then_some(())?;
    days.checked_mul(86_400)?
        .checked_add(hours.checked_mul(3600)?)?
        .checked_add(minutes * 60)?
        .checked_add(seconds)
}

pub(crate) fn host_game_path(
    root: &Path,
    prefix: Option<&Path>,
    path: &str,
) -> Option<std::path::PathBuf> {
    let normalized = path.trim_matches('"').replace('\\', "/");
    let path = normalized.strip_prefix("//?/").unwrap_or(&normalized);
    if path.starts_with("//") {
        return None;
    }
    if let Some((drive, tail)) = path.split_once(":/") {
        if drive.len() != 1 || !drive.as_bytes()[0].is_ascii_alphabetic() {
            return None;
        }
        let drive = drive.to_ascii_lowercase();
        let base = prefix
            .map(|prefix| prefix.join("dosdevices").join(format!("{drive}:")))
            .filter(|mapping| mapping.is_dir())
            .or_else(|| match drive.as_str() {
                "z" if prefix.is_none() => Some(Path::new("/").to_owned()),
                "c" => prefix.map(|prefix| prefix.join("drive_c")),
                _ => None,
            })?;
        // A missing drive mapping has no identity on the host.
        return Some(base.join(tail.trim_start_matches('/')));
    }
    Some(root.join(path))
}

fn prefix_from_root(root: &Path) -> Option<std::path::PathBuf> {
    root.ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "drive_c"))
        .and_then(Path::parent)
        .map(Path::to_owned)
}

#[cfg(target_os = "linux")]
fn process_prefix(proc_dir: &Path) -> Option<std::path::PathBuf> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    // Read only the Wine prefix keys. Other process environment values are not used.
    let bytes = fs::read(proc_dir.join("environ")).ok()?;
    let mut compat = None;
    for entry in bytes.split(|byte| *byte == 0) {
        if let Some(path) = entry.strip_prefix(b"WINEPREFIX=") {
            let path = Path::new(OsStr::from_bytes(path));
            return path.is_absolute().then(|| path.to_owned());
        }
        if let Some(path) = entry.strip_prefix(b"STEAM_COMPAT_DATA_PATH=") {
            let path = Path::new(OsStr::from_bytes(path));
            compat = path.is_absolute().then(|| path.join("pfx"));
        }
    }
    compat
}

#[cfg(target_os = "macos")]
fn process_cwd(pid: u32) -> Option<std::path::PathBuf> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let output = Command::new("/usr/sbin/lsof")
        .args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = output
        .stdout
        .split(|byte| *byte == b'\n')
        .find_map(|line| line.strip_prefix(b"n/"))?;
    Some(Path::new("/").join(OsStr::from_bytes(path)))
}

fn game_executable_name(root: &Path) -> &'static str {
    if shroudforge_loader_config::paths::is_dedicated_server(root) {
        "enshrouded_server.exe"
    } else {
        "enshrouded.exe"
    }
}

pub(crate) fn running_game_processes(root: &Path) -> Result<Vec<GameProcess>, String> {
    let name = game_executable_name(root);
    let ps = Command::new("/bin/ps")
        .args(["-Aww", "-o", "pid=,etime=,args="])
        .output()
        .map_err(|e| e.to_string())?;
    if !ps.status.success() {
        return Err("Cannot inspect running game processes".into());
    }
    let observed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let executable = root
        .join(name)
        .canonicalize()
        .unwrap_or_else(|_| root.join(name));
    let prefix_in_root = prefix_from_root(&root);
    let short_name = &name[..name.len().min(15)];
    let mut processes = Vec::new();
    for line in String::from_utf8_lossy(&ps.stdout).lines() {
        let Some((pid, rest)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            continue;
        };
        let Some((elapsed, command)) = rest.trim_start().split_once(char::is_whitespace) else {
            continue;
        };
        let command = command.trim_start();
        let lower = command.to_ascii_lowercase();
        if !lower.contains(short_name) {
            continue;
        }
        #[cfg(target_os = "linux")]
        let (image, cwd, prefix, named) = {
            let proc_dir = Path::new("/proc").join(pid.to_string());
            let command_line = fs::read(proc_dir.join("cmdline")).ok();
            let argv0 = command_line
                .as_deref()
                .and_then(|bytes| bytes.split(|byte| *byte == 0).next())
                .map(String::from_utf8_lossy);
            let comm = fs::read_to_string(proc_dir.join("comm")).ok();
            let named = argv0.as_deref().is_some_and(|arg| {
                arg.rsplit(['/', '\\'])
                    .next()
                    .is_some_and(|base| base.eq_ignore_ascii_case(name))
            }) || comm
                .as_deref()
                .is_some_and(|comm| comm.trim_end().eq_ignore_ascii_case(short_name));
            let could_be_starting = lower.contains(name)
                && comm
                    .as_deref()
                    .is_none_or(|comm| comm.trim_end().starts_with("wine"));
            if !named && !could_be_starting {
                continue;
            }
            (
                argv0.map(|arg| arg.into_owned()).unwrap_or_default(),
                fs::read_link(proc_dir.join("cwd")).ok(),
                process_prefix(&proc_dir).or_else(|| prefix_in_root.clone()),
                named,
            )
        };
        #[cfg(target_os = "macos")]
        let (image, cwd, prefix, named) = {
            let Some(end) = lower.find(name).map(|start| start + name.len()) else {
                continue;
            };
            if !lower[end..]
                .trim_start_matches('"')
                .starts_with(char::is_whitespace)
                && !lower[end..].trim_start_matches('"').is_empty()
            {
                continue;
            }
            (
                command[..end].to_owned(),
                None::<std::path::PathBuf>,
                prefix_in_root.clone(),
                true,
            )
        };
        let mapped = image
            .contains(['/', '\\'])
            .then(|| host_game_path(&root, prefix.as_deref(), &image))
            .flatten()
            .and_then(|path| path.canonicalize().ok())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|file| file.eq_ignore_ascii_case(name))
            });
        if mapped.as_ref().is_some_and(|path| path != &executable) {
            continue;
        }
        #[cfg(target_os = "macos")]
        let cwd = if mapped.is_none() {
            process_cwd(pid)
        } else {
            cwd
        };
        let cwd = cwd.and_then(|path| path.canonicalize().ok());
        if mapped.is_none()
            && cwd
                .as_ref()
                .is_some_and(|cwd| cwd != &root && cwd.join(name).is_file())
        {
            continue;
        }
        // A bare basename is interpreted via the observed CWD, never via
        // the selected installation directory used to resolve our own files.
        let exact = named && (mapped.is_some() || cwd.as_ref() == Some(&root));
        processes.push(GameProcess {
            exact,
            latest_start_time: elapsed_seconds(elapsed)
                .and_then(|elapsed| observed.checked_sub(elapsed)),
            prefix,
        });
    }
    Ok(processes)
}

pub(crate) fn runtime_matches_process(
    root: &Path,
    process: &GameProcess,
    runtime: &serde_json::Value,
) -> bool {
    if !process.exact
        || !process
            .latest_start_time
            .zip(runtime["updatedAt"].as_u64())
            .is_some_and(|(start, update)| update > start)
    {
        return false;
    }
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    if let Some(image) = runtime["executable"].as_str() {
        return host_game_path(&root, process.prefix.as_deref(), image)
            .and_then(|path| path.canonicalize().ok())
            .is_some_and(|path| {
                path.parent() == Some(&root)
                    && path
                        .file_name()
                        .is_some_and(|file| file.eq_ignore_ascii_case(game_executable_name(&root)))
            });
    }
    // Older runtimes have no image in the status. Their status is attributable
    // to this installation when the state file is physically inside its root.
    shroudforge_loader_config::paths::state_file(&root)
        .canonicalize()
        .is_ok_and(|state| state.starts_with(&root))
}

pub(crate) fn wait_for_game_processes(root: &Path) -> Result<(), String> {
    while !running_game_processes(root)?.is_empty() {
        check_update_cancelled(root)?;
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    Ok(())
}

pub(crate) fn append_log(root: &Path, level: char, message: &str) {
    let _ = shroudforge_logging::append(root, level, "updater", message);
}
