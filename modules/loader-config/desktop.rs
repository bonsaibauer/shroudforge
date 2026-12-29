//! One OS-registered desktop entrypoint for Explorer, the game and Wine/Proton.
use std::path::Path;

pub fn managed_client(root: &Path) -> bool {
    std::fs::read(crate::paths::version_file(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|manifest| manifest["package"] == "client")
}

/// A native Unix path is retained for requests originating inside Wine.
pub fn register_installation(root: &Path) -> Result<(), String> {
    crate::config::write_json(
        &crate::paths::data_dir(root).join("desktop.json"),
        &serde_json::json!({"schemaVersion":1,"root":root}),
    )
}

pub fn open(root: &Path, module: &str) -> Result<(), String> {
    if !matches!(module, "modloaderUi" | "debugConsole" | "worldEditor") {
        return Err("Unknown desktop window".into());
    }
    let registered = std::fs::read(crate::paths::data_dir(root).join("desktop.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .filter(|value| value["schemaVersion"] == 1)
        .and_then(|value| value["root"].as_str().map(str::to_owned));
    let path = registered.unwrap_or_else(|| root.to_string_lossy().into_owned());
    let encoded = path
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let uri = format!("shroudforge://open?root={encoded}&module={module}");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if crate::paths::running_under_wine() {
            let system =
                std::env::var_os("SystemRoot").ok_or("Windows system folder is unavailable")?;
            std::process::Command::new(
                std::path::PathBuf::from(system).join("system32/winebrowser.exe"),
            )
            .arg(&uri)
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|error| format!("Could not open ShroudForge Desktop on the host: {error}"))?;
        } else {
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            let uri = uri.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
            let result = unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    uri.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1,
                )
            } as isize;
            if result <= 32 {
                return Err(format!(
                    "ShroudForge Desktop could not be opened (Windows error {result}). Open the installed desktop app once to register it."
                ));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut child = std::process::Command::new(opener)
            .arg(uri)
            .spawn()
            .map_err(|error| error.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}
