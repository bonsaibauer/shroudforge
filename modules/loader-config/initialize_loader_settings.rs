use crate::config::update_loader;
use serde_json::Value;
use std::path::Path;

pub fn initialize_loader_config(root: &Path) -> Result<(), String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("could not resolve game installation root: {error}"))?;
    update_loader(&root, |config| {
        for key in [
            "mods", "state", "logs", "cache", "exports", "updates", "ui", "runtime",
        ] {
            // Named profiles keep a root-relative mods path so the native
            // desktop and the Windows runtime under Wine resolve the same files.
            if key == "mods" && crate::client_profiles::identity(config)["id"] != "default" {
                continue;
            }
            let path = config
                .pointer(&format!("/paths/{key}"))
                .cloned()
                .ok_or_else(|| format!("missing storage path setting: {key}"))?;
            let resolved = match path {
                Value::Null => crate::paths::default_directory(&root, key)
                    .ok_or_else(|| format!("unknown storage path: {key}"))?,
                Value::String(value) => crate::paths::storage_path(&root, &value)
                    .ok_or_else(|| format!("could not resolve storage path: {key}"))?,
                _ => return Err(format!("invalid storage path setting: {key}")),
            };
            // A shared configuration must not persist Wine drive letters for
            // folders inside the installation. Both hosts already resolve these
            // paths through the same canonical paths module.
            config["paths"][key] = Value::String(match resolved.strip_prefix(&root) {
                Ok(relative) if !relative.as_os_str().is_empty() => {
                    relative.to_string_lossy().replace('\\', "/")
                }
                _ => resolved.to_string_lossy().into_owned(),
            });
        }
        Ok(())
    })
}
