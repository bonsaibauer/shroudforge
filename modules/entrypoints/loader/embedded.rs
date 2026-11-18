#[cfg(windows)]
#[path = "desktop_hotkeys.rs"]
mod desktop_hotkeys;
#[cfg(windows)]
mod discord_presence;
#[path = "asset_preparation/mod.rs"]
mod pregame;
#[cfg(any(windows, target_os = "linux"))]
#[path = "start_updater_controller.rs"]
mod start_updater_controller;
mod startup_services;
#[cfg(test)]
mod tests;

use shroudforge_api::{IngameRuntime, ShroudForgeApi};
use std::any::Any;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub use pregame::run as prepare;

#[derive(Debug, Error)]
pub enum LoaderError {
    #[error("loader environment error: {0}")]
    Environment(String),
    #[error("pregame phase failed: {0}")]
    Pregame(String),
    #[error("runtime initialization failed: {0}")]
    Runtime(String),
}

#[derive(Debug, Clone, Default)]
pub struct LoadReport {
    pub lua: Vec<String>,
}

/// Run update-versioned migrations with the installed updater before the loader
/// reads data that the update may have changed.
#[cfg(windows)]
pub fn run_post_install_migrations(root: &Path) -> Result<(), String> {
    use std::{io::Write, os::windows::process::CommandExt, process::Stdio, time::Duration};

    let executable = shroudforge_loader_config::paths::updater_executable(root);
    if !executable.is_file() {
        return Ok(());
    }
    let request = serde_json::to_vec(&serde_json::json!({
        "command": "run-post-install-maintenance"
    }))
    .map_err(|error| format!("could not encode post-install maintenance request: {error}"))?;

    for attempt in 0..40 {
        let mut child = std::process::Command::new(&executable)
            .args(["--request", "--root"])
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|error| format!("could not start the installed updater: {error}"))?;
        child
            .stdin
            .take()
            .ok_or("installed updater request stdin is unavailable")?
            .write_all(&request)
            .map_err(|error| format!("could not send post-install maintenance request: {error}"))?;
        let output = child
            .wait_with_output()
            .map_err(|error| format!("could not read post-install maintenance result: {error}"))?;
        let response: serde_json::Value = serde_json::from_slice(&output.stdout)
            .map_err(|error| format!("installed updater returned an invalid response: {error}"))?;
        if output.status.success() && response["ok"] == true {
            return Ok(());
        }
        let error = response["error"]
            .as_str()
            .unwrap_or("installed updater could not finish post-install maintenance");
        let worker_is_busy = error.contains("post-install maintenance was deferred")
            || error.contains("previous update queue finishes");
        if !worker_is_busy || attempt == 39 {
            let message = format!("post-install migration failed: {error}");
            let _ = shroudforge_logging::append(root, 'E', "updater", &message);
            return Err(message);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn run_post_install_migrations(_: &Path) -> Result<(), String> {
    Ok(())
}

pub(crate) fn recycle_incompatible_game_asset_backups(
    root: &Path,
    target: &str,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::{io::Write, os::windows::process::CommandExt, process::Stdio};

        let request = serde_json::json!({
            "command": "recycle-game-asset-backups",
            "target": target,
        });
        let executable = shroudforge_loader_config::paths::updater_executable(root);
        if !executable.is_file() {
            return Err(
                "ShroudForge Updater is unavailable, so the old asset backups were kept".into(),
            );
        }
        let mut child = std::process::Command::new(executable)
            .args(["--request", "--root"])
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|error| format!("could not start ShroudForge Updater: {error}"))?;
        child
            .stdin
            .take()
            .ok_or("ShroudForge Updater request stdin is unavailable")?
            .write_all(&serde_json::to_vec(&request).map_err(|error| error.to_string())?)
            .map_err(|error| format!("could not send recycle-bin request: {error}"))?;
        let output = child
            .wait_with_output()
            .map_err(|error| format!("could not read recycle-bin result: {error}"))?;
        let response: serde_json::Value =
            serde_json::from_slice(&output.stdout).map_err(|error| {
                format!("ShroudForge Updater returned an invalid response: {error}")
            })?;
        if output.status.success() && response["ok"] == true {
            Ok(())
        } else {
            Err(response["error"]
                .as_str()
                .unwrap_or("could not move the incompatible asset backups to the recycle bin")
                .to_owned())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (root, target);
        Err("moving incompatible game asset backups to the recycle bin is available on Windows only".into())
    }
}

pub struct ModLoader {
    api: Option<ShroudForgeApi>,
    runtime: Option<IngameRuntime>,
    is_client: bool,
    #[cfg(windows)]
    desktop_hotkeys: Option<desktop_hotkeys::DesktopHotkeys>,
    #[cfg(windows)]
    discord_presence: Option<discord_presence::DiscordPresence>,
}

impl ModLoader {
    pub fn new(api: ShroudForgeApi, is_client: bool) -> Self {
        Self {
            api: Some(api),
            runtime: None,
            is_client,
            #[cfg(windows)]
            desktop_hotkeys: None,
            #[cfg(windows)]
            discord_presence: None,
        }
    }

    pub fn load_directory(&mut self, game: impl AsRef<Path>) -> Result<LoadReport, LoaderError> {
        let game = game.as_ref();
        let root = game
            .to_str()
            .ok_or_else(|| LoaderError::Environment("game path is not UTF-8".into()))?;
        let environment = shroudforge_package::ModEnvironment::load(root)
            .map_err(|report| LoaderError::Environment(format!("{report:?}")))?;
        self.load_environment(&environment)
    }

    fn load_environment(
        &mut self,
        environment: &shroudforge_package::ModEnvironment,
    ) -> Result<LoadReport, LoaderError> {
        let file_name = if self.is_client {
            "enshrouded"
        } else {
            "enshrouded_server"
        };
        let runtime = match &self.api {
            Some(api) => IngameRuntime::start(&environment, api.clone(), file_name),
            None => IngameRuntime::start_live(&environment, file_name),
        }
        .map_err(|error| LoaderError::Runtime(error.to_string()))?;
        let report = LoadReport {
            lua: runtime.active_mod_ids(),
        };
        self.runtime = Some(runtime);
        #[cfg(windows)]
        if self.is_client
            && self.api.is_none()
            && let Some(runtime) = &mut self.runtime
        {
            self.desktop_hotkeys = desktop_hotkeys::DesktopHotkeys::open(game);
            self.discord_presence = discord_presence::DiscordPresence::start(
                game.to_path_buf(),
                runtime.track_discord_presence(),
            );
        }
        Ok(report)
    }

    pub fn update(&mut self, delta_seconds: f64) {
        #[cfg(windows)]
        if let Some(hotkeys) = &mut self.desktop_hotkeys {
            hotkeys.update();
        }
        if let Some(runtime) = &mut self.runtime {
            runtime.update(delta_seconds);
        }
    }
}

#[repr(C)]
pub struct RuntimeHandle(ModLoader);

/// Receives native game-profile discovery messages and appends them to the
/// same process log that the Debug Console reads. This optional host export is
/// independent of the KFC runtime provider ABI.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shroudforge_game_profile_discovery_log(
    level: u8,
    game_root: *const u16,
    message: *const std::ffi::c_char,
) {
    use std::{
        ffi::{CStr, OsString},
        os::windows::ffi::OsStringExt,
        path::PathBuf,
    };

    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if game_root.is_null()
            || message.is_null()
            || !matches!(level, b'T' | b'D' | b'I' | b'W' | b'E')
        {
            return;
        }
        let mut length = 0usize;
        unsafe {
            while length < 32768 && *game_root.add(length) != 0 {
                length += 1;
            }
        }
        if length == 0 || length == 32768 {
            return;
        }
        let root = PathBuf::from(OsString::from_wide(unsafe {
            std::slice::from_raw_parts(game_root, length)
        }));
        let detail = unsafe { CStr::from_ptr(message) }.to_string_lossy();
        let _ =
            shroudforge_logging::append(root, char::from(level), "game-profile-discovery", &detail);
    }));
}

fn panic_detail(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "panic payload was not a string".to_owned()
    }
}

fn game_process_role() -> &'static str {
    match std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_ascii_lowercase())
        })
        .as_deref()
    {
        Some("enshrouded_server.exe" | "enshrouded_server") => "server",
        Some("enshrouded.exe" | "enshrouded") => "client",
        _ => "process",
    }
}

fn prepare_native_dlls_before_game_entry(game: &Path) -> bool {
    let role = game_process_role();
    let is_server = role == "server";
    match std::panic::catch_unwind(|| {
        if shroudforge_api::startup_services::prepare(game, is_server)? {
            return Ok(());
        }
        shroudforge_api::prepare_native_dlls(game, is_server)
    }) {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            shroudforge_logging::capture_diagnostic_error(
                game,
                shroudforge_logging::DiagnosticCategory::ModStartupErrors,
                role,
                "native-mod-dll",
                "native_mod_dll_preparation_failed",
                "dll-prepare",
                None,
            );
            let _ = shroudforge_logging::append(game, 'E', "dll-manager", &error);
            false
        }
        Err(payload) => {
            shroudforge_logging::capture_diagnostic_error(
                game,
                shroudforge_logging::DiagnosticCategory::ModStartupErrors,
                role,
                "native-mod-dll",
                "native_mod_dll_preparation_panicked",
                "dll-prepare",
                None,
            );
            let _ = shroudforge_logging::append(
                game,
                'E',
                "dll-manager",
                &format!("Native DLL preparation failed: {}", panic_detail(&*payload)),
            );
            false
        }
    }
}

/// Restore the verified vanilla asset pair without starting the mod runtime.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shroudforge_prepare_vanilla(game: *const u16) -> bool {
    if game.is_null() {
        return false;
    }
    let result = std::panic::catch_unwind(|| {
        let mut length = 0usize;
        unsafe {
            while length < 32768 && *game.add(length) != 0 {
                length += 1;
            }
        }
        if length == 0 || length == 32768 {
            return false;
        }
        let root = PathBuf::from(String::from_utf16_lossy(unsafe {
            std::slice::from_raw_parts(game, length)
        }));
        let _ = shroudforge_logging::initialize(&root, false);
        match pregame::prepare_vanilla(&root) {
            Ok(()) => true,
            Err(error) => {
                shroudforge_logging::capture_diagnostic_error(
                    &root,
                    shroudforge_logging::DiagnosticCategory::ApplicationErrors,
                    game_process_role(),
                    "startup-assets",
                    "vanilla_asset_preparation_failed",
                    "vanilla-restore",
                    None,
                );
                let _ = shroudforge_logging::append(
                    &root,
                    'E',
                    "startup-assets",
                    &format!("Vanilla preparation failed: {error}"),
                );
                false
            }
        }
    });
    result.unwrap_or(false)
}

/// Pins the selected client profile before bootstrap reads its startup mode.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shroudforge_begin_client_session(game: *const u16) -> bool {
    static SESSION: std::sync::OnceLock<
        std::sync::Arc<shroudforge_loader_config::client_profiles::Lease>,
    > = std::sync::OnceLock::new();
    std::panic::catch_unwind(|| {
        if game.is_null() {
            return false;
        }
        let mut length = 0;
        unsafe {
            while length < 32768 && *game.add(length) != 0 {
                length += 1;
            }
        }
        if length == 32768 {
            return false;
        }
        let root = PathBuf::from(String::from_utf16_lossy(unsafe {
            std::slice::from_raw_parts(game, length)
        }));
        match shroudforge_loader_config::client_profiles::acquire(&root, false) {
            Ok(lease) => {
                let _ = SESSION.set(lease);
                true
            }
            Err(error) => {
                let _ = shroudforge_logging::append(&root, 'E', "client-profile", &error);
                false
            }
        }
    })
    .unwrap_or(false)
}

/// Applies stale pregame asset mods before the live ECS runtime is created.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shroudforge_prepare_startup(game: *const u16) -> bool {
    fn path(value: *const u16) -> Option<PathBuf> {
        if value.is_null() {
            return None;
        }
        let mut length = 0;
        unsafe {
            while *value.add(length) != 0 {
                length += 1;
            }
        }
        Some(PathBuf::from(String::from_utf16_lossy(unsafe {
            std::slice::from_raw_parts(value, length)
        })))
    }
    let _diagnostics = shroudforge_logging::begin_diagnostic_operation("startup-assets");
    match std::panic::catch_unwind(|| {
        let Some(game) = path(game) else {
            return false;
        };
        let _ = shroudforge_logging::initialize(&game, false);
        let started = std::time::Instant::now();
        shroudforge_logging::diagnostic_step('I', "pre-startup-maintenance");
        let migrations_ready = match run_post_install_migrations(&game) {
            Ok(()) => true,
            Err(error) => {
                shroudforge_logging::capture_diagnostic_error(
                    &game,
                    shroudforge_logging::DiagnosticCategory::UpdateFailures,
                    game_process_role(),
                    "updater-maintenance",
                    "updater_migration_failed",
                    "pre-startup-maintenance",
                    None,
                );
                let _ = shroudforge_logging::append(
                    &game,
                    'E',
                    "updater",
                    &format!("Post-install migrations failed before startup preparation: {error}"),
                );
                false
            }
        };
        let startup_result = pregame::run_startup(&game);
        #[cfg(any(windows, target_os = "linux"))]
        if migrations_ready && let Err(error) = start_updater_controller::start(&game) {
            let _ = shroudforge_logging::append(
                &game,
                'E',
                "config-controller",
                &format!("Could not start headless config controller: {error}"),
            );
        }
        let assets_ready = match startup_result {
            Ok(()) => {
                let message = format!(
                    "Early startup asset pass completed in {} ms",
                    started.elapsed().as_millis()
                );
                let _ = shroudforge_logging::append(&game, 'I', "startup-assets", &message);
                true
            }
            Err(error) => {
                let detail = error.to_string();
                let phase = shroudforge_logging::diagnostic_phase().unwrap_or("asset-prepare");
                let summary = match error {
                    LoaderError::Environment(_) => "The game or mod environment could not be read.",
                    LoaderError::Pregame(_) => "A startup asset preparation step failed.",
                    LoaderError::Runtime(_) => {
                        "A runtime dependency failed during startup preparation."
                    }
                };
                shroudforge_logging::diagnostic_step('E', phase);
                let _ = shroudforge_logging::append(&game, 'W', "startup-assets", &detail);
                let recovered = pregame::recover_failed_startup(&game, &detail);
                shroudforge_logging::diagnostic_step(
                    if recovered { 'I' } else { 'E' },
                    if recovered {
                        "assets-restored"
                    } else {
                        "asset-recovery-failed"
                    },
                );
                if recovered {
                    shroudforge_logging::capture_diagnostic_warning(
                        &game,
                        shroudforge_logging::DiagnosticCategory::SelectedWarnings,
                        game_process_role(),
                        "startup-assets",
                        "startup_asset_failure_recovered",
                        phase,
                    );
                } else {
                    shroudforge_logging::capture_diagnostic_error_with_summary(
                        &game,
                        shroudforge_logging::DiagnosticCategory::ModStartupErrors,
                        game_process_role(),
                        "startup-assets",
                        "startup_asset_preparation_failed",
                        phase,
                        summary,
                    );
                }
                recovered
            }
        };
        assets_ready && prepare_native_dlls_before_game_entry(&game)
    }) {
        Ok(result) => result,
        Err(payload) => {
            if let Some(game) = path(game) {
                let _ = shroudforge_logging::initialize(&game, false);
                let detail = format!(
                    "Rust panic during startup asset preparation: {}",
                    panic_detail(&*payload)
                );
                let _ = shroudforge_logging::capture_diagnostic_error(
                    &game,
                    shroudforge_logging::DiagnosticCategory::ModStartupErrors,
                    game_process_role(),
                    "startup-assets",
                    "startup_asset_preparation_panicked",
                    shroudforge_logging::diagnostic_phase().unwrap_or("asset-prepare"),
                    None,
                );
                let _ = shroudforge_logging::append(&game, 'E', "startup-assets", &detail);
                let assets_ready = pregame::recover_failed_startup(&game, &detail);
                return assets_ready && prepare_native_dlls_before_game_entry(&game);
            }
            false
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn shroudforge_create(game: *const u16) -> *mut RuntimeHandle {
    fn path(value: *const u16) -> Option<PathBuf> {
        if value.is_null() {
            return None;
        }
        let mut length = 0;
        unsafe {
            while *value.add(length) != 0 {
                length += 1;
            }
        }
        Some(PathBuf::from(String::from_utf16_lossy(unsafe {
            std::slice::from_raw_parts(value, length)
        })))
    }
    fn append_runtime_log(game: &Path, message: &str) {
        let _ = shroudforge_logging::append(game, 'E', "runtime", message);
    }
    fn create_runtime(game: PathBuf) -> Result<RuntimeHandle, String> {
        let _ = shroudforge_logging::initialize(&game, false);
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let name = executable
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let is_client = if name.eq_ignore_ascii_case("enshrouded.exe") {
            true
        } else if name.eq_ignore_ascii_case("enshrouded_server.exe") {
            false
        } else {
            return Err(format!("unsupported host process: {name}"));
        };
        let mut loader = ModLoader {
            api: None,
            runtime: None,
            is_client,
            #[cfg(windows)]
            desktop_hotkeys: None,
            #[cfg(windows)]
            discord_presence: None,
        };
        let admitted = shroudforge_api::startup_services::before_create(&game)?;
        let result = match admitted {
            Some(environment) => loader.load_environment(&environment),
            None => loader.load_directory(&game),
        };
        let completion = shroudforge_api::startup_services::after_create(result.is_ok());
        match result {
            Ok(_) => completion.map_err(|error| {
                format!(
                    "selected native startup did not complete at {}: {error}",
                    game.display()
                )
            })?,
            Err(error) => {
                let _ = completion;
                return Err(format!("mod loading failed at {}: {error}", game.display()));
            }
        }
        Ok(RuntimeHandle(loader))
    }
    match std::panic::catch_unwind(|| {
        let Some(game) = path(game) else {
            return std::ptr::null_mut();
        };
        match create_runtime(game.clone()) {
            Ok(handle) => Box::into_raw(Box::new(handle)),
            Err(error) => {
                shroudforge_logging::capture_diagnostic_error(
                    &game,
                    shroudforge_logging::DiagnosticCategory::ModStartupErrors,
                    game_process_role(),
                    "mod-runtime",
                    "mod_runtime_initialization_failed",
                    "runtime-create",
                    None,
                );
                append_runtime_log(&game, &format!("Runtime initialization failed: {error}"));
                std::ptr::null_mut()
            }
        }
    }) {
        Ok(handle) => handle,
        Err(payload) => {
            let _ = shroudforge_api::startup_services::after_create(false);
            if let Some(game) = path(game) {
                let _ = shroudforge_logging::initialize(&game, false);
                append_runtime_log(
                    &game,
                    &format!(
                        "Rust panic during runtime initialization: {}",
                        panic_detail(&*payload)
                    ),
                );
            }
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn shroudforge_update(
    handle: *mut RuntimeHandle,
    delta_seconds: f64,
) -> bool {
    if handle.is_null() {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        (*handle).0.update(delta_seconds)
    }))
    .is_ok()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn shroudforge_destroy(handle: *mut RuntimeHandle) {
    if !handle.is_null() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            drop(unsafe { Box::from_raw(handle) })
        }));
    }
}
