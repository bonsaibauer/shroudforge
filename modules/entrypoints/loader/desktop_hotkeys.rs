use shroudforge_hotkeys::{Hotkey, WindowToggleDebouncer};
use shroudforge_loader_config::{config, paths};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MODULES: [&str; 2] = ["modloaderUi", "debugConsole"];

pub struct DesktopHotkeys {
    root: PathBuf,
    bindings: [Option<Hotkey>; 2],
    debounce: [WindowToggleDebouncer; 2],
    refresh_after: Instant,
    menu_event: windows_sys::Win32::Foundation::HANDLE,
    enabled_event: windows_sys::Win32::Foundation::HANDLE,
    menu_enabled: Option<bool>,
}

impl DesktopHotkeys {
    pub fn open(root: &Path) -> Option<Self> {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(paths::version_file(root)).ok()?).ok()?;
        if manifest["package"] != "client" {
            return None;
        }
        if let Err(error) = shroudforge_hotkeys::initialize_runtime(&paths::loader_executable(root))
        {
            let _ = shroudforge_logging::append(root, 'W', "modloader-ui", &error);
        }
        use windows_sys::Win32::System::Threading::CreateEventW;
        let name: Vec<_> = format!("Local\\ShroudForge.ModMenu.Open.{}", std::process::id())
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let menu_event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
        let name: Vec<_> = format!("Local\\ShroudForge.ModMenu.Enabled.{}", std::process::id())
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let enabled_event = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
        if menu_event.is_null() || enabled_event.is_null() {
            let _ = shroudforge_logging::append(
                root,
                'E',
                "native-menu",
                &format!(
                    "Could not create the client menu events: {}",
                    std::io::Error::last_os_error()
                ),
            );
        }
        Some(Self {
            root: root.to_owned(),
            bindings: [None, None],
            debounce: [WindowToggleDebouncer::new(0), WindowToggleDebouncer::new(0)],
            refresh_after: Instant::now(),
            menu_event,
            enabled_event,
            menu_enabled: None,
        })
    }

    pub fn update(&mut self) {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        if !self.menu_event.is_null()
            && unsafe { WaitForSingleObject(self.menu_event, 0) } == WAIT_OBJECT_0
        {
            self.open_window("modloaderUi");
        }
        if self.refresh_after <= Instant::now() {
            self.refresh_after = Instant::now() + Duration::from_secs(1);
            let settings = config::read_loader_in_background(&self.root).ok();
            let enabled = settings.as_ref().is_some_and(|value| {
                value["general"]["showNativeModMenu"] == true
                    && value["modules"]["modloaderUi"]["enabled"] == true
                    && value["modules"]["modloaderUi"]["vanillaClient"] != true
            });
            if self.menu_enabled != Some(enabled) && !self.enabled_event.is_null() {
                use windows_sys::Win32::System::Threading::{ResetEvent, SetEvent};
                if unsafe {
                    if enabled {
                        SetEvent(self.enabled_event)
                    } else {
                        ResetEvent(self.enabled_event)
                    }
                } != 0
                {
                    self.menu_enabled = Some(enabled);
                    let _ = shroudforge_logging::append(
                        &self.root,
                        'I',
                        "native-menu",
                        &format!(
                            "Client menu visibility enabled={enabled} gamePid={}",
                            std::process::id()
                        ),
                    );
                }
            }
            for (index, module) in MODULES.into_iter().enumerate() {
                let binding = settings.as_ref().and_then(|value| {
                    let config = &value["modules"][module];
                    if config["enabled"] != true {
                        return None;
                    }
                    shroudforge_hotkeys::parse_hotkey(config["toggleKey"].as_str()?)
                        .ok()
                        .flatten()
                });
                if self.bindings[index] != binding {
                    let revision = binding
                        .as_ref()
                        .map_or(0, shroudforge_hotkeys::hotkey_press_revision);
                    self.debounce[index].reset(revision);
                    self.bindings[index] = binding;
                }
            }
        }
        for (index, module) in MODULES.into_iter().enumerate() {
            let Some(binding) = &self.bindings[index] else {
                continue;
            };
            let revision = shroudforge_hotkeys::hotkey_press_revision(binding);
            if self.debounce[index].should_toggle(revision, || {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    GetForegroundWindow, GetWindowThreadProcessId,
                };
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
                }
                pid == std::process::id() && !shroudforge_hotkeys::is_capture_active()
            }) {
                self.open_window(module);
            }
        }
    }

    fn open_window(&self, module: &str) {
        if let Err(error) = config::request_window_visibility(&self.root, module, true) {
            let _ = shroudforge_logging::append(&self.root, 'E', "modloader-ui", &error);
        }
    }
}

impl Drop for DesktopHotkeys {
    fn drop(&mut self) {
        if !self.enabled_event.is_null() {
            unsafe {
                windows_sys::Win32::System::Threading::ResetEvent(self.enabled_event);
                windows_sys::Win32::Foundation::CloseHandle(self.enabled_event);
            }
        }
        if !self.menu_event.is_null() {
            unsafe { windows_sys::Win32::Foundation::CloseHandle(self.menu_event) };
        }
    }
}
