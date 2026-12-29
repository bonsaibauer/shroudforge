use crate::*;
pub fn prepare_mod_install_queue_item(
    root: &std::path::Path,
    project_id: &str,
    title: &str,
    provider: serde_json::Value,
    version_id: Option<&str>,
    content_type: &str,
    optional_mods: Option<&[String]>,
) -> Result<serde_json::Value, String> {
    if !crate::update_check::updates_enabled(root) {
        return Err(crate::UPDATE_MODULE_DISABLED_MESSAGE.into());
    }
    if !matches!(content_type, "mod" | "schematic" | "modpack") {
        return Err("unsupported ShroudEdit content type for installation".into());
    }
    if project_id.is_empty()
        || project_id.len() > 128
        || !project_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err("invalid mod project ID".into());
    }
    validate_version_id(version_id)?;
    if version_id.is_some_and(|version_id| {
        crate::mod_installation::catalog::installed_catalog_versions(root)
            .get(project_id)
            .is_some_and(|installed| installed == version_id)
    }) {
        return Err(crate::mod_installation::catalog::already_installed_message(content_type));
    }
    Ok(
        serde_json::json!({"id":format!("{content_type}-install:{project_id}"),"kind":content_type,"operation":"install","title":title,"version":"","state":"queued","selected":true,"payload":{"projectId":project_id,"versionId":version_id,"provider":provider,"contentType":content_type,"optionalMods":optional_mods}}),
    )
}

pub fn request_mod_update(
    root: &std::path::Path,
    project_id: &str,
    mod_id: &str,
    title: &str,
    provider: serde_json::Value,
    version_id: Option<&str>,
) -> Result<(), String> {
    validate_version_id(version_id)?;
    enqueue_mod_update(root, project_id, mod_id, title, provider, version_id).map(|_| ())
}

fn validate_version_id(version_id: Option<&str>) -> Result<(), String> {
    if version_id.is_some_and(|version_id| {
        version_id.is_empty()
            || version_id.len() > 128
            || !version_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    }) {
        return Err("invalid mod version ID".into());
    }
    Ok(())
}

pub fn request_catalog_content_update(
    root: &std::path::Path,
    content_type: &str,
    project_id: &str,
    title: &str,
    provider: serde_json::Value,
    version_id: &str,
) -> Result<(), String> {
    request_catalog_content_update_if_needed(
        root,
        content_type,
        project_id,
        title,
        provider,
        version_id,
    )
    .map(|_| ())
}

pub(crate) fn request_catalog_content_update_if_needed(
    root: &std::path::Path,
    content_type: &str,
    project_id: &str,
    title: &str,
    provider: serde_json::Value,
    version_id: &str,
) -> Result<bool, String> {
    if !crate::update_check::updates_enabled(root) {
        return Err(crate::UPDATE_MODULE_DISABLED_MESSAGE.into());
    }
    if !matches!(content_type, "schematic" | "modpack") {
        return Err("unsupported ShroudEdit content update type".into());
    }
    validate_version_id(Some(project_id))?;
    validate_version_id(Some(version_id))?;
    if crate::mod_installation::catalog::installed_catalog_versions(root)
        .get(project_id)
        .is_some_and(|installed| installed == version_id)
    {
        return Err(crate::mod_installation::catalog::already_installed_message(content_type));
    }
    let section = if content_type == "schematic" {
        "schematics"
    } else {
        "modpacks"
    };
    let config = shroudforge_loader_config::config::read_loader(root)?;
    let update = config["modules"]["updates"][section]["latestUpdates"]
        .as_array()
        .and_then(|updates| {
            updates.iter().find(|update| {
                update["projectId"] == project_id && update["latestVersionId"] == version_id
            })
        })
        .ok_or("The selected content update is no longer available. Check for updates again.")?;
    if crate::mod_installation::catalog::installed_catalog_versions(root)
        .get(project_id)
        .is_none_or(|installed| update["currentVersionId"] != installed.as_str())
    {
        return Err("The installed ShroudEdit version changed. Check for updates again.".into());
    }
    if content_type == "schematic" && update["modified"] == true {
        return Err("The local schematic was modified and cannot be replaced automatically".into());
    }
    if content_type == "modpack" && update["canUpdate"] != true {
        return Err("The modpack update has conflicting or changed pins".into());
    }
    enqueue_update_item(
        root,
        serde_json::json!({
            "id":format!("{content_type}-update:{project_id}"), "kind":content_type,
            "operation":"update", "title":title, "version":update_version_label(update), "state":"queued", "selected":true,
            "payload":{"projectId":project_id,"versionId":version_id,"provider":provider,"contentType":content_type}
        }),
    )
}

pub(crate) fn request_mod_update_if_needed(
    root: &std::path::Path,
    project_id: &str,
    mod_id: &str,
    title: &str,
    provider: serde_json::Value,
    version_id: &str,
) -> Result<bool, String> {
    validate_version_id(Some(version_id))?;
    enqueue_mod_update(root, project_id, mod_id, title, provider, Some(version_id))
}

fn enqueue_mod_update(
    root: &std::path::Path,
    project_id: &str,
    mod_id: &str,
    title: &str,
    provider: serde_json::Value,
    version_id: Option<&str>,
) -> Result<bool, String> {
    if !crate::update_check::updates_enabled(root) {
        return Err(crate::UPDATE_MODULE_DISABLED_MESSAGE.into());
    }
    if project_id.is_empty()
        || project_id.len() > 128
        || !project_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        || mod_id.is_empty()
        || mod_id.len() > 64
        || !mod_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err("invalid mod project or package ID".into());
    }
    let config = shroudforge_loader_config::config::read_loader(root)?;
    let available_update = config["modules"]["updates"]["mods"]["latestUpdates"]
        .as_array()
        .and_then(|updates| {
            updates.iter().find(|update| {
                update["projectId"] == project_id
                    && update["modId"] == mod_id
                    && version_id.is_none_or(|id| update["latestVersionId"] == id)
            })
        });
    let version_id = match version_id {
        Some(version_id) => version_id,
        None => available_update
            .filter(|update| {
                let current = update["currentVersion"].as_str();
                current.is_some_and(|current| {
                    shroudforge_package::package_lookup::find_mod_package(root, mod_id)
                        .and_then(|package| {
                            shroudforge_package::config::read_manifest_path(root, &package).ok()
                        })
                        .is_some_and(|manifest| manifest.version.to_string() == current)
                })
            })
            .and_then(|update| update["latestVersionId"].as_str())
            .ok_or("No current update is available for this mod. Check for updates again.")?,
    };
    if crate::mod_installation::catalog::installed_catalog_versions(root)
        .get(project_id)
        .is_some_and(|installed| installed == version_id)
    {
        return Err(crate::mod_installation::catalog::already_installed_message("mod"));
    }
    let version = available_update
        .map(update_version_label)
        .unwrap_or_default();
    enqueue_update_item(
        root,
        serde_json::json!({"id":format!("mod-update:{project_id}:{mod_id}"),"kind":"mod","operation":"update","title":title,"version":version,"state":"queued","selected":true,"payload":{"projectId":project_id,"modId":mod_id,"versionId":version_id,"provider":provider}}),
    )
}

fn update_version_label(update: &serde_json::Value) -> String {
    let current = update["currentVersion"]
        .as_str()
        .filter(|value| !value.is_empty());
    let latest = update["latestVersion"].as_str().unwrap_or_default();
    match current {
        Some(current) if !latest.is_empty() => format!("{current} → {latest}"),
        _ => latest.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn installed_catalog_version_cannot_be_queued_again() {
        let root = tempfile::tempdir().unwrap();
        shroudforge_loader_config::config::initialize_loader_config(root.path()).unwrap();
        crate::mod_installation::catalog::remember_catalog_pack_install(
            root.path(),
            "example-project",
            &crate::mod_installation::catalog::InstalledCatalogPack {
                pack_id: "example-pack".into(),
                version_id: "version-one".into(),
                version_number: "1.0.0".into(),
                selected_optional_ids: Vec::new(),
                mods: Vec::new(),
            },
        )
        .unwrap();
        let prepare = |version| super::prepare_mod_install_queue_item(
            root.path(),
            "example-project",
            "Example Pack",
            serde_json::json!({}),
            Some(version),
            "modpack",
            None,
        );
        assert_eq!(prepare("version-one").unwrap_err(), "discover.status.alreadyInstalled.modpack");
        assert!(prepare("version-two").is_ok());
    }

    #[test]
    fn update_without_version_requires_an_available_update() {
        let root = tempfile::tempdir().unwrap();
        shroudforge_loader_config::config::initialize_loader_config(root.path()).unwrap();
        let error = super::request_mod_update(
            root.path(),
            "example-project",
            "example-mod",
            "Example Mod",
            serde_json::json!({}),
            None,
        )
        .unwrap_err();
        assert!(error.contains("No current update is available"));
        assert!(
            crate::update_queue_storage::read_update_queue_value(root.path())["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
