use crate::validate_update_paths::{mod_relative_path, validate_release_path};
use std::{fs, path::Path};

pub(crate) fn managed_paths(source: &Path) -> Result<Vec<String>, String> {
    let bytes = fs::read(source.join("shroudforge/version.json")).map_err(|e| e.to_string())?;
    let release: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let entries = release["managedPaths"]
        .as_array()
        .ok_or("release has no managedPaths")?;
    let mut paths = Vec::new();
    for entry in entries {
        let relative = entry.as_str().ok_or("invalid managed path")?;
        let path = validate_release_path(relative)?;
        // New releases list files, never whole mod/config directories.
        if !source.join(path).is_file() {
            return Err(format!("managed path is not a file: {relative}"));
        }
        paths.push(relative.to_owned());
    }
    paths.sort();
    paths.dedup();
    if !paths.iter().any(|p| p == "shroudforge/version.json") {
        return Err("release must manage shroudforge/version.json".into());
    }
    Ok(paths)
}

pub(crate) fn obsolete_managed_paths(
    target: &Path,
    current: &[String],
) -> Result<Vec<String>, String> {
    let version_path = target.join("shroudforge/version.json");
    if !version_path.is_file() {
        return Ok(Vec::new());
    }
    let release: serde_json::Value =
        serde_json::from_slice(&fs::read(&version_path).map_err(|error| error.to_string())?)
            .map_err(|error| format!("installed version manifest is invalid: {error}"))?;
    let entries = release["managedPaths"]
        .as_array()
        .ok_or("installed version has no managedPaths")?;
    let mut obsolete = Vec::new();
    for entry in entries {
        let Some(relative) = entry.as_str() else {
            return Err("installed version has an invalid managed path".into());
        };
        let mod_relative = mod_relative_path(relative);
        let obsolete_mod = mod_relative.is_some();
        let obsolete_updater = relative.eq_ignore_ascii_case("shroudforge/shroudforge-updater.exe");
        // Legacy DLL cleanup belongs to the existing after-install job, which
        // verifies the previous release digest before touching a root DLL.
        if (!obsolete_mod && !obsolete_updater)
            || current
                .iter()
                .any(|path| path.eq_ignore_ascii_case(relative))
        {
            continue;
        }
        if obsolete_mod {
            let mod_relative = mod_relative.unwrap_or_default();
            let path = Path::new(mod_relative);
            if mod_relative.is_empty()
                || relative.contains('\\')
                || relative.contains(':')
                || !path
                    .components()
                    .all(|part| matches!(part, std::path::Component::Normal(_)))
            {
                return Err(format!("unsafe installed managed path: {relative}"));
            }
        }
        obsolete.push(relative.to_owned());
    }
    obsolete.sort();
    obsolete.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    Ok(obsolete)
}

pub(crate) fn recorded_digest<'a>(
    manifest: &'a serde_json::Value,
    relative: &str,
) -> Option<&'a str> {
    let digest = manifest["files"]
        .as_object()?
        .iter()
        .find(|(path, _)| path.eq_ignore_ascii_case(relative))?
        .1
        .as_str()?;
    (digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(digest)
}

pub(crate) fn file_matches_digest(path: &Path, expected: &str) -> std::io::Result<bool> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path)?;
    let mut digest = Sha256::new();
    std::io::copy(&mut file, &mut digest)?;
    Ok(expected.eq_ignore_ascii_case(&format!("{:x}", digest.finalize())))
}
