use serde_json::{Value, json};
use shroudforge_release_feed::DesktopInstaller;
use std::path::Path;

#[cfg(windows)]
fn write_handoff(root: &Path) -> Result<(), String> {
    let root = std::fs::canonicalize(root).map_err(|error| error.to_string())?;
    if !is_migratable_legacy_installation(&root) {
        return Err("This folder is not a supported legacy ShroudForge installation".into());
    }
    let app_data = migration_app_data_dir()?;
    std::fs::create_dir_all(&app_data).map_err(|error| error.to_string())?;
    let handoff_path = app_data.join("migration-handoff.json");
    let mut roots = read_handoff_roots(&handoff_path)?;
    let root_string = root
        .to_str()
        .ok_or("The selected installation path cannot be represented in the handoff")?;
    if !roots.iter().any(|entry| {
        entry
            .as_str()
            .is_some_and(|entry| entry.eq_ignore_ascii_case(root_string))
    }) {
        roots.push(root_string.into());
    }
    if roots.len() > 32 {
        return Err("Too many installations are queued for desktop migration".into());
    }
    let value = serde_json::json!({"schemaVersion":1,"roots":roots});
    let bytes = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
    if bytes.len() > 64 * 1024 {
        return Err("Migration handoff exceeds the supported size".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(&app_data).map_err(|error| error.to_string())?;
    use std::io::Write;
    temp.write_all(&bytes).map_err(|error| error.to_string())?;
    temp.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    temp.persist(&handoff_path)
        .map_err(|error| error.error.to_string())?;
    Ok(())
}

#[cfg(windows)]
fn migration_app_data_dir() -> Result<std::path::PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("Windows local application data folder is unavailable")?;
    Ok(base.join("com.shroudforge.modloader"))
}

pub(crate) fn is_migratable_legacy_installation(root: &Path) -> bool {
    if !shroudforge_loader_config::paths::is_game_root(root) {
        return false;
    }
    let Ok(bytes) = std::fs::read(shroudforge_loader_config::paths::version_file(root)) else {
        return false;
    };
    let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    if manifest
        .as_object()
        .is_none_or(|manifest| manifest.contains_key("package"))
    {
        return false;
    }
    let Some(version) = manifest["version"].as_str() else {
        return false;
    };
    let Ok(version) = semver::Version::parse(version.trim_start_matches('v')) else {
        return false;
    };
    let current_version = option_env!("SHROUDFORGE_DESKTOP_VERSION").unwrap_or("1.8.6");
    let Ok(current) = semver::Version::parse(current_version) else {
        return false;
    };
    if version > current {
        return false;
    }
    let Some(paths) = manifest["managedPaths"].as_array() else {
        return false;
    };
    let owns_program_file = [
        "dbghelp.dll",
        "winmm.dll",
        "dinput8.dll",
        "shroudforge/shroudforge.exe",
        "shroudforge/shroudforge-updater.exe",
        "shroudforge/shroudforge-runtime.dll",
        "shroudforge/kfc-runtime.dll",
    ]
    .into_iter()
    .any(|relative| {
        paths.iter().any(|path| {
            path.as_str()
                .is_some_and(|path| path.eq_ignore_ascii_case(relative))
        }) && root.join(relative).is_file()
    });
    owns_program_file
        && paths.iter().any(|path| {
            path.as_str()
                .is_some_and(|path| path.eq_ignore_ascii_case("shroudforge/version.json"))
        })
}

#[test]
fn bridge_accepts_185_and_earlier_managed_path_manifests() {
    for version in ["1.8.5", "1.8.0", "1.7.9"] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(root.join("enshrouded.exe"), []).unwrap();
        for path in [
            "dbghelp.dll",
            "shroudforge/shroudforge.exe",
            "shroudforge/shroudforge-updater.exe",
        ] {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, []).unwrap();
        }
        let manifest = serde_json::json!({
            "version":version,
            "managedPaths":[
                "dbghelp.dll",
                "shroudforge/shroudforge.exe",
                "shroudforge/shroudforge-updater.exe",
                "shroudforge/version.json"
            ]
        });
        std::fs::write(
            root.join("shroudforge/version.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(is_migratable_legacy_installation(root), "{version}");
    }
}

#[test]
fn bridge_rejects_unproven_or_already_managed_installations() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("enshrouded.exe"), []).unwrap();
    std::fs::create_dir_all(root.join("shroudforge")).unwrap();
    std::fs::write(
        root.join("shroudforge/version.json"),
        br#"{"version":"1.8.5","managedPaths":["shroudforge/version.json"]}"#,
    )
    .unwrap();
    assert!(!is_migratable_legacy_installation(root));

    std::fs::write(root.join("dbghelp.dll"), []).unwrap();
    std::fs::write(
        root.join("shroudforge/version.json"),
        br#"{"version":"1.8.5","package":"client","managedPaths":["dbghelp.dll","shroudforge/version.json"]}"#,
    )
    .unwrap();
    assert!(!is_migratable_legacy_installation(root));
}

#[test]
fn handoff_reader_accepts_versioned_absolute_roots() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Enshrouded");
    let handoff_path = temp.path().join("migration-handoff.json");
    let handoff = serde_json::json!({"schemaVersion":1,"roots":[root]});
    std::fs::write(&handoff_path, serde_json::to_vec(&handoff).unwrap()).unwrap();

    let roots = read_handoff_roots(&handoff_path).unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].as_str(), Some(root.to_str().unwrap()));
}

#[test]
fn handoff_reader_rejects_unsupported_or_oversized_handoffs() {
    let temp = tempfile::tempdir().unwrap();
    let handoff_path = temp.path().join("migration-handoff.json");
    for handoff in [
        serde_json::json!({"schemaVersion":2,"roots":[temp.path()]}),
        serde_json::json!({"schemaVersion":1,"roots":["relative/game/path"]}),
        serde_json::json!({
            "schemaVersion":1,
            "roots":(0..=32).map(|index| temp.path().join(index.to_string())).collect::<Vec<_>>()
        }),
    ] {
        std::fs::write(&handoff_path, serde_json::to_vec(&handoff).unwrap()).unwrap();
        assert!(read_handoff_roots(&handoff_path).is_err());
    }
    std::fs::write(&handoff_path, vec![b' '; 64 * 1024 + 1]).unwrap();
    assert!(read_handoff_roots(&handoff_path).is_err());
}

#[cfg(any(windows, test))]
fn read_handoff_roots(path: &Path) -> Result<Vec<serde_json::Value>, String> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    if metadata.len() > 64 * 1024 {
        return Err("Migration handoff exceeds the supported size".into());
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    if bytes.len() > 64 * 1024 {
        return Err("Migration handoff exceeds the supported size".into());
    }
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Migration handoff is invalid: {error}"))?;
    if value["schemaVersion"] != 1 {
        return Err("Migration handoff has an unsupported schema".into());
    }
    let roots = value["roots"]
        .as_array()
        .cloned()
        .ok_or_else(|| "Migration handoff has no root list".to_owned())?;
    if roots.len() > 32
        || roots.iter().any(|root| {
            root.as_str()
                .is_none_or(|root| !Path::new(root).is_absolute())
        })
    {
        return Err("Migration handoff contains invalid installation paths".into());
    }
    Ok(roots)
}

#[cfg(windows)]
fn open_target(target: &std::ffi::OsStr) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;

    let operation = std::ffi::OsStr::new("open")
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let target = target.encode_wide().chain(Some(0)).collect::<Vec<_>>();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    } as isize;
    if result <= 32 {
        return Err(format!(
            "Windows could not open the target (ShellExecuteW returned {result})"
        ));
    }
    Ok(())
}

pub(crate) fn save_desktop_installers(
    root: &Path,
    installers: &[DesktopInstaller],
) -> Result<(), String> {
    let updates = shroudforge_loader_config::paths::updates_dir(root);
    let path = shroudforge_release_feed::desktop_installer_cache(&updates);
    shroudforge_loader_config::config::write_json(&path, &json!(installers))
}

pub(crate) fn queue_desktop_installer(root: &Path, request: &Value) -> Result<Value, String> {
    if !cfg!(windows) || !crate::update_check::updates_enabled(root) {
        return Err("Desktop installer updates are unavailable".into());
    }
    if crate::installed_release(root).version != "1.8.6" || !is_migratable_legacy_installation(root)
    {
        return Err("This folder is not a supported ShroudForge 1.8.6 installation".into());
    }
    let config = shroudforge_loader_config::config::read_loader(root)?;
    let name = request["id"].as_str().ok_or("Select a desktop installer")?;
    let updates = shroudforge_loader_config::paths::updates_dir(root);
    let prereleases = config["modules"]["updates"]["system"]["includePrereleases"] == true;
    let installer = shroudforge_release_feed::read_desktop_installers(&updates, prereleases)
        .into_iter()
        .find(|installer| installer.name == name)
        .ok_or("The selected desktop installer is no longer available. Check for updates again.")?;
    let start = request["start"] == true;
    if start && !installer.can_install() {
        return Err("This installer can only be downloaded on this computer".into());
    }
    let id = "installer:desktop-transition:1.9.0";
    if !crate::enqueue_update_item(
        root,
        json!({
            "id": id, "kind": "installer",
            "operation": if start { "desktop-install" } else { "desktop-download" },
            "title": "ShroudForge Desktop",
            "version": installer.version,
            "prerelease": installer.prerelease,
            "state": "queued", "selected": true,
            "payload": { "versionId": installer.name, "desktopInstaller": installer },
        }),
    )? {
        return Err(
            "A desktop installer is already queued. Remove it before changing your selection."
                .into(),
        );
    }
    Ok(json!({"queued":true,"id":id,"successMessage":"updates.queue.added"}))
}

#[cfg(windows)]
pub(crate) struct PreparedInstaller {
    path: std::path::PathBuf,
    file: Option<tempfile::NamedTempFile>,
    start: bool,
}

#[cfg(windows)]
impl PreparedInstaller {
    pub(crate) fn prepare(root: &Path, item: &Value) -> Result<Self, String> {
        let installer: DesktopInstaller =
            serde_json::from_value(item["payload"]["desktopInstaller"].clone())
                .map_err(|error| error.to_string())?;
        let start = item["operation"] == "desktop-install";
        if start && !installer.can_install() {
            return Err("This installer cannot run on this computer".into());
        }
        let url = installer.download_url(shroudforge_release_feed::SHROUDFORGE_PROJECT_ID)?;
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .user_agent("ShroudForge desktop migration")
            .build()
            .map_err(|error| error.to_string())?;
        let checksum = shroudforge_release_feed::fetch_checksum(&client, &format!("{url}.sha256"))?;
        let folder = download_folder()?;
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let file = tempfile::NamedTempFile::new_in(&folder).map_err(|error| error.to_string())?;
        crate::system_stage::download_verified(
            root,
            &installer.version,
            &url,
            &checksum,
            file.path(),
        )?;
        let path = folder.join(&installer.name);
        Ok(Self {
            path,
            file: Some(file),
            start,
        })
    }

    pub(crate) fn install(&mut self, root: &Path) -> Result<String, String> {
        self.file
            .take()
            .ok_or("The desktop installer was already processed")?
            .persist(&self.path)
            .map_err(|error| error.error.to_string())?;
        if self.start {
            write_handoff(root)?;
            open_target(self.path.as_os_str())?;
        }
        Ok(self.path.to_string_lossy().into_owned())
    }
}

#[cfg(windows)]
fn download_folder() -> Result<std::path::PathBuf, String> {
    Ok(migration_app_data_dir()?.join("downloads"))
}

pub(crate) fn reveal_desktop_download() -> Result<Value, String> {
    #[cfg(windows)]
    {
        let folder = download_folder()?;
        if !folder.is_dir() {
            return Err("The installer download folder does not exist yet".into());
        }
        open_target(folder.as_os_str())?;
        Ok(json!({"opened":true}))
    }
    #[cfg(not(windows))]
    Err("Desktop installer downloads are unavailable".into())
}
