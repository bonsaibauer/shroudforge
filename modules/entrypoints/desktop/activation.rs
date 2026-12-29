//! OS activation opens the same desktop instance on Windows, Linux and macOS.
use std::{path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Manager};
use tauri_plugin_deep_link::DeepLinkExt;

#[derive(Clone)]
pub struct Request {
    pub root: PathBuf,
    pub module: String,
}

#[derive(Default)]
pub struct Activation(pub Mutex<Option<Request>>);

fn parse(url: &tauri::Url) -> Option<Request> {
    if url.scheme() != "shroudforge" || url.host_str() != Some("open") {
        return None;
    }
    let pairs = url.query_pairs().collect::<Vec<_>>();
    if pairs.len() != 2 {
        return None;
    }
    let path = pairs.iter().find(|(key, _)| key == "root")?.1.as_bytes();
    if path.is_empty() || path.len() > 65_536 || path.len() % 2 != 0 {
        return None;
    }
    let bytes = path
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    let root = PathBuf::from(String::from_utf8(bytes).ok()?);
    if !root.is_absolute() || !super::installation::is_game_root(&root) {
        return None;
    }
    let module = pairs.iter().find(|(key, _)| key == "module")?.1.to_string();
    if !matches!(
        module.as_str(),
        "modloaderUi" | "debugConsole" | "worldEditor"
    ) {
        return None;
    }
    Some(Request {
        root: root.canonicalize().ok()?,
        module,
    })
}

pub fn receive(app: &AppHandle, urls: &[tauri::Url]) {
    if let Some(request) = urls.iter().find_map(parse) {
        *app.state::<Activation>()
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(request);
        if let Some(window) = app.get_webview_window("main") {
            let _ =
                window.eval("window.dispatchEvent(new Event('shroudforge-activate-installation'))");
        }
    }
}

pub fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(any(windows, target_os = "linux"))]
    app.deep_link().register_all()?;
    if let Some(urls) = app.deep_link().get_current()? {
        receive(app, &urls);
    }
    let handle = app.clone();
    app.deep_link()
        .on_open_url(move |event| receive(&handle, &event.urls()));
    Ok(())
}
