use crate::*;
pub fn request_staged_install(root: &std::path::Path, pid: u32) -> Result<(), String> {
    if !crate::update_check::updates_enabled(root) {
        return Err(crate::UPDATE_MODULE_DISABLED_MESSAGE.into());
    }
    let updates = shroudforge_loader_config::paths::updates_dir(root);
    let staged = updates.join("pending");
    let release: serde_json::Value = serde_json::from_slice(
        &std::fs::read(staged.join("shroudforge/version.json"))
            .map_err(|error| format!("pending update manifest is unavailable: {error}"))?,
    )
    .map_err(|error| format!("pending update manifest is invalid: {error}"))?;
    let ready: serde_json::Value = serde_json::from_slice(
        &std::fs::read(updates.join("pending.ready"))
            .map_err(|error| format!("pending update receipt is unavailable: {error}"))?,
    )
    .map_err(|error| format!("pending update receipt is invalid: {error}"))?;
    let version = ready["version"]
        .as_str()
        .ok_or("pending update receipt has no version")?;
    crate::system_stage::verify_manifest_target(&release, version)?;
    let id = format!("system:{version}");
    enqueue_update_item(
        root,
        serde_json::json!({
            "id": id,
            "kind": "system",
            "operation": "install-staged",
            "title": format!("Install staged ShroudForge {version}"),
            "version": version,
            "state": "queued",
            "selected": true,
            "message": "Verified package is ready for installation",
            "payload": {"version":version,"waitPid":pid,
                "migrateLegacy":crate::legacy_migration_required(root)}
        }),
    )?;
    start_update_queue(root, &[id], true, false)
}

pub fn check_update_cancelled(root: &std::path::Path) -> Result<(), String> {
    scheduled::check_update_cancelled(root)
}

pub fn enqueue_system_update(
    root: &std::path::Path,
    mut release: serde_json::Value,
) -> Result<(), String> {
    let version = release["version"]
        .as_str()
        .ok_or("release has no version")?
        .to_owned();
    let checksum = release["checksum"]
        .as_str()
        .ok_or("release has no SHA-256 checksum")?;
    if release["downloadUrl"]
        .as_str()
        .is_none_or(|url| !url.starts_with("https://"))
        || checksum.len() != 64
        || !checksum.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("release download URL or SHA-256 checksum is invalid".into());
    }
    crate::parse_release_tag(&version)?;
    if release["remoteServer"] != true && crate::legacy_migration_required(root) {
        release["migrateLegacy"] = true.into();
    }
    enqueue_update_item(
        root,
        serde_json::json!({"id":format!("system:{version}"),"kind":"system","title":format!("ShroudForge {version}"),"version":version,"prerelease":release["prerelease"].as_bool().unwrap_or(false),"state":"queued","selected":true,"releaseUrl":release["releaseUrl"],"payload":release}),
    )
    .map(|_| ())
}

pub fn request_system_update(
    root: &std::path::Path,
    release: serde_json::Value,
    wait_for_game: bool,
    show_window: bool,
) -> Result<(), String> {
    let version = release["version"]
        .as_str()
        .ok_or("release has no version")?
        .to_owned();
    enqueue_system_update(root, release)?;
    start_update_queue(
        root,
        &[format!("system:{version}")],
        wait_for_game,
        show_window,
    )
}

pub fn cancel_system_update(root: &std::path::Path) -> Result<(), String> {
    crate::cancel_update_queue(root)
}
