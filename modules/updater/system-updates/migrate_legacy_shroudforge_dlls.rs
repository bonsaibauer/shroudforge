use serde_json::Value;
use std::{collections::HashSet, fs, path::Path};

const LEGACY_SHROUDFORGE_DLLS: [&str; 5] = [
    "winmm.dll",
    "dbghelp.dll",
    "dinput8.dll",
    "shroudforge/shroudforge-runtime.dll",
    "shroudforge/kfc-runtime.dll",
];

pub(crate) fn migrate_legacy_shroudforge_dlls(root: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if !crate::scheduled::running_game_processes(root)?.is_empty() {
        return Err("DLL cleanup is deferred until the game exits".into());
    }

    let owned_paths = find_legacy_owned_dlls(root)?;
    if owned_paths.is_empty() {
        return Ok(());
    }
    // The installed release is authoritative. Historical ownership never makes
    // a file still managed by the current release disposable.
    let current_paths = crate::read_managed_release_files::managed_paths(root)?;
    let mut existing = Vec::new();
    for relative in LEGACY_SHROUDFORGE_DLLS {
        if !owned_paths.contains(relative)
            || current_paths
                .iter()
                .any(|path| path.eq_ignore_ascii_case(relative))
        {
            continue;
        }
        crate::validate_update_paths::validate_file_path(root, relative)?;
        let path = root.join(relative);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => existing.push(relative.to_owned()),
            Ok(_) => {
                return Err(format!(
                    "legacy ShroudForge DLL path is not a regular file: {relative}"
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("could not inspect {relative}: {error}")),
        }
    }
    if existing.is_empty() {
        return Ok(());
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let backup_id = format!("legacy-shroudforge-dlls-{stamp}-{}", std::process::id());
    crate::recycle_bin::preserve_update_files_with_progress_and_cancel(
        root,
        &backup_id,
        "Removed legacy ShroudForge DLLs",
        &existing,
        Some(root),
        |_, _, _, _, _| crate::check_update_cancelled(root),
    )?;

    for relative in &existing {
        crate::check_update_cancelled(root)?;
        crate::remove_release_files::remove_entry(&root.join(relative))?;
    }
    let _ = shroudforge_logging::append(
        root,
        'I',
        "updater",
        &format!(
            "Removed legacy ShroudForge DLLs: {}. Recoverable copy={}",
            existing.join(", "),
            shroudforge_loader_config::paths::recycle_bin_dir(root)
                .join(backup_id)
                .display()
        ),
    );
    Ok(())
}

fn find_legacy_owned_dlls(root: &Path) -> Result<HashSet<&'static str>, String> {
    let mut owned = HashSet::new();
    let updates = shroudforge_loader_config::config::read_state_section(root, "updates")?
        .unwrap_or(Value::Null);
    let Some(backup_name) = updates["backup"]
        .as_str()
        .and_then(|path| path.rsplit(['\\', '/']).next())
    else {
        return Ok(owned);
    };
    let entries = crate::recycle_bin::list_entries(root)?;
    let system_updates = entries
        .iter()
        .filter(|entry| entry["reason"].as_str() == Some("System update"))
        .collect::<Vec<_>>();
    let Some(current_backup) = system_updates
        .iter()
        .position(|entry| entry["id"].as_str() == Some(backup_name))
    else {
        return Ok(owned);
    };

    // The latest entry contains the manifest replaced by the current release.
    // Keep two earlier entries as well because the 1.8.5 manifest can sit
    // behind an 1.8.6 manifest after a prior cleanup preserved its unhashed
    // dbghelp.dll. The old updater also discarded ownership of root proxies
    // across the 1.8.4 -> 1.8.5 transition without removing those files.
    for entry in system_updates.iter().skip(current_backup).take(3) {
        crate::check_update_cancelled(root)?;
        let Some(id) = entry["id"].as_str() else {
            continue;
        };
        let bytes = match crate::recycle_bin::read_verified_system_update_file(
            root,
            id,
            "shroudforge/version.json",
        ) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => continue,
            Err(error) => {
                let _ = shroudforge_logging::append(
                    root,
                    'W',
                    "updater",
                    &format!(
                        "Could not use system update backup {id} for DLL ownership evidence: {error}"
                    ),
                );
                continue;
            }
        };
        let manifest: Value = match serde_json::from_slice(&bytes) {
            Ok(manifest) => manifest,
            Err(error) => {
                let _ = shroudforge_logging::append(
                    root,
                    'W',
                    "updater",
                    &format!("Saved version manifest in system update {id} is invalid: {error}"),
                );
                continue;
            }
        };
        let Some(paths) = manifest["managedPaths"].as_array() else {
            continue;
        };
        for path in paths.iter().filter_map(Value::as_str) {
            if let Some(path) = LEGACY_SHROUDFORGE_DLLS
                .iter()
                .copied()
                .find(|owned_path| path.eq_ignore_ascii_case(owned_path))
            {
                // ShroudForge 1.8.5 declared dbghelp.dll as managed before
                // release manifests recorded per-file digests. That verified
                // ownership record is sufficient for this retired bootstrap.
                // Keep digest checks for every other legacy DLL because those
                // names may belong to another loader or mod.
                if path.eq_ignore_ascii_case("dbghelp.dll")
                    || matches_previous_release(root, path, &manifest)?
                {
                    owned.insert(path);
                } else {
                    let _ = shroudforge_logging::append(
                        root,
                        'I',
                        "updater",
                        &format!(
                            "Preserving {path}: its current contents do not match a verified ShroudForge release, or no reference is available"
                        ),
                    );
                }
            }
        }
    }
    if owned.is_empty() {
        let _ = shroudforge_logging::append(
            root,
            'I',
            "updater",
            "Legacy ShroudForge DLL migration skipped because no verified prior system update manifest proves ownership",
        );
    }
    Ok(owned)
}

fn matches_previous_release(root: &Path, relative: &str, manifest: &Value) -> Result<bool, String> {
    crate::validate_update_paths::validate_file_path(root, relative)?;
    let Some(expected) = crate::read_managed_release_files::recorded_digest(manifest, relative)
    else {
        // A path or a copy of an installed file cannot establish which loader
        // supplied its current bytes. Older releases without hashes stay intact.
        return Ok(false);
    };
    if !root.join(relative).is_file() {
        return Ok(false);
    }
    crate::read_managed_release_files::file_matches_digest(&root.join(relative), expected)
        .map_err(|error| format!("could not verify legacy DLL {relative}: {error}"))
}
