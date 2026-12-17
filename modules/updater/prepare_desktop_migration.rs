use std::path::Path;

const RELEASES_URL: &str = "https://github.com/bonsaibauer/shroudforge/releases";

pub(crate) fn prepare_desktop_migration(root: &Path) -> Result<serde_json::Value, String> {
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
        entry.as_str().is_some_and(|entry| {
            #[cfg(windows)]
            {
                entry.eq_ignore_ascii_case(root_string)
            }
            #[cfg(not(windows))]
            {
                entry == root_string
            }
        })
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
    open_release_page()?;
    Ok(serde_json::json!({"successMessage":"updater.installation.desktopMigrationOpened"}))
}

fn migration_app_data_dir() -> Result<std::path::PathBuf, String> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("Windows local application data folder is unavailable")?;
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|home| home.join(".local/share"))
        })
        .ok_or("Linux local application data folder is unavailable")?;
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|home| home.join("Library/Application Support"))
        .ok_or("macOS application support folder is unavailable")?;
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    return Err("The desktop installer handoff is unsupported on this platform".into());

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    Ok(base.join("com.shroudforge.modloader"))
}

fn is_migratable_legacy_installation(root: &Path) -> bool {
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

fn open_release_page() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;

        let operation = std::ffi::OsStr::new("open")
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>();
        let target = std::ffi::OsStr::new(RELEASES_URL)
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            ) as isize
        };
        if result <= 32 {
            return Err(format!(
                "Windows could not open the ShroudForge release page (ShellExecuteW returned {result})"
            ));
        }
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    let opener = "xdg-open";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        std::process::Command::new(opener)
            .arg(RELEASES_URL)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Could not open the ShroudForge release page: {error}"))
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    Err("Opening the ShroudForge release page is unsupported on this platform".into())
}
