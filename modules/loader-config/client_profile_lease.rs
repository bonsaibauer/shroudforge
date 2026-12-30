//! A process-wide shared lease pins the selected profile during game sessions
//! and package operations. Unix byte-range locks also interoperate with Wine.
use std::{
    collections::HashMap,
    fs::File,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, Weak},
};

pub struct Lease {
    _file: Option<File>,
    exclusive: bool,
}
static LEASES: LazyLock<Mutex<HashMap<PathBuf, Weak<Lease>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn acquire(root: &Path, exclusive: bool) -> Result<Arc<Lease>, String> {
    acquire_inner(root, exclusive, false)
}

pub(crate) fn acquire_recovery(root: &Path) -> Result<Arc<Lease>, String> {
    acquire_inner(root, true, true)
}

fn acquire_inner(root: &Path, exclusive: bool, recovery: bool) -> Result<Arc<Lease>, String> {
    if !root.join("enshrouded.exe").is_file() {
        return Ok(Arc::new(Lease {
            _file: None,
            exclusive,
        }));
    }
    let dir = crate::paths::config_dir(root);
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let key = dir.canonicalize().map_err(|error| error.to_string())?;
    if !recovery && crate::client_profile_saves::journal(root).exists() {
        // The lifetime lease is acquired before the game consumes its saves.
        // Complete recovery under its exclusive form before admitting a reader.
        let recovery_lease = acquire_inner(root, true, true)?;
        crate::client_profile_saves::recover_locked(root)?;
        drop(recovery_lease);
        return acquire_inner(root, exclusive, false);
    }
    let mut leases = LEASES.lock().map_err(|error| error.to_string())?;
    let busy = "The client profile is in use. Close the game and wait for ongoing mod operations.";
    if let Some(lease) = leases.get(&key).and_then(Weak::upgrade) {
        return if !exclusive && !lease.exclusive {
            Ok(lease)
        } else {
            Err(busy.into())
        };
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(key.join(".client-profile.lock"))
        .map_err(|error| error.to_string())?;
    #[cfg(windows)]
    if exclusive {
        fs2::FileExt::try_lock_exclusive(&file)
    } else {
        fs2::FileExt::try_lock_shared(&file)
    }
    .map_err(|_| busy.to_owned())?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let mut lock: libc::flock = unsafe { std::mem::zeroed() };
        lock.l_type = if exclusive {
            libc::F_WRLCK
        } else {
            libc::F_RDLCK
        } as _;
        lock.l_whence = libc::SEEK_SET as _;
        lock.l_len = 1;
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &lock) } == -1 {
            return Err(busy.into());
        }
    }
    let lease = Arc::new(Lease {
        _file: Some(file),
        exclusive,
    });
    leases.insert(key, Arc::downgrade(&lease));
    Ok(lease)
}
