use crate::install_modpack::TemporaryPath;
use shroudforge_package::modpack::PackMod;
use std::{fs, path::Path};

pub fn import_local_package(root: &Path, kind: &str, bytes: &[u8]) -> Result<String, String> {
    let _profile = shroudforge_loader_config::client_profiles::acquire(root, false)?;
    if bytes.is_empty() || bytes.len() as u64 > crate::mod_package::MAX_MOD_BYTES {
        return Err("The selected package is empty or exceeds 512 MiB".into());
    }
    let mods = shroudforge_loader_config::paths::mods_dir(root);
    fs::create_dir_all(&mods).map_err(|error| error.to_string())?;
    let staging_root = mods.join(".shroudforge-staging");
    fs::create_dir_all(&staging_root).map_err(|error| error.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let stage = TemporaryPath(staging_root.join(format!("local-{stamp}")));
    fs::create_dir(&stage.0).map_err(|error| error.to_string())?;
    let archive_path = stage.0.join("package.zip");
    fs::write(&archive_path, bytes).map_err(|error| error.to_string())?;
    if kind == "modpack" {
        let manifest = crate::read_modpack::read_modpack(
            fs::File::open(&archive_path).map_err(|error| error.to_string())?,
        )?;
        if manifest
            .mods
            .iter()
            .any(|item| !matches!(item, PackMod::Bundled { .. }))
        {
            return Err(
                "Local .sfpack import currently requires every mod to be bundled in the archive"
                    .into(),
            );
        }
    }
    let package_dir = stage.0.join("package");
    fs::create_dir(&package_dir).map_err(|error| error.to_string())?;
    crate::extract_mod_archive::extract_zip(root, &archive_path, &package_dir)?;

    let (id, destination) = match kind {
        "mod" => {
            let manifest = shroudforge_package::config::read_manifest_path(root, &package_dir)?;
            (manifest.id.clone(), mods.join(manifest.id))
        }
        "modpack" => {
            let manifest = shroudforge_package::modpack::parse_manifest(
                &fs::read(package_dir.join("modpack.json")).map_err(|error| error.to_string())?,
            )?;
            if manifest
                .mods
                .iter()
                .any(|item| !matches!(item, PackMod::Bundled { .. }))
            {
                return Err("Local .sfpack import currently requires every mod to be bundled in the archive".into());
            }
            for item in &manifest.mods {
                let PackMod::Bundled { path, .. } = item else {
                    continue;
                };
                let bundled = package_dir.join(path);
                if !bundled.is_dir() {
                    return Err(format!("Bundled mod {} is missing", item.id()));
                }
                if bundled.join("mod.json").is_file() {
                    let mod_manifest =
                        shroudforge_package::config::read_manifest_path(root, &bundled)?;
                    if mod_manifest.id != item.id() {
                        return Err(format!(
                            "Bundled mod {} has a different manifest id",
                            item.id()
                        ));
                    }
                }
            }
            (manifest.id.clone(), mods.join(manifest.id))
        }
        _ => return Err("Unsupported local package type".into()),
    };
    if destination.exists() {
        return Err(format!("A package named {id} is already installed"));
    }
    let install_dir = stage.0.join("install");
    fs::create_dir(&install_dir).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(&package_dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let target = install_dir.join(entry.file_name());
        fs::rename(entry.path(), target).map_err(|error| error.to_string())?;
    }
    fs::rename(&install_dir, &destination).map_err(|error| error.to_string())?;
    Ok(id)
}
