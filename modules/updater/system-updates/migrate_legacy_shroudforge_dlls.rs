use std::{fs, path::Path};

const LEGACY_SHROUDFORGE_DLLS: [&str; 4] = [
    "winmm.dll",
    "dbghelp.dll",
    "shroudforge/shroudforge-runtime.dll",
    "shroudforge/kfc-runtime.dll",
];

pub(crate) fn migrate_legacy_shroudforge_dlls(root: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if !crate::scheduled::running_game_processes(root)?.is_empty() {
        return Err("DLL cleanup is deferred until the game exits".into());
    }

    // Remove known legacy filenames directly, while retaining every DLL still
    // managed by the installed release. Older manifests need no file digests.
    let current_paths = crate::read_managed_release_files::managed_paths(root)?;
    let mut existing = Vec::new();
    for relative in LEGACY_SHROUDFORGE_DLLS {
        if current_paths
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
