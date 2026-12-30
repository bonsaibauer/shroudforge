//! Profile lifecycle joins the existing config, catalog and recycle-bin owners.
use std::path::Path;

pub fn recover_client_profile_saves(root: &Path) -> Result<(), String> {
    if !shroudforge_loader_config::client_profile_saves::journal(root).exists() { return Ok(()); }
    if crate::installation::game_running(root)? { return Err("Close Enshrouded before recovering the interrupted profile switch".into()); }
    shroudforge_loader_config::client_profile_saves::recover(root)
}

pub fn change_client_profile(
    root: &Path,
    action: &str,
    id: &str,
    name: &str,
) -> Result<(), String> {
    recover_client_profile_saves(root)?;
    if !shroudforge_loader_config::desktop::managed_client(root) {
        return Err("Update the client runtime before managing client profiles".into());
    }
    shroudforge_loader_config::client_profiles::change(root, action, id, name, |entry, source, copy_from| {
        let profile = entry["id"].as_str().ok_or("Missing client profile ID")?;
        match action {
            "copy" => crate::mod_installation::catalog::copy_profile_catalog_from(
                root, copy_from.ok_or("Missing source client profile")?, profile,
            ),
            "delete" => {
                let metadata = serde_json::json!({"profile":entry,
                    "catalog":crate::mod_installation::catalog::read_profile_catalog(root, profile)});
                shroudforge_loader_config::config::write_json(
                    &source.join("profile.json"),
                    &metadata,
                )?;
                let nonce = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|error| error.to_string())?
                    .as_nanos();
                crate::recycle_bin::preserve_directory(
                    root,
                    source,
                    &format!("client-profile-{profile}-{nonce}"),
                    "Removed client profile",
                )?;
                Ok(())
            }
            _ => Ok(()),
        }
    })?;
    if action == "delete" {
        crate::mod_installation::catalog::forget_profile_catalog(root, id)?;
    }
    Ok(())
}
