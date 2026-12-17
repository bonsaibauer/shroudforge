use super::apply_key_reservation::apply_key_reservation;
use super::apply_language_change::apply_language_change;
use super::apply_loader_setting::apply_loader_setting;
use super::apply_loader_settings::apply_loader_settings;
use super::apply_mod_enabled::apply_mod_enabled;
use super::apply_mod_settings::apply_mod_settings;
use super::assess_hotkey_change::assess_hotkey_change;
use super::change_notice_read_state::change_notice_read_state;
use super::change_storage_folder::change_storage_folder;
use super::copy_activity_log::copy_activity_log;
use super::handoff_to_client::handoff_to_client;
use super::invoke_updater_request::{UpdaterRequestResult, spawn as spawn_updater_request};
use super::native_menu_toggle::NativeMenuToggle;
use super::open_requested_folder::open_requested_folder;
use super::open_requested_link::open_requested_link;
use super::parse_ui_command::Command;
use super::parse_ui_command::UiCommand;
use super::parse_ui_command::parse_ui_command;
use super::read_host_arguments::Arguments;
use super::read_host_arguments::arguments;
use super::read_missing_updater_announcement;
use super::read_release_status::idle_release_status;
use super::read_ui_configuration::default_refresh;
use super::read_ui_configuration::default_toggle_key;
use super::read_ui_configuration::effective_provider;
use super::read_ui_configuration::live_settings_revision;
use super::read_ui_configuration::load_module_config;
use super::read_ui_configuration::load_user_config;
use super::read_ui_configuration::read_central_config;
use super::read_ui_snapshot::default_catalog_state;
use super::read_window_focus::foreground_is_shroudforge_window;
use super::read_window_focus::foreground_process;
use super::read_window_focus::foreground_title;
use super::read_window_focus::open_event;
use super::refresh_activity_log::refresh_activity_log;
use super::refresh_installed_mod::refresh_installed_mod;
use super::refresh_ui_snapshot::SnapshotRefresher;
use super::reload_loader_settings::reload_loader_settings;
use super::report_command_result::report_command_result;
use super::report_command_result::report_command_result_with_group_name;
use super::request_diagnostics::request_diagnostics;
use super::request_mod_action::request_mod_action;
use super::request_module_visibility::request_module_visibility;
use super::ui_snapshot_types::ModuleConfig;
use super::{
    dispatch_control_actions::dispatch_control_actions, watch_toggle_key::watch_toggle_key,
};
use shroudforge_logging::write_activity;
use shroudforge_window_management::WindowDefaults;
use shroudforge_window_management::apply_window_geometry;
use shroudforge_window_management::current_window_geometry;
use shroudforge_window_management::save_window_geometry;
use std::fs;
use std::process::Child;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;
use tao::dpi::LogicalSize;
use tao::event::Event;
use tao::event::StartCause;
use tao::event::WindowEvent;
use tao::event_loop::ControlFlow;
use tao::event_loop::EventLoopBuilder;
use tao::platform::windows::WindowBuilderExtWindows;
use tao::window::WindowBuilder;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::System::Threading::WaitForSingleObject;
use wry::WebContext;
use wry::WebViewBuilder;

const MAX_REMOTE_UI_WORKERS: usize = 8;
static ACTIVE_REMOTE_UI_WORKERS: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn spawn_remote_ui_worker(
    task: impl FnOnce() + Send + 'static,
) -> Result<(), &'static str> {
    if ACTIVE_REMOTE_UI_WORKERS
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |active| {
            (active < MAX_REMOTE_UI_WORKERS).then_some(active + 1)
        })
        .is_err()
    {
        return Err("Too many server requests are already in progress");
    }
    let result = std::thread::Builder::new()
        .name("shroudforge-remote-ui".into())
        .spawn(move || {
            struct WorkerGuard;
            impl Drop for WorkerGuard {
                fn drop(&mut self) {
                    ACTIVE_REMOTE_UI_WORKERS.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _guard = WorkerGuard;
            task();
        });
    match result {
        Ok(_) => Ok(()),
        Err(_) => {
            ACTIVE_REMOTE_UI_WORKERS.fetch_sub(1, Ordering::AcqRel);
            Err("Could not start a server request worker")
        }
    }
}

#[derive(Clone)]
pub(crate) enum UiEvent {
    Toggle,
    KeybindLabels(Vec<String>),
    KeybindCaptureFailed(String, String),
    PageCursor(tao::window::CursorIcon),
    RemoteCommandResult(String, String, Result<(), String>, &'static str, bool),
    RemoteAdminLoginResult(String, Result<String, String>),
    RemoteModResponse(String, String, serde_json::Value),
}

fn submit_remote_mod_request(
    root: &std::path::Path,
    proxy: tao::event_loop::EventLoopProxy<UiEvent>,
    request: serde_json::Value,
    action: String,
) {
    let root = root.to_owned();
    let request_id = request["requestId"].as_str().unwrap_or_default().to_owned();
    let failure_request_id = request_id.clone();
    let failure_action = action.clone();
    let failure_proxy = proxy.clone();
    if let Err(message) = spawn_remote_ui_worker(move || {
        let response = shroudforge_steam_networking::request_remote_ui(&root, &request)
            .unwrap_or_else(|error| {
                serde_json::json!({
                    "success": false,
                    "authorized": true,
                    "message": error
                })
            });
        let _ = proxy.send_event(UiEvent::RemoteModResponse(request_id, action, response));
    }) {
        let _ = failure_proxy.send_event(UiEvent::RemoteModResponse(
            failure_request_id,
            failure_action,
            serde_json::json!({
                "success": false,
                "authorized": true,
                "message": message
            }),
        ));
    }
}

struct KeybindCapture {
    request_id: String,
    delivered: bool,
}

fn cancel_keybind_capture(capture: &Mutex<Option<KeybindCapture>>, request_id: Option<&str>) {
    let Ok(mut owner) = capture.lock() else {
        return;
    };
    let Some(current) = owner.as_ref() else {
        return;
    };
    if request_id.is_some_and(|id| id != current.request_id) {
        return;
    }
    *owner = None;
    let _ =
        shroudforge_hotkeys::set_capture_active(false, shroudforge_hotkeys::InputDevice::Keyboard);
    let _ = shroudforge_hotkeys::take_captured_hotkey();
}

pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let arguments = arguments()?;
    shroudforge_loader_config::config::initialize_loader_config(&arguments.root)?;
    run_with_arguments(arguments)
}

pub(crate) fn run_with_arguments(arguments: Arguments) -> Result<(), Box<dyn std::error::Error>> {
    if let Err(error) = shroudforge_logging::initialize(&arguments.root, false) {
        eprintln!("Could not initialize UI logging: {error}");
    }
    if arguments.desktop {
        match handoff_to_client(&arguments.root) {
            Ok(Some(_)) => {
                let _ = shroudforge_logging::append(
                    &arguments.root,
                    'I',
                    "ui",
                    "Desktop Modloader handed over to the running game client UI.",
                );
                return Ok(());
            }
            Ok(None) => {}
            Err(error) => {
                let _ = shroudforge_logging::append(
                    &arguments.root,
                    'W',
                    "ui",
                    &format!("Could not hand over to the running game client UI: {error}"),
                );
            }
        }
    }
    if !arguments.desktop
        && !arguments.vanilla_session
        && read_central_config(&arguments.root)["modules"]["modloaderUi"]["enabled"] == false
    {
        return Ok(());
    }
    let mut module_config = load_module_config(&arguments.root).unwrap_or_else(|_| ModuleConfig {
        toggle_key: default_toggle_key(),
        refresh_milliseconds: default_refresh(),
    });
    let user_config = load_user_config(&arguments.root);
    let provider = effective_provider(&user_config);
    let release_state = Arc::new(Mutex::new(idle_release_status(&arguments.root)));
    let release_announcement = Arc::new(Mutex::new(
        read_missing_updater_announcement::read_cached(&arguments.root),
    ));
    let announcement_config = read_central_config(&arguments.root);
    if !arguments.server && !arguments.vanilla_session {
        read_missing_updater_announcement::start_refresh(
            &arguments.root,
            &announcement_config,
            release_announcement.clone(),
        );
    }
    let catalog_state = Arc::new(Mutex::new(default_catalog_state()));
    let stop_event = arguments
        .stop_name
        .as_deref()
        .map(open_event)
        .unwrap_or(std::ptr::null_mut());
    let event_loop = EventLoopBuilder::<UiEvent>::with_user_event().build();
    // Tao registers raw devices when creating its loop. This UI uses window
    // events, so release Tao's device receiver before SDL owns keyboard input.
    event_loop.set_device_event_filter(tao::event_loop::DeviceEventFilter::Always);
    if let Err(error) = shroudforge_hotkeys::initialize() {
        let _ = shroudforge_logging::append(&arguments.root, 'W', "hotkeys", &error);
    }
    let modloader_height = event_loop
        .primary_monitor()
        .map(|monitor| {
            ((monitor.size().height as f64 / monitor.scale_factor()) * 0.92)
                .min(988.0)
                .max(560.0)
        })
        .unwrap_or(988.0);
    let (icon_rgba, icon_width, icon_height) = shroudforge_ui_resources::rgba()?;
    let icon = tao::window::Icon::from_rgba(icon_rgba, icon_width, icon_height)?;
    let title = "ShroudForge | Modloader";
    let (inner_width, inner_height) = (1290.0, modloader_height);
    let window_defaults = WindowDefaults {
        width: inner_width,
        height: inner_height,
    };
    let window = WindowBuilder::new()
        .with_window_icon(Some(icon.clone()))
        .with_taskbar_icon(Some(icon))
        .with_title(title)
        .with_decorations(false)
        .with_always_on_top(false)
        .with_resizable(true)
        .with_visible(arguments.desktop)
        .with_inner_size(LogicalSize::new(inner_width, inner_height))
        .build(&event_loop)?;
    // tao keeps invisible 4 px resize insets (left, right, bottom) on
    // undecorated windows for the DWM drop shadow. Wine has no DWM shadow and
    // paints those insets as a light border, so the page fills the window
    // there; tao's own edge hit-testing still allows resizing.
    shroudforge_window_management::disable_undecorated_shadow_under_wine(&window);

    let window_config_module = "modloaderUi";
    let mut saved_position = read_central_config(&arguments.root)["modules"][window_config_module]
        ["window"]["position"]
        .clone();
    let mut effective_window_geometry =
        apply_window_geometry(&window, &saved_position, false, window_defaults);
    let (sender, receiver) = mpsc::channel();
    let hotkey_proxy = event_loop.create_proxy();
    let remote_proxy = event_loop.create_proxy();
    let hotkey_key = Arc::new(RwLock::new(shroudforge_hotkeys::parse_hotkey(
        &module_config.toggle_key,
    )?));
    let hotkey_key_watcher = hotkey_key.clone();
    let game_pid = arguments.game_pid;
    watch_toggle_key(
        hotkey_proxy.clone(),
        hotkey_key_watcher,
        game_pid,
        arguments.desktop,
    );
    let mut native_menu_toggle =
        if !arguments.desktop && !arguments.server && !arguments.vanilla_session {
            let enabled = read_central_config(&arguments.root)
                .pointer("/general/showNativeModMenu")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            match NativeMenuToggle::new(game_pid, enabled, hotkey_proxy.clone()) {
                Ok(toggle) => toggle,
                Err(error) => {
                    let _ =
                        shroudforge_logging::append(&arguments.root, 'W', "native-menu", &error);
                    None
                }
            }
        } else {
            None
        };
    let control_sender = sender.clone();
    let (updater_request_sender, updater_request_receiver) =
        mpsc::channel::<UpdaterRequestResult>();
    let capture_root = arguments.root.clone();
    let capture_owner = Arc::new(Mutex::new(None::<KeybindCapture>));
    let ipc_capture_owner = capture_owner.clone();
    let keybind_proxy = event_loop.create_proxy();
    let handler = move |message: wry::http::Request<String>| {
        let Ok(value) = serde_json::from_str::<UiCommand>(message.body()) else {
            return;
        };
        if value.command == "keybind-capture" {
            if !value.enabled.unwrap_or(false) {
                cancel_keybind_capture(&ipc_capture_owner, value.id.as_deref());
                return;
            }
            let request_id = value.request_id.unwrap_or_default();
            if request_id.is_empty() {
                return;
            }
            let Ok(mut owner) = ipc_capture_owner.lock() else {
                return;
            };
            let _ = shroudforge_hotkeys::take_captured_hotkey();
            let device = value
                .device
                .unwrap_or(shroudforge_hotkeys::InputDevice::Keyboard);
            if let Err(error) = shroudforge_hotkeys::set_capture_active(true, device) {
                *owner = None;
                let _ = shroudforge_logging::append(&capture_root, 'E', "hotkeys", &error);
                let _ = keybind_proxy.send_event(UiEvent::KeybindCaptureFailed(request_id, error));
            } else {
                let _ = shroudforge_logging::append(
                    &capture_root,
                    'D',
                    "hotkeys",
                    &format!("Shortcut capture started: {device:?}"),
                );
                *owner = Some(KeybindCapture {
                    request_id,
                    delivered: false,
                });
            }
            return;
        }
        if value.command == "cursor" {
            if shroudforge_window_management::running_under_wine() {
                if let Some(icon) = value
                    .id
                    .as_deref()
                    .and_then(shroudforge_window_management::page_cursor_icon)
                {
                    let _ = keybind_proxy.send_event(UiEvent::PageCursor(icon));
                }
            }
            return;
        }
        if value.command == "keybind-labels" {
            if let Some(values) = value.values.and_then(|values| values.as_array().cloned()) {
                if values.len() <= 256 {
                    let bindings = values
                        .into_iter()
                        .filter_map(|value| {
                            value
                                .as_str()
                                .filter(|value| !value.is_empty() && value.len() <= 100)
                                .map(str::to_owned)
                        })
                        .collect();
                    let _ = keybind_proxy.send_event(UiEvent::KeybindLabels(bindings));
                }
            }
            return;
        }
        let Some(command) = parse_ui_command(value, arguments.desktop, arguments.server) else {
            return;
        };
        let _ = sender.send(command);
    };
    // WebView2 locks a user-data directory while a WebContext is alive.
    // The Modloader, Debug Console, and World Editor windows run side by
    // side, so each host must own a distinct profile directory.
    let profile_name = "modloader-ui";
    let profile =
        shroudforge_loader_config::paths::webview_profile(&arguments.root).join(profile_name);
    fs::create_dir_all(&profile)?;
    let mut web_context = WebContext::new(Some(profile));
    let html = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../build/ui/modloader/index.html"
    ));
    let webview = shroudforge_ui_resources::with_embedded_document(
        WebViewBuilder::new_with_web_context(&mut web_context),
        html.as_bytes(),
    )
    .with_background_color((5, 12, 21, 255))
    .with_initialization_script(&format!(
        "window.__shroudforgeStartup = {};",
        serde_json::json!({
            "visible": arguments.desktop,
            "reducedMotion": announcement_config.pointer("/general/reducedMotion")
                .and_then(serde_json::Value::as_bool).unwrap_or(false),
        })
    ))
    .with_ipc_handler(handler)
    .build(&window)?;
    let _ = webview.set_visible(window.is_visible() && !window.is_minimized());

    let mut shown = arguments.desktop;
    let mut window_topmost = false;
    let mut shown_at = Instant::now();
    let mut refresher = SnapshotRefresher::start(
        &arguments,
        &release_state,
        &release_announcement,
        &catalog_state,
    );
    let initial_window_state = shroudforge_loader_config::config::window_state(&arguments.root);
    let mut visibility_request_id = initial_window_state["modloaderUi"]["requestId"]
        .as_u64()
        .unwrap_or(0);
    let _ = shroudforge_loader_config::config::publish_window_visibility(
        &arguments.root,
        "modloaderUi",
        shown,
    );
    if !arguments.desktop {
        if let Err(error) = shroudforge_loader_config::config::publish_modloader_client_pid(
            &arguments.root,
            unsafe { GetCurrentProcessId() },
        ) {
            let _ = shroudforge_logging::append(
                &arguments.root,
                'W',
                "ui",
                &format!("Could not publish the game client UI process: {error}"),
            );
        }
    }
    if read_central_config(&arguments.root)["modules"]["debugConsole"]["enabled"] == false {
        let _ = shroudforge_loader_config::config::publish_window_visibility(
            &arguments.root,
            "debugConsole",
            false,
        );
    }
    let mut next_refresh = Instant::now();
    let mut latest_snapshot = String::new();
    let mut last_snapshot = String::new();
    let mut ui_ready = false;
    let mut opening = 1u64;
    let mut started_opening = 0u64;
    let mut latest_snapshot_opening = 0u64;
    let mut last_snapshot_opening = 0u64;
    let mut last_window_state = String::new();
    let mut webview_visible = window.is_visible() && !window.is_minimized();
    let mut next_announcement_retry = Instant::now() + Duration::from_secs(30);
    let mut next_visibility_poll = Instant::now();
    let mut next_client_handoff_poll = Instant::now();
    let mut next_window_state_refresh = Instant::now();
    let mut next_control_poll = Instant::now();
    let mut active_provider = provider;
    let mut desktop_debug_console: Option<Child> = None;
    let mut recovered_control_actions = false;
    let mut loaded_settings_revision = live_settings_revision(&arguments.root);
    let mut keybind_layout_revision = shroudforge_hotkeys::layout_revision();
    let mut pending_window_geometry_save: Option<Instant> = None;
    let main_menu_preload_event_name =
        (!arguments.desktop && !arguments.server && !arguments.vanilla_session).then(|| {
            format!(
                "Local\\ShroudForge.ModloaderUI.MainMenu.{}",
                arguments.game_pid
            )
        });
    let mut main_menu_preload_event = main_menu_preload_event_name
        .as_deref()
        .map(open_event)
        .unwrap_or(std::ptr::null_mut());
    let mut initial_snapshot_requested = false;
    let mut initial_snapshot_running = false;
    let mut next_main_menu_preload_retry = Instant::now();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. })
            | Event::NewEvents(StartCause::Init) => {
                if pending_window_geometry_save
                    .is_some_and(|deadline| Instant::now() >= deadline)
                {
                    pending_window_geometry_save = None;
                    if current_window_geometry(&window)
                        .is_some_and(|geometry| geometry != effective_window_geometry)
                    {
                        if let Ok(Some(geometry)) = save_window_geometry(
                            &arguments.root,
                            window_config_module,
                            &window,
                        ) {
                            saved_position = geometry.clone();
                            effective_window_geometry = geometry;
                        }
                    }
                }
                if desktop_debug_console
                    .as_mut()
                    .is_some_and(|child| child.try_wait().ok().flatten().is_some())
                {
                    desktop_debug_console = None;
                }
                if (!stop_event.is_null()
                    && unsafe { WaitForSingleObject(stop_event, 0) } == WAIT_OBJECT_0)
                    || (!arguments.game_process.is_null()
                        && unsafe { WaitForSingleObject(arguments.game_process, 0) }
                            == WAIT_OBJECT_0)
                {
                    let _ = shroudforge_loader_config::config::publish_window_visibility(
                        &arguments.root,
                        "modloaderUi",
                        false,
                    );
                    if !stop_event.is_null() {
                        unsafe { CloseHandle(stop_event) };
                    }
                    if !arguments.game_process.is_null() {
                        unsafe { CloseHandle(arguments.game_process) };
                    }
                    *control_flow = ControlFlow::Exit;
                    return;
                }
                if !initial_snapshot_requested {
                    if main_menu_preload_event.is_null()
                        && Instant::now() >= next_main_menu_preload_retry
                    {
                        if let Some(name) = main_menu_preload_event_name.as_deref() {
                            main_menu_preload_event = open_event(name);
                        }
                        next_main_menu_preload_retry =
                            Instant::now() + Duration::from_millis(250);
                    }
                    if !main_menu_preload_event.is_null()
                        && unsafe { WaitForSingleObject(main_menu_preload_event, 0) }
                            == WAIT_OBJECT_0
                    {
                        refresher.request(&active_provider, opening);
                        initial_snapshot_requested = true;
                        initial_snapshot_running = true;
                    }
                }
                if arguments.desktop && Instant::now() >= next_client_handoff_poll {
                    let mut retry_after = Duration::from_millis(250);
                    match handoff_to_client(&arguments.root) {
                        Ok(Some(_)) => {
                            let _ = shroudforge_logging::append(
                                &arguments.root,
                                'I',
                                "ui",
                                "Desktop Modloader handed over to the running game client UI.",
                            );
                            let _ = shroudforge_loader_config::config::publish_window_visibility(
                                &arguments.root,
                                "modloaderUi",
                                false,
                            );
                            *control_flow = ControlFlow::Exit;
                            return;
                        }
                        Ok(None) => {}
                        Err(error) => {
                            let _ = shroudforge_logging::append(
                                &arguments.root,
                                'W',
                                "ui",
                                &format!("Could not hand over to the running game client UI: {error}"),
                            );
                            retry_after = Duration::from_secs(5);
                        }
                    }
                    next_client_handoff_poll = Instant::now() + retry_after;
                }
                if Instant::now() >= next_control_poll {
                    let current_settings_revision = live_settings_revision(&arguments.root);
                    if current_settings_revision != loaded_settings_revision {
                        if let Ok(updated_module_config) = load_module_config(&arguments.root) {
                            let toggle_key = shroudforge_hotkeys::parse_hotkey(&updated_module_config.toggle_key)
                                .ok().flatten();
                            active_provider =
                                effective_provider(&load_user_config(&arguments.root));
                            module_config = updated_module_config;
                            if let Ok(mut binding) = hotkey_key.write() {
                                *binding = toggle_key;
                            }
                            if read_central_config(&arguments.root)["modules"]["debugConsole"]["enabled"] == false {
                                let _ = shroudforge_loader_config::config::publish_window_visibility(
                                    &arguments.root,
                                    "debugConsole",
                                    false,
                                );
                            }
                            if !arguments.desktop && !arguments.vanilla_session
                                && read_central_config(&arguments.root)["modules"]["modloaderUi"]["enabled"] == false
                            {
                                shown = false;
                                window.set_visible(false);
                                let _ = shroudforge_loader_config::config::publish_window_visibility(
                                    &arguments.root,
                                    "modloaderUi",
                                    false,
                                );
                                *control_flow = ControlFlow::Exit;
                                return;
                            }
                        }
                        loaded_settings_revision = current_settings_revision;
                    }
                    if !arguments.vanilla_session {
                        dispatch_control_actions(&arguments, &control_sender, &mut recovered_control_actions);
                    }
                    if let Some(toggle) = native_menu_toggle.as_mut() {
                        let enabled = read_central_config(&arguments.root)
                            .pointer("/general/showNativeModMenu")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false);
                        if !toggle.set_enabled(enabled) {
                            let _ = shroudforge_logging::append(
                                &arguments.root,
                                'W',
                                "native-menu",
                                "Could not update native mod menu visibility",
                            );
                        }
                    }
                    next_control_poll = Instant::now() + Duration::from_secs(1);
                }
                while let Ok(result) = updater_request_receiver.try_recv() {
                    if result.operation == "remove-mod" {
                        report_command_result(
                            &arguments.root,
                            &webview,
                            &result.request_id,
                            &result.subject,
                            "Remove mod",
                            result.result.map(|_| ()),
                            "mod.removedToast",
                            None,
                            false,
                        );
                        next_refresh = Instant::now();
                        continue;
                    }
                    if result.operation == "search-catalog" {
                        match result.result {
                            Ok(value) => {
                                if let Ok(mut catalog) = catalog_state.lock() {
                                    *catalog = value;
                                    catalog["state"] = "ready".into();
                                    catalog["message"] = if catalog["items"].as_array().is_some_and(Vec::is_empty) {
                                        "No matching ShroudEdit mods found.".into()
                                    } else {
                                        serde_json::Value::Null
                                    };
                                }
                            }
                            Err(error) => {
                                let unavailable =
                                    super::report_command_result::is_module_unavailable_warning(&error);
                                if let Ok(mut catalog) = catalog_state.lock() {
                                    catalog["state"] = if unavailable { "idle" } else { "error" }.into();
                                    catalog["message"] = if unavailable {
                                        serde_json::Value::Null
                                    } else {
                                        error.clone().into()
                                    };
                                    catalog["items"] = serde_json::json!([]);
                                }
                                report_command_result(
                                    &arguments.root,
                                    &webview,
                                    &result.request_id,
                                    "ShroudEdit",
                                    "Search catalog",
                                    Err(error),
                                    "catalog.searchFailed",
                                    None,
                                    false,
                                );
                            }
                        }
                        next_refresh = Instant::now();
                        continue;
                    }
                    if result.operation == "load-catalog-project" {
                        if let Ok(mut catalog) = catalog_state.lock() {
                            match result.result {
                                Ok(detail) => {
                                    catalog["detail"] = detail;
                                    catalog["detailState"] = "ready".into();
                                    catalog["detailError"] = serde_json::Value::Null;
                                }
                                Err(error) => {
                                    catalog["detail"] = serde_json::Value::Null;
                                    catalog["detailState"] = "error".into();
                                    catalog["detailError"] = error.into();
                                }
                            }
                        }
                        next_refresh = Instant::now();
                        continue;
                    }
                    if result.operation == "preview-modpack" {
                        if let Ok(mut catalog) = catalog_state.lock() {
                            match result.result {
                                Ok(preview) => {
                                    catalog["packPreview"] = preview;
                                    catalog["packPreviewState"] = "ready".into();
                                    catalog["packPreviewError"] = serde_json::Value::Null;
                                }
                                Err(error) => {
                                    catalog["packPreview"] = serde_json::Value::Null;
                                    catalog["packPreviewState"] = "error".into();
                                    catalog["packPreviewError"] = error.into();
                                }
                            }
                        }
                        next_refresh = Instant::now();
                        continue;
                    }
                    if result.operation == "check-system-update" {
                        if let Ok(mut release) = release_state.lock() {
                            match &result.result {
                                Ok(value) => {
                                    release["state"] = "idle".into();
                                    release["message"] = value["message"].clone();
                                }
                                Err(error) => {
                                    let unavailable = super::report_command_result::
                                        is_module_unavailable_warning(error);
                                    release["state"] =
                                        if unavailable { "idle" } else { "error" }.into();
                                    release["message"] = if unavailable {
                                        serde_json::Value::Null
                                    } else {
                                        error.clone().into()
                                    };
                                }
                            }
                        }
                    }
                    if result.operation.starts_with("recycle-bin-")
                        || matches!(
                            result.operation.as_str(),
                            "convert-schematic" | "convert-automatic-schematics"
                        )
                    {
                        let unavailable = result.result.as_ref().err().is_some_and(|error| {
                            super::report_command_result::is_module_unavailable_warning(error)
                        });
                        let is_list = result.operation == "recycle-bin-list";
                        if result.report_result || unavailable || result.result.is_err() {
                            let (action, success_message) = match result.operation.as_str() {
                                "recycle-bin-restore" => (
                                    "Restore recycle bin entry",
                                    "recycleBin.restored",
                                ),
                                "recycle-bin-delete" => (
                                    "Delete recycle bin entry",
                                    "recycleBin.deleted",
                                ),
                                "recycle-bin-empty" => {
                                    ("Empty recycle bin", "recycleBin.emptied")
                                }
                                "convert-schematic" => {
                                    ("Convert schematic", "schematics.updated")
                                }
                                "convert-automatic-schematics" => {
                                    ("Convert schematics", "schematics.updated")
                                }
                                _ => (
                                    "Load recycle bin",
                                    if result.result.is_ok() {
                                        "recycleBin.loaded"
                                    } else {
                                        "recycleBin.error"
                                    },
                                ),
                            };
                            let command_result = result
                                .result
                                .as_ref()
                                .map(|_| ())
                                .map_err(|error| error.clone());
                            report_command_result(
                                &arguments.root,
                                &webview,
                                &result.request_id,
                                "Updates",
                                action,
                                command_result,
                                success_message,
                                None,
                                false,
                            );
                        }
                        if is_list && !unavailable {
                            if let Ok(value) = result.result {
                                let payload = serde_json::json!({
                                    "requestId": result.request_id,
                                    "entries": value["entries"].clone()
                                });
                                if let Ok(payload) = serde_json::to_string(&payload) {
                                    let _ = webview.evaluate_script(&format!(
                                        "window.dispatchEvent(new CustomEvent('shroudforge-recycle-bin-list',{{detail:{payload}}}));"
                                    ));
                                }
                            }
                        }
                        continue;
                    }
                    if result.request_id.is_empty() {
                        next_refresh = Instant::now();
                        continue;
                    }
                    let (default_source, action, default_message) =
                        match result.operation.as_str() {
                            "check-system-update" => (
                                "Updates",
                                "Check for updates",
                                "updates.check.upToDate",
                            ),
                            "check-mod-updates" => (
                                "Updates",
                                "Check mod updates",
                                "updates.mods.checked",
                            ),
                            "stage-system-update" => {
                                ("Updates", "Stage update", "updates.stagedQueued")
                            }
                            "enqueue-system-update" => (
                                "Updates",
                                "Add system update to queue",
                                "updates.queue.added",
                            ),
                            "queue-latest-installation" => (
                                "Updates",
                                "Queue latest ShroudForge installation",
                                "updater.installation.queued",
                            ),
                            "prepare-desktop-migration" => (
                                "Updates",
                                "Prepare ShroudForge desktop migration",
                                "updater.installation.desktopMigrationOpened",
                            ),
                            "queue-uninstall" => (
                                "Updates",
                                "Queue ShroudForge uninstallation",
                                "updater.uninstall.queued",
                            ),
                            "select-update-queue-items" => (
                                "Updates",
                                "Change update selection",
                                "updates.queue.selectionChanged",
                            ),
                            "remove-update-queue-item" => (
                                "Updates",
                                "Remove update from queue",
                                "updates.queue.removed",
                            ),
                            "start-update-queue" => (
                                "Updates",
                                "Start update queue",
                                "updates.queue.started",
                            ),
                            "clear-update-queue" => {
                                ("Updates", "Clear update queue", "updates.queue.cleared")
                            },
                            "cancel-update" => ("Updates", "Cancel update", "updates.cancelled"),
                            "install-mod" => (
                                "ShroudEdit",
                                "Queue mod install",
                                "mod.install.queued",
                            ),
                            "install-mods" => (
                                "ShroudEdit",
                                "Queue selected mod installs",
                                "mod.install.queued",
                            ),
                            "update-mod" => ("ShroudEdit", "Update mod", "mod.update.queued"),
                            "restore-gamefiles" => (
                                "Backup Management",
                                "Restore Gamefiles",
                                "backups.restore.queued",
                            ),
                            "capture-verified-gamefile-originals" => (
                                "Backup Management",
                                "Capture verified original gamefiles",
                                "backups.originals.captured",
                            ),
                            _ => ("Updater", "Run updater request", "updates.queue.started"),
                        };
                    let success_message = result
                        .result
                        .as_ref()
                        .ok()
                        .and_then(|value| value["successMessage"].as_str())
                        .unwrap_or(default_message)
                        .to_owned();
                    let source = if matches!(
                        result.operation.as_str(),
                        "install-mod" | "install-mods" | "update-mod"
                    ) && !result.subject.is_empty()
                    {
                        &result.subject
                    } else {
                        default_source
                    };
                    report_command_result(
                        &arguments.root,
                        &webview,
                        &result.request_id,
                        source,
                        action,
                        result.result.map(|_| ()),
                        &success_message,
                        None,
                        false,
                    );
                    next_refresh = Instant::now();
                }
                while let Ok(command) = receiver.try_recv() {
                    if arguments.vanilla_session {
                        let blocked = match &command {
                            Command::SetWindowVisibility(_, _, id)
                            | Command::RunModAction(_, _, id)
                            | Command::UpdaterRequest(_, _, id, _)
                            | Command::Diagnostics(_, _, id)
                            | Command::RemoteAdminLogin(_, id)
                            | Command::FetchServerMods(_, id)
                            | Command::FetchServerRights(id)
                            | Command::SaveServerRights(_, id) => Some(id.clone()),
                            _ => None,
                        };
                        if let Some(request_id) = blocked {
                            report_command_result(&arguments.root, &webview, &request_id,
                                "Modloader", "Vanilla mode", Err("This action is unavailable while the game is running in Vanilla mode".into()),
                                "settings.saved", None, false);
                            continue;
                        }
                    }
                    let server_target = shroudforge_loader_config::config::read_loader(&arguments.root)
                        .ok()
                        .and_then(|config| {
                            config
                                .pointer("/modules/modloaderUi/remoteTarget")
                                .and_then(serde_json::Value::as_str)
                                .map(|target| target == "server")
                        })
                        .unwrap_or(false);
                    let remote_request = if server_target && !arguments.server {
                        match &command {
                            Command::FetchServerMods(_, request_id)
                            | Command::FetchServerRights(request_id)
                            | Command::SaveServerRights(_, request_id)
                            | Command::RefreshMod(_, request_id)
                            | Command::SetModEnabled(_, _, _, request_id)
                            | Command::SaveKeyReservation(_, _, _, _, request_id)
                            | Command::SaveModSettings(_, _, _, request_id)
                            | Command::AssessHotkey(
                                shroudforge_package::HotkeyAssessmentTarget::Mod { .. },
                                request_id,
                            )
                            | Command::SaveSettings(_, request_id)
                            | Command::RunModAction(_, _, request_id)
                            | Command::UpdaterRequest(_, _, request_id, _)
                            | Command::Diagnostics(_, _, request_id) => Some(request_id.clone()),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    if let Some(request_id) = remote_request {
                        let locale = read_central_config(&arguments.root)
                            .pointer("/general/locale")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("en-GB")
                            .to_owned();
                        let request = match &command {
                            Command::FetchServerMods(server_locale, request_id) => serde_json::json!({
                                "type": "mods-list",
                                "requestId": request_id,
                                "locale": server_locale
                            }),
                            Command::FetchServerRights(request_id) => serde_json::json!({
                                "type": "server-rights-list",
                                "requestId": request_id
                            }),
                            Command::SaveServerRights(values, request_id) => serde_json::json!({
                                "type": "server-rights-update",
                                "requestId": request_id,
                                "values": values
                            }),
                            Command::RefreshMod(_, request_id) => serde_json::json!({
                                "type": "mods-list",
                                "requestId": request_id,
                                "locale": locale
                            }),
                            Command::SetModEnabled(id, enabled, revision, request_id) => serde_json::json!({
                                "type": "mod-operation", "operation": "set-enabled",
                                "requestId": request_id, "modId": id, "enabled": enabled,
                                "revision": revision, "locale": locale
                            }),
                            Command::SaveModSettings(id, values, revision, request_id) => serde_json::json!({
                                "type": "mod-operation", "operation": "save-settings",
                                "requestId": request_id, "modId": id, "values": values,
                                "revision": revision, "locale": locale
                            }),
                            Command::SaveKeyReservation(id, key, device, reserved, request_id) => {
                                let device = match device {
                                    shroudforge_hotkeys::InputDevice::Keyboard => "keyboard",
                                    shroudforge_hotkeys::InputDevice::Mouse => "mouse",
                                };
                                serde_json::json!({
                                    "type": "mod-operation", "operation": "key-reservation",
                                    "requestId": request_id, "modId": id, "key": key,
                                    "device": device, "reserved": reserved, "locale": locale
                                })
                            }
                            Command::AssessHotkey(
                                shroudforge_package::HotkeyAssessmentTarget::Mod { id, key, values },
                                request_id,
                            ) => serde_json::json!({
                                "type": "mod-operation", "operation": "assess-hotkey",
                                "requestId": request_id, "modId": id, "key": key,
                                "values": values, "locale": locale
                            }),
                            Command::RunModAction(id, action, request_id) => serde_json::json!({
                                "type": "mod-operation", "operation": "run-action",
                                "requestId": request_id, "modId": id, "action": action,
                                "locale": locale
                            }),
                            _ => {
                                report_command_result(
                                    &arguments.root,
                                    &webview,
                                    &request_id,
                                    "Modloader",
                                    "Server action",
                                    Err("This action is not available for the server target yet.".into()),
                                    "settings.saved",
                                    None,
                                    false,
                                );
                                continue;
                            }
                        };
                        let action = match &command {
                            Command::FetchServerMods(_, _) | Command::RefreshMod(_, _) => "Load server mods",
                            Command::FetchServerRights(_) => "Load server rights",
                            Command::SaveServerRights(_, _) => "Save server rights",
                            Command::SaveModSettings(_, _, _, _) => "Save server mod settings",
                            Command::SetModEnabled(_, enabled, _, _) if *enabled => "Enable server mod",
                            Command::SetModEnabled(_, _, _, _) => "Disable server mod",
                            Command::SaveKeyReservation(_, _, _, _, _) => "Save server key reservation",
                            Command::AssessHotkey(_, _) => "Assess server hotkey",
                            Command::RunModAction(_, _, _) => "Run server mod action",
                            _ => "Server Modloader action",
                        };
                        submit_remote_mod_request(
                            &arguments.root,
                            remote_proxy.clone(),
                            request,
                            action.to_owned(),
                        );
                        continue;
                    }
                    match command {
                        Command::MinimizeWindow => window.set_minimized(true),
                        Command::ToggleMaximizeWindow => {
                            window.set_maximized(!window.is_maximized());
                        }
                        Command::ResetWindowGeometry(module, component, request_id) => {
                            let result = shroudforge_window_management::reset_window_geometry(
                                &arguments.root,
                                &module,
                                &component,
                            );
                            let success_message = match component.as_str() {
                                "position" => "settings.modules.windowGeometry.positionResetSuccess",
                                "size" => "settings.modules.windowGeometry.sizeResetSuccess",
                                _ => "settings.modules.windowGeometry.positionResetSuccess",
                            };
                            let action = format!("Reset {component} for {module}");
                            report_command_result(
                                &arguments.root,
                                &webview,
                                &request_id,
                                "Settings",
                                &action,
                                result,
                                success_message,
                                None,
                                false,
                            );
                            next_refresh = Instant::now();
                        }
                        Command::Hide(request_id) => {
                            let _ = webview.evaluate_script("window.__shroudforgeStartScreen?.cover();");
                            cancel_keybind_capture(&capture_owner, None);
                            let result = shroudforge_loader_config::config::publish_window_visibility(
                                &arguments.root,
                                "modloaderUi",
                                false,
                            );
                            report_command_result(
                                &arguments.root,
                                &webview,
                                &request_id,
                                "Modloader UI",
                                "Hide window",
                                result,
                                "settings.visibilityRequested",
                                None,
                                false,
                            );
                            if arguments.desktop {
                                *control_flow = ControlFlow::Exit;
                            } else {
                                shown = false;
                                window.set_visible(false);
                            }
                        }
                        Command::Drag(request_id) => {
                            let result = window.drag_window().map_err(|error| error.to_string());
                            report_command_result(
                                &arguments.root,
                                &webview,
                                &request_id,
                                "Modloader UI",
                                "Move window",
                                result,
                                "settings.visibilityRequested",
                                None,
                                false,
                            );
                        }
                        Command::Refresh(request_id) => refresh_activity_log(
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::CopyLogs(request_id) => copy_activity_log(
                            request_id,
                            &arguments,
                            &webview,
                        ),
                        Command::FetchServerMods(_, request_id) => report_command_result(
                            &arguments.root,
                            &webview,
                            &request_id,
                            "Server Modloader",
                            "Load server mods",
                            Err("Select the server target before loading server mods".into()),
                            "mod.refreshed",
                            None,
                            false,
                        ),
                        Command::FetchServerRights(request_id)
                        | Command::SaveServerRights(_, request_id) => report_command_result(
                            &arguments.root,
                            &webview,
                            &request_id,
                            "Server Modloader",
                            "Server rights",
                            Err("Select the server target before managing server rights".into()),
                            "settings.saved",
                            None,
                            false,
                        ),
                        Command::RefreshMod(id, request_id) => refresh_installed_mod(
                            id,
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::ReloadSettings(request_id) => reload_loader_settings(
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::SaveLanguage(locale, request_id) => apply_language_change(
                            locale,
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::OpenUrl(url, request_id) => open_requested_link(
                            url,
                            request_id,
                            &arguments,
                            &webview,
                        ),
                        Command::SetModEnabled(id, enabled, revision, request_id) => apply_mod_enabled(
                            id,
                            enabled,
                            revision,
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::SaveModSettings(id, values, revision, request_id) => apply_mod_settings(
                            id,
                            values,
                            revision,
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::SaveKeyReservation(id, key, device, reserved, request_id) => {
                            apply_key_reservation(
                                id,
                                key,
                                device,
                                reserved,
                                request_id,
                                &arguments,
                                &webview,
                                &mut next_refresh,
                            )
                        }
                        Command::AssessHotkey(target, request_id) => assess_hotkey_change(
                            target,
                            request_id,
                            &arguments,
                            &webview,
                        ),
                        Command::SaveSettings(settings, request_id) => apply_loader_settings(
                            settings,
                            request_id,
                            &arguments,
                            &webview,
                            &mut active_provider,
                            &mut next_refresh,
                        ),
                        Command::SaveSetting(scope, module, key, setting, target, request_id) => apply_loader_setting(
                            scope,
                            module,
                            key,
                            setting,
                            target,
                            request_id,
                            &arguments,
                            &webview,
                            remote_proxy.clone(),
                            &mut next_refresh,
                        ),
                        Command::RemoteAdminLogin(mut password, request_id) => {
                            let root = arguments.root.clone();
                            let proxy = remote_proxy.clone();
                            let failure_request_id = request_id.clone();
                            let failure_proxy = proxy.clone();
                            if let Err(message) = spawn_remote_ui_worker(move || {
                                let result = shroudforge_steam_networking::request_remote_ui(
                                    &root,
                                    &serde_json::json!({
                                        "type": "admin-login",
                                        "requestId": request_id.clone(),
                                        "password": password.clone()
                                    }),
                                )
                                .and_then(|response| {
                                    if response["success"] == true {
                                        Ok(response["groupName"]
                                            .as_str()
                                            .filter(|name| !name.trim().is_empty())
                                            .unwrap_or("Server admin")
                                            .to_owned())
                                    } else {
                                        Err(response["message"]
                                            .as_str()
                                            .unwrap_or("Admin authentication failed")
                                            .to_owned())
                                    }
                                });
                                password.clear();
                                let _ = proxy.send_event(UiEvent::RemoteAdminLoginResult(
                                    request_id,
                                    result,
                                ));
                            }) {
                                let _ = failure_proxy.send_event(UiEvent::RemoteAdminLoginResult(
                                    failure_request_id,
                                    Err(message.into()),
                                ));
                            }
                        }
                        Command::BrowsePath(key, request_id) => change_storage_folder(
                            key,
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::OpenPath(key, request_id) => open_requested_folder(
                            key,
                            request_id,
                            &arguments,
                            &webview,
                        ),
                        Command::SetWindowVisibility(module, visible, request_id) => request_module_visibility(
                            module,
                            visible,
                            request_id,
                            &arguments,
                            &webview,
                            &mut desktop_debug_console,
                            &mut next_refresh,
                        ),
                        Command::RunModAction(id, action, request_id) => request_mod_action(
                            id,
                            action,
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::ManageSchematic(action, id, value, request_id) => {
                            use base64::Engine as _;
                            let result = (|| -> Result<(), String> {
                                match action.as_str() {
                                    "import" => {
                                        let encoded = value.as_str().ok_or("Schematic data is missing")?;
                                        let encoded = encoded.rsplit_once(',').map_or(encoded, |(_, data)| data);
                                        let bytes = base64::engine::general_purpose::STANDARD
                                            .decode(encoded)
                                            .map_err(|error| format!("Schematic data is invalid: {error}"))?;
                                        shroudforge_schematics::schematic_library::import_schematic(
                                            &arguments.root,
                                            &id,
                                            &bytes,
                                        )
                                    }
                                    "rename" => {
                                        shroudforge_schematics::schematic_library::rename(
                                            &arguments.root,
                                            &id,
                                            value
                                                .as_str()
                                                .ok_or("New schematic name is missing")?,
                                        )
                                    }
                                    "duplicate" => {
                                        shroudforge_schematics::schematic_library::duplicate(
                                            &arguments.root,
                                            &id,
                                            value
                                                .as_str()
                                                .ok_or("New schematic name is missing")?,
                                        )
                                    }
                                    "delete" => shroudforge_schematics::schematic_library::delete(
                                        &arguments.root,
                                        &id,
                                    ),
                                    "set-cover" => {
                                        let encoded =
                                            value.as_str().ok_or("Cover image data is missing")?;
                                        let encoded = encoded.rsplit_once(',').map_or(encoded, |(_, data)| data);
                                        let bytes = base64::engine::general_purpose::STANDARD
                                            .decode(encoded)
                                            .map_err(|error| format!("Cover image data is invalid: {error}"))?;
                                        shroudforge_schematics::schematic_library::set_cover(
                                            &arguments.root,
                                            &id,
                                            &bytes,
                                        )
                                    }
                                    "undo-cover" => {
                                        shroudforge_schematics::schematic_library::undo_cover(
                                            &arguments.root,
                                            &id,
                                        )
                                    }
                                    _ => Err("Unsupported Schematics action".into()),
                                }
                            })();
                            report_command_result(
                                &arguments.root,
                                &webview,
                                &request_id,
                                "Schematics",
                                &action,
                                result,
                                "schematics.updated",
                                None,
                                false,
                            );
                            next_refresh = Instant::now();
                        }
                        Command::UpdaterRequest(operation, subject, request_id, mut request) => {
                            if request["command"] == "search-catalog" {
                                if let Ok(mut catalog) = catalog_state.lock() {
                                    catalog["state"] = "loading".into();
                                    catalog["query"] = request["query"].clone();
                                    catalog["loader"] = request["loader"].clone();
                                    catalog["category"] = request["category"].clone();
                                    catalog["gameVersion"] = request["gameVersion"].clone();
                                    catalog["sort"] = request["sort"].clone();
                                    catalog["page"] = request["page"].clone();
                                    catalog["limit"] = request["limit"].clone();
                                    catalog["message"] = serde_json::Value::Null;
                                }
                            } else if request["command"] == "load-catalog-project" {
                                if let Ok(mut catalog) = catalog_state.lock() {
                                    catalog["detailState"] = "loading".into();
                                    catalog["detailError"] = serde_json::Value::Null;
                                }
                            } else if request["command"] == "preview-modpack" {
                                if let Ok(mut catalog) = catalog_state.lock() {
                                    catalog["packPreviewState"] = "loading".into();
                                    catalog["packPreviewError"] = serde_json::Value::Null;
                                    catalog["packPreview"] = serde_json::Value::Null;
                                }
                            }
                            if operation == "check-system-update" {
                                if let Ok(mut release) = release_state.lock() {
                                    release["state"] = "checking".into();
                                    release["message"] = "Checking for updates…".into();
                                }
                            }
                            if matches!(
                                request["command"].as_str(),
                                Some("search-catalog" | "load-catalog-project" | "preview-modpack" | "install-mod" | "install-mods" | "update-mod" | "update-schematic" | "update-modpack")
                            ) {
                                request["provider"] = active_provider.clone();
                            }
                            if request["command"] == "stage-system-update" {
                                let wait_for_game =
                                    request["waitForGame"].as_bool().unwrap_or(!arguments.desktop);
                                let wait_pid = if wait_for_game {
                                    shroudforge_loader_config::runtime_status::runtime_pid(
                                        &arguments.root,
                                    )
                                    .unwrap_or(arguments.game_pid)
                                } else {
                                    0
                                };
                                request["waitPid"] = serde_json::json!(wait_pid);
                            }
                            spawn_updater_request(
                                arguments.root.clone(),
                                operation,
                                subject,
                                request_id,
                                request,
                                &updater_request_sender,
                            );
                        }
                        Command::SetNewsRead(ids, read, server, request_id) => change_notice_read_state(
                            ids,
                            read,
                            server,
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::Diagnostics(action, job_id, request_id) => request_diagnostics(
                            action,
                            job_id,
                            request_id,
                            &arguments,
                            &webview,
                            &mut next_refresh,
                        ),
                        Command::UiReady => {
                            ui_ready = true;
                            started_opening = 0;
                            last_snapshot.clear();
                            last_window_state.clear();
                            next_refresh = Instant::now();
                            write_activity(
                                &arguments.root,
                                "modloader-ui",
                                "WebView rendered",
                                "Ready",
                                None,
                                "debug",
                            );
                        }
                        Command::UiLog(event) => {
                            super::record_ui_log::record_ui_log(&arguments.root, &webview, event)
                        }
                        Command::UiError(message) => {
                            shroudforge_logging::capture_diagnostic_error(
                                &arguments.root,
                                shroudforge_logging::DiagnosticCategory::ApplicationErrors,
                                if arguments.desktop {
                                    "desktop"
                                } else if arguments.server {
                                    "server"
                                } else {
                                    "client"
                                },
                                "modloader-ui",
                                "webview_error",
                                "render",
                                None,
                            );
                            write_activity(
                                &arguments.root,
                                "modloader-ui",
                                "WebView JavaScript error",
                                "Failed",
                                Some(&message),
                                "error",
                            )
                        }
                    }
                }
                if Instant::now() >= next_visibility_poll {
                    let window_state =
                        shroudforge_loader_config::config::window_state(&arguments.root);
                    let requested_id = window_state["modloaderUi"]["requestId"]
                        .as_u64()
                        .unwrap_or(0);
                    if requested_id != visibility_request_id {
                        visibility_request_id = requested_id;
                        let was_shown = shown;
                        shown = if arguments.server && !arguments.desktop {
                            false
                        } else {
                            window_state["modloaderUi"]["requestedVisible"]
                                .as_bool()
                                .unwrap_or(shown)
                        };
                        if shown {
                            if !was_shown || window.is_minimized() {
                                opening += 1;
                                let _ = webview.evaluate_script(&format!(
                                    "window.__shroudforgeStartScreen?.begin({opening});"
                                ));
                                next_refresh = Instant::now();
                            }
                            window.set_minimized(false);
                        } else {
                            let _ = webview.evaluate_script("window.__shroudforgeStartScreen?.cover();");
                            cancel_keybind_capture(&capture_owner, None);
                        }
                        window.set_visible(shown);
                        if shown {
                            window.set_focus();
                            shown_at = Instant::now();
                        }
                        let _ = shroudforge_loader_config::config::publish_window_visibility(
                            &arguments.root,
                            "modloaderUi",
                            shown,
                        );
                    }
                    next_visibility_poll = Instant::now() + Duration::from_millis(100);
                }
                if Instant::now() >= next_window_state_refresh {
                    let windows = shroudforge_loader_config::config::window_state(&arguments.root);
                    if ui_ready
                        && let Ok(payload) = serde_json::to_string(&windows)
                        && payload != last_window_state
                        && webview
                            .evaluate_script(&format!("window.__shroudforgeWindowState({payload});"))
                            .is_ok()
                    {
                        last_window_state = payload;
                    }
                    next_window_state_refresh = Instant::now() + Duration::from_millis(250);
                }
                let foreground = foreground_process();
                let game_focused = !arguments.desktop && foreground == arguments.game_pid;
                let own_window_focused = foreground == unsafe { GetCurrentProcessId() };
                let ui_focused = own_window_focused || foreground_is_shroudforge_window();
                let next_topmost =
                    !arguments.desktop && shown && (game_focused || own_window_focused);
                if next_topmost != window_topmost {
                    window.set_always_on_top(next_topmost);
                    window_topmost = next_topmost;
                }
                let focus_settled =
                    foreground != 0 && shown_at.elapsed() >= Duration::from_millis(500);
                if !arguments.desktop && shown && focus_settled && !game_focused && !ui_focused {
                    if window.is_visible() {
                        write_activity(
                            &arguments.root,
                            "Modloader UI",
                            "Hide window",
                            "Focus elsewhere",
                            Some(&format!(
                                "foreground process {foreground}, window \"{}\"",
                                foreground_title()
                            )),
                            "info",
                        );
                    }
                    window.set_visible(false);
                } else if shown && (game_focused || ui_focused) && !window.is_visible() {
                    window.set_visible(true);
                    shown_at = Instant::now();
                }
                let visible = window.is_visible() && !window.is_minimized();
                if ui_ready && visible && started_opening != opening {
                    if webview.evaluate_script(&format!(
                        "window.__shroudforgeStartScreen?.begin({opening});"
                    )).is_ok() {
                        started_opening = opening;
                    }
                }
                if visible != webview_visible {
                    let _ = webview.set_visible(visible);
                    webview_visible = visible;
                    if visible {
                        next_refresh = Instant::now();
                    }
                }

                if Instant::now() >= next_refresh {
                    if Instant::now() >= next_announcement_retry {
                        if !arguments.server && !arguments.vanilla_session {
                            read_missing_updater_announcement::start_refresh(
                                &arguments.root,
                                &read_central_config(&arguments.root),
                                release_announcement.clone(),
                            );
                        }
                        next_announcement_retry = Instant::now() + Duration::from_secs(30);
                    }
                    next_refresh = Instant::now() + if arguments.vanilla_session {
                        Duration::from_secs(86400)
                    } else {
                        Duration::from_millis(module_config.refresh_milliseconds.clamp(250, 10_000))
                    };
                    if visible && !initial_snapshot_running {
                        refresher.request(&active_provider, opening);
                        if !initial_snapshot_requested {
                            initial_snapshot_requested = true;
                            initial_snapshot_running = true;
                        }
                    }
                }
                if let Some(refreshed) = refresher.take() {
                    if initial_snapshot_running {
                        initial_snapshot_running = false;
                    }
                    let next_position =
                        refreshed.central["modules"][window_config_module]["window"]["position"]
                            .clone();
                    if next_position != saved_position {
                        pending_window_geometry_save = None;
                        effective_window_geometry = apply_window_geometry(
                            &window,
                            &next_position,
                            false,
                            window_defaults,
                        );
                        saved_position = next_position;
                    }
                    if let Some(payload) = refreshed.payload {
                        latest_snapshot = payload;
                        latest_snapshot_opening = refreshed.opening;
                        if latest_snapshot_opening != opening {
                            next_refresh = Instant::now();
                        }
                    }
                }
                if ui_ready && visible
                    && !latest_snapshot.is_empty()
                    && (latest_snapshot != last_snapshot || latest_snapshot_opening != last_snapshot_opening)
                    && webview
                        .evaluate_script(&format!("window.__shroudforgeUpdate({latest_snapshot}, {latest_snapshot_opening});"))
                        .is_ok()
                {
                    last_snapshot = latest_snapshot.clone();
                    last_snapshot_opening = latest_snapshot_opening;
                }
            }
            Event::MainEventsCleared => {
                let current_layout_revision = shroudforge_hotkeys::layout_revision();
                if current_layout_revision != keybind_layout_revision {
                    keybind_layout_revision = current_layout_revision;
                    let _ = webview.evaluate_script(
                        "window.dispatchEvent(new Event('shroudforge-keybind-labels-changed'));"
                    );
                }
                let captured = capture_owner.lock().ok().and_then(|mut owner| {
                    let current = owner.as_mut().filter(|current| !current.delivered)?;
                    let hotkey = shroudforge_hotkeys::take_captured_hotkey()?;
                    current.delivered = true;
                    Some(serde_json::json!({
                        "requestId": current.request_id,
                        "value": hotkey.normalized(),
                        "label": hotkey.label(),
                    }))
                });
                if let Some(payload) = captured {
                    if shroudforge_logging::allows(&arguments.root, 'T') {
                        let _ = shroudforge_logging::append(
                            &arguments.root, 'T', "hotkeys", &format!("Shortcut capture completed: {payload}"),
                        );
                    }
                    if let Err(error) = webview.evaluate_script(&format!(
                        "window.dispatchEvent(new CustomEvent('shroudforge-keybind-captured',{{detail:{payload}}}));"
                    )) {
                        cancel_keybind_capture(&capture_owner, None);
                        let _ = shroudforge_logging::append(
                            &arguments.root, 'E', "hotkeys", &error.to_string(),
                        );
                    }
                }
            }
            Event::UserEvent(UiEvent::PageCursor(icon)) => {
                window.set_cursor_icon(icon);
            }
            Event::UserEvent(UiEvent::KeybindLabels(bindings)) => {
                let labels: std::collections::BTreeMap<_, _> = bindings
                    .into_iter()
                    .filter_map(|value| {
                        shroudforge_hotkeys::parse_hotkey(&value)
                            .ok()
                            .flatten()
                            .map(|hotkey| (value, hotkey.label()))
                    })
                    .collect();
                let payload = serde_json::json!({ "labels": labels });
                let _ = webview.evaluate_script(&format!(
                    "window.dispatchEvent(new CustomEvent('shroudforge-keybind-labels',{{detail:{payload}}}));"
                ));
            }
            Event::UserEvent(UiEvent::KeybindCaptureFailed(request_id, error)) => {
                let payload = serde_json::json!({ "requestId": request_id, "error": error });
                let _ = webview.evaluate_script(&format!(
                    "window.dispatchEvent(new CustomEvent('shroudforge-keybind-captured',{{detail:{payload}}}));"
                ));
                report_command_result(
                    &arguments.root,
                    &webview,
                    &request_id,
                    "Hotkeys",
                    "Capture hotkey",
                    Err(error),
                    "hotkeys.unsupported",
                    None,
                    false,
                );
            }
            Event::UserEvent(UiEvent::RemoteCommandResult(
                request_id,
                action,
                result,
                success_message,
                restore_settings,
            )) => {
                report_command_result(
                    &arguments.root,
                    &webview,
                    &request_id,
                    "Server Modloader",
                    &action,
                    result,
                    success_message,
                    None,
                    restore_settings,
                );
                next_refresh = Instant::now();
            }
            Event::UserEvent(UiEvent::RemoteAdminLoginResult(request_id, result)) => {
                let (result, group_name) = match result {
                    Ok(group_name) => (Ok(()), Some(group_name)),
                    Err(error) => (Err(error), None),
                };
                report_command_result_with_group_name(
                    &arguments.root,
                    &webview,
                    &request_id,
                    "Server Modloader",
                    "Sign in to server Modloader",
                    result,
                    "settings.saved",
                    None,
                    false,
                    group_name.as_deref(),
                );
                next_refresh = Instant::now();
            }
            Event::UserEvent(UiEvent::RemoteModResponse(request_id, action, response)) => {
                if response["mods"].is_array()
                    || response["mod"].is_object()
                    || response["serverView"].is_object()
                    || response["serverRights"].is_object()
                {
                    if let Ok(payload) = serde_json::to_string(&response) {
                        let _ = webview.evaluate_script(&format!(
                            "window.dispatchEvent(new CustomEvent('shroudforge-remote-mod-data',{{detail:{payload}}}));"
                        ));
                    }
                }
                if action == "Assess server hotkey" {
                    let mut assessment = response["assessment"]
                        .as_object()
                        .cloned()
                        .unwrap_or_default();
                    assessment
                        .entry("allowed")
                        .or_insert(serde_json::Value::Bool(false));
                    assessment.insert("requestId".into(), request_id.clone().into());
                    if let Ok(payload) = serde_json::to_string(&assessment) {
                        let _ = webview.evaluate_script(&format!(
                            "window.dispatchEvent(new CustomEvent('shroudforge-hotkey-assessed',{{detail:{payload}}}));"
                        ));
                    }
                }
                let succeeded = response["success"] == true;
                let error = response["message"]
                    .as_str()
                    .unwrap_or("Server Modloader request failed")
                    .to_owned();
                if action == "Assess server hotkey" {
                    if !succeeded {
                        report_command_result(
                            &arguments.root,
                            &webview,
                            &request_id,
                            "Server Hotkeys",
                            &action,
                            Err(error),
                            "settings.saved",
                            None,
                            false,
                        );
                    }
                } else {
                    let revision = response["mod"]["revision"].as_str().map(str::to_owned);
                    let success_message = if matches!(action.as_str(), "Load server mods" | "Load server rights") {
                        "mod.refreshed"
                    } else {
                        "settings.saved"
                    };
                    super::report_command_result::report_command_result_with_revision(
                        &arguments.root,
                        &webview,
                        &request_id,
                        "Server Modloader",
                        &action,
                        if succeeded { Ok(()) } else { Err(error) },
                        success_message,
                        None,
                        false,
                        revision.as_deref(),
                    );
                }
                next_refresh = Instant::now();
            }
            Event::UserEvent(UiEvent::Toggle) => {
                if !arguments.server && !shroudforge_hotkeys::is_capture_active()
                    && (arguments.desktop || arguments.vanilla_session
                        || read_central_config(&arguments.root)["modules"]["modloaderUi"]["enabled"]
                            != false)
                {
                    shown = !shown;
                    if shown {
                        opening += 1;
                        let _ = webview.evaluate_script(&format!(
                            "window.__shroudforgeStartScreen?.begin({opening});"
                        ));
                        window.set_minimized(false);
                    } else {
                        let _ = webview.evaluate_script("window.__shroudforgeStartScreen?.cover();");
                    }
                    window.set_visible(shown);
                    let _ = shroudforge_loader_config::config::publish_window_visibility(
                        &arguments.root,
                        "modloaderUi",
                        shown,
                    );
                    if shown {
                        next_refresh = Instant::now();
                        window.set_focus();
                        shown_at = Instant::now();
                    }
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(false),
                ..
            } => cancel_keybind_capture(&capture_owner, None),
            Event::WindowEvent {
                event: WindowEvent::Moved(_),
                ..
            }
            | Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                if !window.is_maximized() && !window.is_minimized() {
                    pending_window_geometry_save = current_window_geometry(&window)
                        .filter(|geometry| geometry != &effective_window_geometry)
                        .map(|_| Instant::now() + Duration::from_millis(250));
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                cancel_keybind_capture(&capture_owner, None);
                if arguments.desktop {
                    write_activity(
                        &arguments.root,
                        "modloader-ui",
                        "Desktop Modloader close request",
                        "Shutting down",
                        Some("The desktop window received a close request and is exiting."),
                        "info",
                    );
                    let _ = shroudforge_loader_config::config::publish_window_visibility(
                        &arguments.root,
                        "modloaderUi",
                        false,
                    );
                    *control_flow = ControlFlow::Exit;
                } else {
                    shown = false;
                    let _ = webview.evaluate_script("window.__shroudforgeStartScreen?.cover();");
                    window.set_visible(false);
                    let _ = shroudforge_loader_config::config::publish_window_visibility(
                        &arguments.root,
                        "modloaderUi",
                        shown,
                    );
                }
            }
            Event::LoopDestroyed => {
                cancel_keybind_capture(&capture_owner, None);
                if !main_menu_preload_event.is_null() {
                    unsafe { CloseHandle(main_menu_preload_event) };
                    main_menu_preload_event = std::ptr::null_mut();
                }
                if !arguments.desktop {
                    let pid = unsafe { GetCurrentProcessId() };
                    let _ = shroudforge_loader_config::config::clear_modloader_client_pid(
                        &arguments.root,
                        pid,
                    );
                }
                if current_window_geometry(&window)
                    .is_some_and(|geometry| geometry != effective_window_geometry)
                {
                    let _ = save_window_geometry(
                        &arguments.root,
                        window_config_module,
                        &window,
                    );
                }
            }
            _ => {}
        }
    });
}
