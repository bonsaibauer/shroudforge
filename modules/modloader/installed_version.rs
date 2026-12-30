use std::fs;
use std::path::Path;

/// Product version supplied by packaging, or this Modloader package's version.
pub fn release_version() -> &'static str {
    option_env!("SHROUDFORGE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Read the installed ShroudForge release version from its managed manifest.
pub(crate) fn read_installed_version(root: &Path) -> Option<String> {
    fs::read(shroudforge_loader_config::paths::version_file(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value["version"].as_str().map(str::trim).map(str::to_owned))
        .filter(|version| !version.is_empty())
}

/// Read the installed release, falling back to this build's release version
/// when no managed version manifest is available.
pub fn installed_version(root: &Path) -> String {
    read_installed_version(root).unwrap_or_else(|| release_version().into())
}
