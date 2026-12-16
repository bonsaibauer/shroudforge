use std::path::Path;

pub fn set_mod_enabled(root: &Path, id: &str, enabled: bool, revision: &str) -> Result<(), String> {
    // Activation of one copy and deactivation of its siblings are one
    // transaction with respect to other settings and mod activation requests.
    let _lock = shroudforge_loader_config::config::installation_lock(root)?;
    let target = crate::package_lookup::find_mod_package_by_reference(root, id)
        .ok_or("mod package not found")?;
    crate::update_mod_configuration::update_locked(
        root,
        id,
        Some(revision),
        |extension, manifest| {
            let needs_hotkey_validation = enabled
                && !manifest.enabled
                && manifest
                    .settings
                    .iter()
                    .any(|setting| matches!(setting.control, Some(crate::SettingControl::Keybind)));
            if needs_hotkey_validation {
                let config = crate::config::read_loader(root)?;
                crate::validate_hotkey_configuration(
                    root,
                    &config,
                    Some((&manifest.id, &serde_json::json!({}), Some(true))),
                )?;
            }
            extension["enabled"] = enabled.into();
            Ok(())
        },
    )?;
    if enabled {
        let manifest = crate::config::read_manifest_path(root, &target)?;
        let locations = crate::modpack::package_locations(&crate::paths::mods_dir(root))?;
        for location in locations {
            if location.path == target {
                continue;
            }
            let Ok(other) = crate::config::read_manifest_path(root, &location.path) else {
                continue;
            };
            if other.id == manifest.id && other.enabled {
                if let Err(error) = crate::update_mod_configuration::update_locked(
                    root,
                    &location.key(),
                    None,
                    |extension, _| {
                        extension["enabled"] = false.into();
                        Ok(())
                    },
                ) {
                    let _ = crate::update_mod_configuration::update_locked(
                        root,
                        id,
                        None,
                        |extension, _| {
                            extension["enabled"] = false.into();
                            Ok(())
                        },
                    );
                    return Err(format!(
                        "could not disable another copy of mod '{}': {error}",
                        manifest.id
                    ));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn parallel_activation_keeps_exactly_one_copy_enabled() {
    let root = tempfile::tempdir().unwrap();
    let mods = crate::paths::mods_dir(root.path());
    for name in ["first", "second"] {
        let folder = mods.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("mod.json"),
            br#"{"id":"example","name":"Example","version":"1.0.0"}"#,
        )
        .unwrap();
        std::fs::write(
            folder.join("extended.mod.json"),
            br#"{"schemaVersion":1,"enabled":false,"launcher":"SF","targets":["client"]}"#,
        )
        .unwrap();
    }
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for reference in ["direct:first", "direct:second"] {
            let path = root.path();
            let barrier = &barrier;
            workers.push(scope.spawn(move || {
                let revision = crate::read_mod_config_revision(path, reference).unwrap();
                barrier.wait();
                set_mod_enabled(path, reference, true, &revision).unwrap();
            }));
        }
        for worker in workers {
            worker.join().unwrap();
        }
    });
    let enabled = ["first", "second"]
        .into_iter()
        .filter(|name| {
            crate::config::read_manifest_path(root.path(), &mods.join(name))
                .unwrap()
                .enabled
        })
        .count();
    assert_eq!(enabled, 1);
}
