pub(crate) use crate::check_update_cancelled::check_update_cancelled;
pub(crate) use crate::clear_staged_update::clear_system_update;
pub(crate) use crate::system_stage::stage_system_update;
pub(crate) use crate::write_update_status::write_status;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, GetLastError, HWND},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
        WM_CLOSE,
    },
};

pub(crate) fn prepare_release_file_locks(
    root: &Path,
    relative_paths: &[String],
) -> Result<(), String> {
    prepare_release_file_locks_with_shutdown(root, relative_paths, false)
}

fn prepare_release_file_locks_with_shutdown(
    root: &Path,
    relative_paths: &[String],
    terminate_owned_after_timeout: bool,
) -> Result<(), String> {
    use windows_sys::Win32::System::RestartManager::{
        RmEndSession, RmRegisterResources, RmStartSession,
    };

    let mut files = Vec::new();
    for relative in relative_paths {
        let path = crate::validate_update_paths::installed_path(root, relative);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => files.push(
                path.to_string_lossy()
                    .encode_utf16()
                    .chain(Some(0))
                    .collect::<Vec<_>>(),
            ),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "could not inspect update target {} before installation: {error}",
                    path.display()
                ));
            }
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    let pointers = files.iter().map(|path| path.as_ptr()).collect::<Vec<_>>();
    let mut session = 0;
    let mut key = vec![0u16; 33];
    let start = unsafe { RmStartSession(&mut session, 0, key.as_mut_ptr()) };
    if start != 0 {
        return Err(format!(
            "Windows Restart Manager could not start (error {start})"
        ));
    }
    let result = (|| {
        let registered = unsafe {
            RmRegisterResources(
                session,
                pointers.len() as u32,
                pointers.as_ptr(),
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
            )
        };
        if registered != 0 {
            return Err(format!(
                "Windows Restart Manager could not inspect update files (error {registered})"
            ));
        }
        let processes = restart_manager_processes(session)?;
        if processes.is_empty() {
            return Ok(());
        }
        let parents = process_parent_ids()?;
        let mut owned = Vec::new();
        let mut foreign = Vec::new();
        for process in processes {
            let pid = process.Process.dwProcessId;
            let image = process_image_path(pid)?;
            if is_owned_shroudforge_process(root, &image) {
                owned.push((pid, image));
            } else if let Some((owner_pid, owner_image)) =
                owned_shroudforge_process_ancestor(root, pid, &parents)
            {
                owned.push((pid, image));
                owned.push((owner_pid, owner_image));
            } else {
                let name = String::from_utf16_lossy(
                    &process.strAppName[..process
                        .strAppName
                        .iter()
                        .position(|unit| *unit == 0)
                        .unwrap_or(process.strAppName.len())],
                );
                foreign.push(format!(
                    "{name} (PID {}, {})",
                    process.Process.dwProcessId,
                    image.display()
                ));
            }
        }
        owned.sort_by_key(|(pid, _)| *pid);
        owned.dedup_by_key(|(pid, _)| *pid);
        if !foreign.is_empty() {
            return Err(format!(
                "Update files are in use by another process. Close it and retry: {}",
                foreign.join(", ")
            ));
        }
        if owned.is_empty() {
            return Ok(());
        }
        let pids = owned.iter().map(|(pid, _)| *pid).collect::<HashSet<_>>();
        let (close_requests, close_errors) = request_process_close(&pids)?;
        let close_targets = close_requests
            .iter()
            .map(|(pid, window)| format!("PID {pid}, HWND 0x{window:X}"))
            .collect::<Vec<_>>();
        let _ = shroudforge_logging::append(
            root,
            if close_requests.is_empty() || !close_errors.is_empty() {
                'W'
            } else {
                'I'
            },
            "updater",
            &format!(
                "Requested graceful close before replacing update files for {} ShroudForge process(es). Selected windows: {}. Close request errors: {}",
                owned.len(),
                if close_targets.is_empty() {
                    "none, no visible main window was found".to_owned()
                } else {
                    close_targets.join(", ")
                },
                if close_errors.is_empty() {
                    "none".to_owned()
                } else {
                    close_errors.join("; ")
                }
            ),
        );
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_secs(15) {
            check_update_cancelled(root)?;
            let mut remaining = Vec::new();
            for (pid, image) in &owned {
                if process_is_running(*pid)? {
                    remaining.push((pid, image));
                }
            }
            if remaining.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        let mut remaining = Vec::new();
        for (pid, image) in &owned {
            if process_is_running(*pid)? {
                remaining.push((*pid, image.clone()));
            }
        }
        if terminate_owned_after_timeout && !remaining.is_empty() {
            let _ = shroudforge_logging::append(
                root,
                'W',
                "updater",
                &format!(
                    "Force-closing {} ShroudForge process(es) that still hold data files after the graceful close request",
                    remaining.len()
                ),
            );
            terminate_owned_processes(&remaining)?;
            let started = std::time::Instant::now();
            while started.elapsed() < std::time::Duration::from_secs(5) {
                let mut still_running = Vec::new();
                for (pid, image) in &remaining {
                    if process_is_running(*pid)? {
                        still_running.push((*pid, image.clone()));
                    }
                }
                remaining = still_running;
                if remaining.is_empty() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        if !remaining.is_empty() {
            let _ = shroudforge_logging::append(
                root,
                'W',
                "updater",
                &format!(
                    "ShroudForge still has {} process(es) open after the graceful close request",
                    remaining.len()
                ),
            );
            let processes = remaining
                .iter()
                .map(|(pid, image)| format!("{} (PID {pid})", image.display()))
                .collect::<Vec<_>>();
            return Err(format!(
                "Update files are still in use by ShroudForge. Save your work, close these windows, then retry: {}. The updater left them open.",
                processes.join(", ")
            ));
        }
        // Restart Manager can still report an exited process while Windows
        // finishes releasing its resources. Allow that shutdown to settle.
        let started = std::time::Instant::now();
        let mut remaining = restart_manager_processes(session)?;
        while !remaining.is_empty() && started.elapsed() < std::time::Duration::from_secs(5) {
            check_update_cancelled(root)?;
            std::thread::sleep(std::time::Duration::from_millis(250));
            remaining = restart_manager_processes(session)?;
        }
        if !remaining.is_empty() {
            let pids = remaining
                .iter()
                .map(|process| process.Process.dwProcessId.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "Update files remain locked after closing ShroudForge processes ({} process(es) reported, PIDs: {pids})",
                remaining.len(),
            ));
        }
        Ok(())
    })();
    unsafe { RmEndSession(session) };
    result
}

pub(crate) fn prepare_shroudforge_data_purge_locks(root: &Path) -> Result<(), String> {
    let data = shroudforge_loader_config::paths::data_dir(root);
    let mut paths = Vec::new();
    collect_purge_lock_paths(root, &data, &mut paths)?;
    paths.sort();
    paths.dedup();
    prepare_release_file_locks_with_shutdown(root, &paths, true)
}

fn collect_purge_lock_paths(
    root: &Path,
    directory: &Path,
    paths: &mut Vec<String>,
) -> Result<(), String> {
    use std::os::windows::fs::MetadataExt;

    for entry in fs::read_dir(directory).map_err(|error| {
        format!(
            "could not inspect ShroudForge data before purge: {}: {error}",
            directory.display()
        )
    })? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| {
            format!(
                "could not inspect ShroudForge data before purge: {}: {error}",
                path.display()
            )
        })?;
        if metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0 {
            continue;
        }
        if metadata.is_dir() {
            collect_purge_lock_paths(root, &path, paths)?;
        } else if metadata.is_file() {
            let relative = path
                .strip_prefix(root)
                .map_err(|error| error.to_string())?
                .to_str()
                .ok_or("ShroudForge data contains a path that cannot be checked safely")?
                .replace('\\', "/");
            paths.push(relative);
        }
    }
    Ok(())
}

fn restart_manager_processes(
    session: u32,
) -> Result<Vec<windows_sys::Win32::System::RestartManager::RM_PROCESS_INFO>, String> {
    use windows_sys::Win32::System::RestartManager::{RM_PROCESS_INFO, RmGetList};
    let mut needed = 0;
    let mut count = 0;
    let mut reasons = 0;
    let first = unsafe {
        RmGetList(
            session,
            &mut needed,
            &mut count,
            std::ptr::null_mut(),
            &mut reasons,
        )
    };
    if first == 0 {
        return Ok(Vec::new());
    }
    if first != 234 {
        return Err(format!(
            "Windows Restart Manager could not list file locks (error {first})"
        ));
    }
    let mut processes = vec![RM_PROCESS_INFO::default(); needed as usize];
    count = needed;
    let listed = unsafe {
        RmGetList(
            session,
            &mut needed,
            &mut count,
            processes.as_mut_ptr(),
            &mut reasons,
        )
    };
    if listed != 0 {
        return Err(format!(
            "Windows Restart Manager could not read file-lock details (error {listed})"
        ));
    }
    processes.truncate(count as usize);
    Ok(processes)
}

fn process_image_path(pid: u32) -> Result<PathBuf, String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(format!(
            "cannot inspect update file-lock process {pid} (Windows error {})",
            unsafe { GetLastError() }
        ));
    }
    let mut path = vec![0u16; 32_768];
    let mut length = path.len() as u32;
    let queried =
        unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) } != 0;
    let error = if queried {
        0
    } else {
        unsafe { GetLastError() }
    };
    unsafe { CloseHandle(process) };
    if !queried {
        return Err(format!(
            "cannot read image path for update file-lock process {pid} (Windows error {error})"
        ));
    }
    Ok(PathBuf::from(String::from_utf16_lossy(
        &path[..length as usize],
    )))
}

fn terminate_owned_processes(processes: &[(u32, PathBuf)]) -> Result<(), String> {
    use windows_sys::Win32::System::Threading::{
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    for (pid, expected_image) in processes {
        if *pid == std::process::id() {
            return Err("refusing to terminate the active ShroudForge data-purge worker".into());
        }
        let process = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE,
                0,
                *pid,
            )
        };
        if process.is_null() {
            let error = unsafe { GetLastError() };
            if error == ERROR_INVALID_PARAMETER {
                continue;
            }
            return Err(format!(
                "could not open ShroudForge process {pid} for shutdown (Windows error {error})"
            ));
        }
        match unsafe { WaitForSingleObject(process, 0) } {
            0 => {
                unsafe { CloseHandle(process) };
                continue;
            }
            0x0000_0102 => {}
            _ => {
                let error = unsafe { GetLastError() };
                unsafe { CloseHandle(process) };
                return Err(format!(
                    "could not check ShroudForge process {pid} before shutdown (Windows error {error})"
                ));
            }
        }
        let mut image = vec![0u16; 32_768];
        let mut length = image.len() as u32;
        let queried =
            unsafe { QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut length) } != 0;
        if !queried {
            let error = unsafe { GetLastError() };
            let exited = unsafe { WaitForSingleObject(process, 0) } == 0;
            unsafe { CloseHandle(process) };
            if exited {
                continue;
            }
            return Err(format!(
                "could not verify ShroudForge process {pid} before shutdown (Windows error {error})"
            ));
        }
        let image = PathBuf::from(String::from_utf16_lossy(&image[..length as usize]));
        if !image
            .to_string_lossy()
            .eq_ignore_ascii_case(&expected_image.to_string_lossy())
        {
            unsafe { CloseHandle(process) };
            return Err(format!(
                "process ID {pid} changed before its ShroudForge data lock could be released"
            ));
        }
        match unsafe { WaitForSingleObject(process, 0) } {
            0 => {
                unsafe { CloseHandle(process) };
                continue;
            }
            0x0000_0102 => {}
            _ => {
                let error = unsafe { GetLastError() };
                unsafe { CloseHandle(process) };
                return Err(format!(
                    "could not check ShroudForge process {pid} before shutdown (Windows error {error})"
                ));
            }
        }
        if unsafe { TerminateProcess(process, 1) } == 0 {
            let error = unsafe { GetLastError() };
            let exited = unsafe { WaitForSingleObject(process, 0) } == 0;
            unsafe { CloseHandle(process) };
            if exited {
                continue;
            }
            return Err(format!(
                "could not stop ShroudForge process {pid} holding data files (Windows error {error})"
            ));
        }
        let wait = unsafe { WaitForSingleObject(process, 5_000) };
        unsafe { CloseHandle(process) };
        if wait != 0 {
            return Err(format!(
                "ShroudForge process {pid} did not stop after shutdown was requested"
            ));
        }
    }
    Ok(())
}

fn process_parent_ids() -> Result<HashMap<u32, u32>, String> {
    use std::mem::size_of;

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return Err(format!(
            "could not enumerate processes using ShroudForge data (Windows error {})",
            unsafe { GetLastError() }
        ));
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut parents = HashMap::new();
    let mut has_entry = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    if !has_entry {
        let error = unsafe { GetLastError() };
        unsafe { CloseHandle(snapshot) };
        if error == ERROR_NO_MORE_FILES {
            return Ok(parents);
        }
        return Err(format!(
            "could not read processes using ShroudForge data (Windows error {error})"
        ));
    }
    while has_entry {
        parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
        has_entry = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
        if !has_entry {
            let error = unsafe { GetLastError() };
            if error != ERROR_NO_MORE_FILES {
                unsafe { CloseHandle(snapshot) };
                return Err(format!(
                    "could not continue reading processes using ShroudForge data (Windows error {error})"
                ));
            }
        }
    }
    unsafe { CloseHandle(snapshot) };
    Ok(parents)
}

fn owned_shroudforge_process_ancestor(
    root: &Path,
    pid: u32,
    parents: &HashMap<u32, u32>,
) -> Option<(u32, PathBuf)> {
    let mut child = pid;
    let mut visited = HashSet::new();
    while let Some(parent) = parents.get(&child).copied() {
        if parent == 0 || !visited.insert(parent) {
            return None;
        }
        if let Ok(image) = process_image_path(parent)
            && is_owned_shroudforge_process(root, &image)
        {
            return Some((parent, image));
        }
        child = parent;
    }
    None
}

fn is_owned_shroudforge_process(root: &Path, image: &Path) -> bool {
    let name = image
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if ![
        "shroudforge.exe",
        "shroudforge-updater.exe",
        "updater-worker.exe",
    ]
    .iter()
    .any(|known| name.eq_ignore_ascii_case(known))
        && !name.to_ascii_lowercase().starts_with("shroudforge-ui-")
        && !name.to_ascii_lowercase().starts_with("updater-worker-")
    {
        return false;
    }
    if name.to_ascii_lowercase().starts_with("updater-worker-") {
        return image
            .canonicalize()
            .ok()
            .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
            .zip(
                shroudforge_loader_config::paths::updates_dir(root)
                    .canonicalize()
                    .ok(),
            )
            .is_some_and(|(parent, updates)| parent == updates);
    }
    let module_dir = shroudforge_loader_config::paths::data_dir(root);
    if image
        .canonicalize()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
        .zip(module_dir.canonicalize().ok())
        .is_some_and(|(parent, module)| parent == module)
    {
        return true;
    }
    [
        shroudforge_loader_config::paths::loader_executable(root),
        shroudforge_loader_config::paths::updater_executable(root),
    ]
    .iter()
    .filter_map(|path| hash_file(path).ok())
    .any(|expected| hash_file(image).is_ok_and(|actual| actual == expected))
}

fn hash_file(path: &Path) -> Result<[u8; 32], String> {
    use sha2::Digest;
    use std::io::Read;
    let mut file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut hash = sha2::Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hash.finalize().into())
}

fn request_process_close(pids: &HashSet<u32>) -> Result<(Vec<(u32, usize)>, Vec<String>), String> {
    struct CloseRequests<'a> {
        pids: &'a HashSet<u32>,
        windows: HashMap<u32, (HWND, bool)>,
    }
    unsafe extern "system" fn close_window(
        window: windows_sys::Win32::Foundation::HWND,
        context: isize,
    ) -> i32 {
        let requests = unsafe { &mut *(context as *mut CloseRequests<'_>) };
        if unsafe { IsWindowVisible(window) } == 0 {
            return 1;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        if requests.pids.contains(&pid) {
            let is_main_window = unsafe { GetWindow(window, GW_OWNER) }.is_null();
            match requests.windows.entry(pid) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert((window, is_main_window));
                }
                std::collections::hash_map::Entry::Occupied(mut entry)
                    if is_main_window && !entry.get().1 =>
                {
                    entry.insert((window, true));
                }
                _ => {}
            }
        }
        1
    }
    let mut requests = CloseRequests {
        pids,
        windows: HashMap::new(),
    };
    if unsafe {
        EnumWindows(
            Some(close_window),
            &mut requests as *mut CloseRequests<'_> as isize,
        )
    } == 0
    {
        return Err(format!(
            "Windows could not request ShroudForge windows to close (error {})",
            unsafe { GetLastError() }
        ));
    }
    let mut posted = Vec::with_capacity(requests.windows.len());
    let mut failures = Vec::new();
    for (pid, (window, _)) in requests.windows {
        if unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } == 0 {
            failures.push(format!(
                "Windows could not request the selected ShroudForge window for PID {pid} to close (error {})",
                unsafe { GetLastError() }
            ));
            continue;
        }
        posted.push((pid, window as usize));
    }
    Ok((posted, failures))
}

pub(crate) fn process_is_running(pid: u32) -> Result<bool, String> {
    use windows_sys::Win32::System::Threading::{PROCESS_SYNCHRONIZE, WaitForSingleObject};
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if process.is_null() {
        let error = unsafe { GetLastError() };
        return if error == ERROR_INVALID_PARAMETER {
            Ok(false)
        } else {
            Err(format!(
                "cannot verify whether ShroudForge process {pid} has exited (Windows error {error})"
            ))
        };
    }
    let wait = unsafe { WaitForSingleObject(process, 0) };
    unsafe { CloseHandle(process) };
    match wait {
        0 => Ok(false),
        0x0000_0102 => Ok(true),
        _ => Err(format!(
            "could not verify whether ShroudForge process {pid} has exited (Windows error {})",
            unsafe { GetLastError() }
        )),
    }
}

pub(crate) type GameProcess = u32;

pub(crate) fn runtime_matches_process(
    _root: &Path,
    pid: &GameProcess,
    runtime: &serde_json::Value,
) -> bool {
    runtime["pid"].as_u64() == Some(u64::from(*pid))
}

pub(crate) fn running_game_processes(root: &Path) -> Result<Vec<u32>, String> {
    use std::mem::size_of;
    let root = root
        .canonicalize()
        .map_err(|e| format!("invalid install root for process scan: {e}"))?;
    let root_key = root.to_string_lossy().to_lowercase();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return Err(format!(
            "could not enumerate game processes (Windows error {})",
            unsafe { GetLastError() }
        ));
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut running = Vec::new();
    let mut has_entry = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    if !has_entry {
        let error = unsafe { GetLastError() };
        if error != ERROR_NO_MORE_FILES {
            unsafe { CloseHandle(snapshot) };
            return Err(format!(
                "could not read the process list (Windows error {error})"
            ));
        }
    }
    while has_entry {
        let exe = String::from_utf16_lossy(
            &entry.szExeFile[..entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len())],
        );
        if exe.eq_ignore_ascii_case("enshrouded.exe")
            || exe.eq_ignore_ascii_case("enshrouded_server.exe")
        {
            let process = unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | 0x0010_0000,
                    0,
                    entry.th32ProcessID,
                )
            };
            if process.is_null() {
                let error = unsafe { GetLastError() };
                if error != ERROR_INVALID_PARAMETER {
                    unsafe { CloseHandle(snapshot) };
                    return Err(format!(
                        "cannot verify Enshrouded process {} (Windows error {error})",
                        entry.th32ProcessID
                    ));
                }
            } else {
                let mut path = vec![0u16; 32768];
                let mut length = path.len() as u32;
                let queried = unsafe {
                    QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length)
                } != 0;
                unsafe { CloseHandle(process) };
                if !queried {
                    unsafe { CloseHandle(snapshot) };
                    return Err(format!(
                        "cannot read image path for Enshrouded process {}",
                        entry.th32ProcessID
                    ));
                }
                let image_path = String::from_utf16_lossy(&path[..length as usize]);
                let image_root = PathBuf::from(&image_path)
                    .parent()
                    .and_then(|path| path.canonicalize().ok());
                // Canonicalize both sides so Steam libraries reached through junctions
                // still match. If the executable path cannot be resolved, wait safely
                // instead of assuming the game has exited.
                let belongs_to_install = image_root
                    .map(|path| path.to_string_lossy().eq_ignore_ascii_case(&root_key))
                    .unwrap_or(true);
                if belongs_to_install {
                    running.push(entry.th32ProcessID);
                }
            }
        }
        has_entry = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
        if !has_entry {
            let error = unsafe { GetLastError() };
            if error != ERROR_NO_MORE_FILES {
                unsafe { CloseHandle(snapshot) };
                return Err(format!(
                    "could not continue reading the process list (Windows error {error})"
                ));
            }
        }
    }
    unsafe { CloseHandle(snapshot) };
    Ok(running)
}

pub(crate) fn wait_for_game_processes(root: &Path) -> Result<(), String> {
    let mut previous = Vec::new();
    loop {
        check_update_cancelled(root)?;
        let running = running_game_processes(root)?;
        if running != previous {
            let _ = shroudforge_logging::append(
                root,
                'D',
                "updater",
                &format!("Waiting for game processes: {running:?}"),
            );
        }
        if running.is_empty() {
            return Ok(());
        }
        previous = running;
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

pub(crate) fn wait_for_process_id(root: &Path, pid: u32) -> Result<(), String> {
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    let process = unsafe { OpenProcess(0x0010_0000, 0, pid) };
    if process.is_null() {
        let error = unsafe { GetLastError() };
        if error == ERROR_INVALID_PARAMETER {
            return Ok(());
        }
        return Err(format!(
            "cannot wait for bootstrap process {pid} (Windows error {error})"
        ));
    }
    let _ = shroudforge_logging::append(
        root,
        'D',
        "updater",
        &format!("Waiting for bootstrap process {pid} to exit before installation"),
    );
    loop {
        check_update_cancelled(root)?;
        match unsafe { WaitForSingleObject(process, 1_000) } {
            0 => break,
            0x0000_0102 => {}
            _ => {
                let error = unsafe { GetLastError() };
                unsafe { CloseHandle(process) };
                return Err(format!(
                    "could not wait for bootstrap process {pid} (Windows error {error})"
                ));
            }
        }
    }
    unsafe { CloseHandle(process) };
    let _ = shroudforge_logging::append(
        root,
        'I',
        "updater",
        &format!("Bootstrap process {pid} exited. Updater continues"),
    );
    Ok(())
}

pub fn open_update_window(root: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let installed = shroudforge_loader_config::paths::updater_executable(root);
    if !installed.is_file() {
        return Err(format!(
            "ShroudForge updater executable is missing: {}",
            installed.display()
        ));
    }
    // The update window must not keep a managed updater executable open while
    // the queue worker replaces the installed program files.
    let executable = crate::windows::prepare_independent_worker(root, &installed)?;
    let result = Command::new(&executable)
        .args(["--open-window", "--root"])
        .arg(root)
        .arg("--ephemeral-worker")
        .creation_flags(0x0800_0000)
        .spawn();
    match result {
        Ok(_) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(executable);
            Err(format!("could not open standalone updater window: {error}"))
        }
    }
}

// Only the desktop entrypoint opts in. The worker executable is never
// supplied by a webview, a game folder setting or an update request.
static DESKTOP_WORKER: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

pub(crate) fn desktop_worker_active() -> bool {
    DESKTOP_WORKER.get().is_some()
}

pub fn use_desktop_worker() -> Result<(), String> {
    let path = std::env::current_exe().map_err(|error| error.to_string())?;
    let _ = DESKTOP_WORKER.set(path);
    Ok(())
}

pub fn start_system_waiter(root: &Path, run_token: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let executable = DESKTOP_WORKER
        .get()
        .cloned()
        .unwrap_or_else(|| shroudforge_loader_config::paths::updater_executable(root));
    if !executable.is_file() {
        return Err(format!(
            "updater executable missing: {}",
            executable.display()
        ));
    }
    let canonical_root = root.canonicalize().map_err(|error| error.to_string())?;
    let worker = if DESKTOP_WORKER.get().is_some() {
        crate::windows::prepare_independent_worker(root, &executable)?
    } else {
        executable.clone()
    };
    let mut command = Command::new(worker);
    if DESKTOP_WORKER.get().is_some() {
        command.env("SHROUDFORGE_DESKTOP_EXECUTABLE", &executable);
    }
    command
        .args(["--run-queue", "--root"])
        .arg(canonical_root)
        .arg("--run-id")
        .arg(run_token)
        .creation_flags(0x08000000)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("could not start the queued update waiter: {error}"))
}

pub fn reopen_desktop_after_failure(root: &Path) -> Result<(), String> {
    let Some(executable) = std::env::var_os("SHROUDFORGE_DESKTOP_EXECUTABLE").map(PathBuf::from) else {
        return Ok(());
    };
    let expected = executable.canonicalize().map_err(|e| e.to_string())?;
    if process_parent_ids()?.keys().any(|pid| {
        process_image_path(*pid).and_then(|path| path.canonicalize().map_err(|e| e.to_string()))
            .is_ok_and(|path| path == expected)
    }) {
        return Ok(());
    }
    use std::os::windows::process::CommandExt;
    Command::new(executable)
        .args(["--update-result", "--root"]).arg(root)
        .env_remove("SHROUDFORGE_DESKTOP_EXECUTABLE")
        .creation_flags(0x08000000).spawn()
        .map(|_| ()).map_err(|e| format!("Could not reopen ShroudForge Desktop: {e}"))
}
