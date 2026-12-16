use serde_json::Value;
use shroudforge_debug_console::DesktopConsole;
use shroudforge_loader_config::config;
use std::borrow::Cow;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::utils::assets::{AssetKey, AssetsIter, CspHash};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub struct ToolAssets {
    base: Box<dyn tauri::Assets<tauri::Wry>>,
    console: String,
    editor: String,
}

impl ToolAssets {
    pub fn new(base: Box<dyn tauri::Assets<tauri::Wry>>) -> Self {
        let console = shroudforge_debug_console::render_console_document()
            .replace("window.ipc.postMessage", "window.__shroudforgeToolPost");
        let editor = shroudforge_world_editor_ui::render_editor_document().replace(
            "const bridge=window.ipc;",
            "const bridge={postMessage:window.__shroudforgeToolPost};",
        );
        Self {
            base,
            console: with_bridge(console, "__shroudforgeUpdate", 1000),
            editor: with_bridge(editor, "__worldEditorUpdate", 350),
        }
    }
}

fn with_bridge(document: String, snapshot_handler: &str, interval_ms: u32) -> String {
    // Both tools use the same Tauri commands. Their HTML and rendering remain
    // owned by their original modules.
    let bridge = format!(
        r#"
        <script>
        window.__shroudforgeToolPost = body => window.__TAURI__.core.invoke('tool_command', {{ body }})
          .catch(error => {{
            if (window.__worldEditorNotice) window.__worldEditorNotice(String(error), 'warn');
            else console.error(error);
          }});
        let toolRefreshing = false;
        async function refreshTool() {{
          if (toolRefreshing || document.hidden) return;
          toolRefreshing = true;
          try {{
            const snapshot = await window.__TAURI__.core.invoke('tool_snapshot');
            window.{snapshot_handler}?.(snapshot);
          }} catch (error) {{ console.error(error); }}
          finally {{ toolRefreshing = false; }}
        }}
        window.addEventListener('DOMContentLoaded', refreshTool);
        setInterval(refreshTool, {interval_ms});
        </script></head>"#
    );
    document.replacen("</head>", &bridge, 1)
}

impl tauri::Assets<tauri::Wry> for ToolAssets {
    fn setup(&self, app: &tauri::App<tauri::Wry>) {
        self.base.setup(app);
    }

    fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
        match key.as_ref().trim_start_matches('/') {
            "debugConsole.html" => Some(Cow::Borrowed(self.console.as_bytes())),
            "worldEditor.html" => Some(Cow::Borrowed(self.editor.as_bytes())),
            _ => self.base.get(key),
        }
    }

    fn iter(&self) -> Box<AssetsIter<'_>> {
        Box::new(self.base.iter().chain([
            (
                Cow::Borrowed("/debugConsole.html"),
                Cow::Borrowed(self.console.as_bytes()),
            ),
            (
                Cow::Borrowed("/worldEditor.html"),
                Cow::Borrowed(self.editor.as_bytes()),
            ),
        ]))
    }

    fn csp_hashes(&self, path: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        self.base.csp_hashes(path)
    }
}

struct Tool {
    root: PathBuf,
    kind: &'static str,
    console: DesktopConsole,
}

#[derive(Default)]
pub struct Tools(Mutex<HashMap<String, Tool>>);

pub fn show(
    app: &AppHandle,
    root: &Path,
    id: &str,
    module: &str,
    visible: bool,
) -> Result<(), String> {
    let (kind, title, size) = match module {
        "debugConsole" => ("debugConsole", "ShroudForge Debug Console", (1000., 520.)),
        "worldEditor" => ("worldEditor", "ShroudForge World Editor", (1180., 230.)),
        _ => return Err("Unknown desktop tool".into()),
    };
    let label = format!("{kind}-{id}");
    if let Some(window) = app.get_webview_window(&label) {
        if visible {
            window.show().map_err(|error| error.to_string())?;
            return window.set_focus().map_err(|error| error.to_string());
        }
        return window.close().map_err(|error| error.to_string());
    }
    if !visible {
        return Ok(());
    }
    let tools = app.state::<Tools>();
    tools.0.lock().map_err(|error| error.to_string())?.insert(
        label.clone(),
        Tool {
            root: root.to_owned(),
            kind,
            console: DesktopConsole::default(),
        },
    );
    let result =
        WebviewWindowBuilder::new(app, &label, WebviewUrl::App(format!("{kind}.html").into()))
            .title(title)
            .inner_size(size.0, size.1)
            .decorations(false)
            .build();
    let window = match result {
        Ok(window) => window,
        Err(error) => {
            tools
                .0
                .lock()
                .map_err(|error| error.to_string())?
                .remove(&label);
            return Err(error.to_string());
        }
    };
    let handle = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed)
            && let Ok(mut tools) = handle.state::<Tools>().0.lock()
        {
            if let Some(tool) = tools.remove(&label) {
                let _ = config::publish_window_visibility(&tool.root, tool.kind, false);
            }
        }
    });
    config::publish_window_visibility(root, kind, true)
}

#[tauri::command]
pub fn tool_snapshot(window: WebviewWindow, tools: State<'_, Tools>) -> Result<Value, String> {
    let mut tools = tools.0.lock().map_err(|error| error.to_string())?;
    let tool = tools
        .get_mut(window.label())
        .ok_or("Unknown desktop tool")?;
    match tool.kind {
        "debugConsole" => tool.console.snapshot(&tool.root),
        "worldEditor" => shroudforge_world_editor_ui::desktop_snapshot(&tool.root),
        _ => Err("Unknown desktop tool".into()),
    }
}

#[tauri::command]
pub fn tool_command(
    window: WebviewWindow,
    tools: State<'_, Tools>,
    body: String,
) -> Result<(), String> {
    if body.len() > 262_144 {
        return Err("Desktop tool command too large".into());
    }
    let (root, kind) = {
        let tools = tools.0.lock().map_err(|error| error.to_string())?;
        let tool = tools.get(window.label()).ok_or("Unknown desktop tool")?;
        (tool.root.clone(), tool.kind)
    };
    let parsed = serde_json::from_str::<Value>(&body).ok();
    let action = parsed
        .as_ref()
        .and_then(|value| value["kind"].as_str())
        .unwrap_or(&body);
    match action {
        "hide" => window.close(),
        "minimize" | "minimize-window" => window.minimize(),
        "toggle-maximize-window" if window.is_maximized().unwrap_or(false) => window.unmaximize(),
        "toggle-maximize-window" => window.maximize(),
        "drag" => window.start_dragging(),
        "library-expand" if kind == "worldEditor" => {
            let message = parsed.as_ref().ok_or("Missing editor layout")?;
            let height = if message["expanded"] == true {
                message["height"].as_u64().unwrap_or(230).clamp(230, 720) as f64
            } else {
                230.
            };
            let size = window.inner_size().map_err(|error| error.to_string())?;
            let scale = window.scale_factor().map_err(|error| error.to_string())?;
            window.set_size(tauri::LogicalSize::new(
                f64::from(size.width) / scale,
                height,
            ))
        }
        "open-mod-settings" if kind == "worldEditor" => {
            if let Some(main) = window.app_handle().get_webview_window("main") {
                main.show().map_err(|error| error.to_string())?;
                main.set_focus().map_err(|error| error.to_string())?;
                main.eval(
                    "window.dispatchEvent(new Event('shroudforge-open-world-editor-settings'))",
                )
            } else {
                return Err("Modloader window is unavailable".into());
            }
        }
        "action" if kind == "worldEditor" => {
            return shroudforge_world_editor_ui::desktop_action(&root, &body);
        }
        _ if kind == "debugConsole" && parsed.is_some() => {
            return DesktopConsole::save_preferences(&root, &body);
        }
        _ => return Ok(()),
    }
    .map_err(|error| error.to_string())
}

pub fn listen(app: AppHandle) {
    std::thread::spawn(move || {
        let mut active_id = String::new();
        let mut previous = [0; 3];
        loop {
            let state = app.state::<Mutex<super::Registry>>();
            let active = state
                .lock()
                .ok()
                .and_then(|registry| registry.active.clone());
            if let Some((id, session)) = active
                && id.starts_with("client-")
            {
                let Ok(windows) = config::read_state_section(session.root(), "windows") else {
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                };
                let windows = windows.unwrap_or_default();
                let changed = active_id != id;
                let mut next = [0; 3];
                for (index, module) in ["modloaderUi", "debugConsole", "worldEditor"]
                    .into_iter()
                    .enumerate()
                {
                    let state = &windows[module];
                    next[index] = state["requestId"].as_u64().unwrap_or_default();
                    if changed || next[index] == previous[index] || next[index] == 0 {
                        continue;
                    }
                    let visible = state["requestedVisible"] == true;
                    let handle = app.clone();
                    let root = session.root().to_path_buf();
                    let target = id.clone();
                    let _ = app.run_on_main_thread(move || {
                        let same_target = handle
                            .state::<Mutex<super::Registry>>()
                            .lock()
                            .is_ok_and(|registry| {
                                registry
                                    .active
                                    .as_ref()
                                    .is_some_and(|(active, _)| active == &target)
                            });
                        if !same_target {
                            return;
                        }
                        if module == "modloaderUi" {
                            if let Some(main) = handle.get_webview_window("main") {
                                if visible {
                                    let _ = main.show().and_then(|()| main.set_focus());
                                } else {
                                    let _ = main.hide();
                                }
                            }
                        } else {
                            let _ = show(&handle, &root, &target, module, visible);
                        }
                    });
                }
                previous = next;
                active_id = id;
            } else {
                active_id.clear();
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}
