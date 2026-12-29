use crate::{
    scheduled,
    set_update_item_state::set_update_item_state,
    update_queue_storage::{read_update_queue_value, update_update_queue},
};

enum PreparedItem {
    System {
        handoff: Option<crate::DesktopHandoff>,
        migrate_legacy: bool,
        selected_tag: String,
    },
    Desktop(Option<crate::DesktopHandoff>),
    Mod(crate::install_catalog_mod::PreparedModInstall),
    Pack(crate::install_modpack::PreparedPackInstall),
    Complete,
}

impl PreparedItem {
    fn needs_game_exit(&self, root: &std::path::Path) -> Result<bool, String> {
        match self {
            Self::System { .. } => Ok(!scheduled::running_game_processes(root)?.is_empty()),
            Self::Mod(package) => package.needs_game_exit(root),
            Self::Pack(package) => package.needs_game_exit(root),
            Self::Desktop(_) | Self::Complete => Ok(false),
        }
    }

    fn install(&mut self, root: &std::path::Path) -> Result<Option<crate::DesktopHandoff>, String> {
        match self {
            Self::System {
                handoff,
                migrate_legacy,
                selected_tag,
            } => {
                crate::system_install::install_staged_with_legacy_migration(
                    root,
                    &shroudforge_loader_config::paths::updates_dir(root).join("pending"),
                    *migrate_legacy,
                    Some(selected_tag),
                )?;
                Ok(handoff.take())
            }
            Self::Desktop(handoff) => handoff
                .take()
                .map(Some)
                .ok_or_else(|| "Desktop installer already handed off".into()),
            Self::Mod(package) => package.install(root).map(|_| None),
            Self::Pack(package) => package.install(root).map(|_| None),
            Self::Complete => Ok(None),
        }
    }
}

fn prepare_item(
    root: &std::path::Path,
    item: &serde_json::Value,
    id: &str,
) -> Result<PreparedItem, String> {
    match item["kind"].as_str() {
        Some("maintenance") => {
            set_update_item_state(root, id, "installing", None)?;
            crate::maintenance_jobs::execute(root, item)?;
            Ok(PreparedItem::Complete)
        }
        Some("system") | Some("installer") if item["operation"] != "uninstall" => {
            let handoff = if item["payload"]["repairRequired"] != true
                && let Some(prepare) = crate::DESKTOP_UPDATE.get()
                && crate::fetch_system_release::installation_package(root)?
                    == crate::ReleasePackage::Client
            {
                prepare(root, &item["payload"])?
            } else {
                None
            };
            if item["payload"]["desktopOnly"] == true {
                return handoff
                    .map(|launch| PreparedItem::Desktop(Some(launch)))
                    .ok_or_else(|| "Check the installed desktop version again".into());
            }
            if item["operation"] != "install-staged" {
                scheduled::stage_system_update(root, &item["payload"])?;
            }
            Ok(PreparedItem::System {
                handoff,
                migrate_legacy: item["payload"]["migrateLegacy"] == true,
                selected_tag: item["payload"]["version"]
                    .as_str()
                    .ok_or("Missing release tag")?
                    .to_owned(),
            })
        }
        #[cfg(windows)]
        Some("installer") if item["operation"] == "uninstall" => {
            set_update_item_state(root, id, "waitingForGame", None)?;
            crate::system_uninstall::uninstall_program_files(
                root,
                item["payload"]["restoreGamefiles"] == true,
                item["payload"]["removeMods"] == true,
                item["payload"]["resetUserSettings"] == true,
                item["payload"]["purgeData"] == true,
            )?;
            Ok(PreparedItem::Complete)
        }
        Some("mod" | "modpack" | "schematic") => {
            let payload = &item["payload"];
            let provider = serde_json::from_value(payload["provider"].clone())
                .map_err(|error| format!("invalid provider settings: {error}"))?;
            let project_id = payload["projectId"]
                .as_str()
                .ok_or("queue item has no project ID")?;
            let version = payload["versionId"]
                .as_str()
                .filter(|version| !version.is_empty());
            if version.is_some_and(|version| {
                crate::mod_installation::catalog::installed_catalog_versions(root)
                    .get(project_id)
                    .is_some_and(|installed| installed == version)
            }) {
                return Err(crate::mod_installation::catalog::already_installed_message(
                    item["kind"].as_str().unwrap_or("mod"),
                ));
            }
            if item["kind"] == "mod" && item["operation"] == "update" && version.is_none() {
                return Err(
                    "The queued mod update has no version. Check for updates and queue it again."
                        .into(),
                );
            }
            match item["kind"].as_str() {
                Some("mod") => crate::install_catalog_mod::prepare_mod_from_catalog(
                    root,
                    &provider,
                    project_id,
                    version,
                    (item["operation"] == "update")
                        .then(|| payload["modId"].as_str())
                        .flatten(),
                    id,
                )
                .map(PreparedItem::Mod),
                Some("modpack") => {
                    let optional = payload["optionalMods"].as_array().map(|items| {
                        items
                            .iter()
                            .filter_map(|value| value.as_str().map(str::to_owned))
                            .collect::<Vec<_>>()
                    });
                    crate::install_modpack::prepare_modpack_from_catalog(
                        root,
                        &provider,
                        project_id,
                        version,
                        id,
                        optional.as_deref(),
                    )
                    .map(PreparedItem::Pack)
                }
                _ => crate::install_catalog_schematic::install_schematic_from_catalog(
                    root, &provider, project_id, version, id,
                )
                .map(|_| PreparedItem::Complete),
            }
        }
        _ => Err(format!("unsupported update queue item kind for '{id}'")),
    }
}

pub(crate) fn run_update_queue(root: &std::path::Path) -> Result<(), String> {
    run_with_transfer(root, None)
}

pub(crate) fn run_with_transfer<'a>(
    root: &std::path::Path,
    mut transfer: Option<(&'a [String], crate::start_update_queue::Transfer<'a>)>,
) -> Result<(), String> {
    let _profile = shroudforge_loader_config::client_profiles::acquire(root, false)?;
    let queue = read_update_queue_value(root);
    let run = &queue["run"];
    let server_transfer = run["serverTransfer"] == true;
    if server_transfer && transfer.is_none() {
        return Err("Review the server transfer again".into());
    }
    let token = crate::update_queue_storage::update_queue_run_token(run)
        .ok_or("update queue run has no identity")?;
    #[cfg(windows)]
    let wait_pid = run["waitPid"].as_u64().unwrap_or_default() as u32;
    #[cfg(windows)]
    if wait_pid != 0 {
        scheduled::wait_for_process_id(root, wait_pid)?;
    }
    #[cfg(windows)]
    if run["showWindow"].as_bool().unwrap_or(true) {
        scheduled::open_update_window(root)?;
    }
    shroudforge_logging::write_activity(
        root,
        "Updates",
        "Run update queue",
        "Started",
        Some(&token),
        "info",
    );
    let mut prepared = std::collections::HashMap::<String, PreparedItem>::new();
    let mut migration_failed = false;
    loop {
        let queue = read_update_queue_value(root);
        if crate::update_queue_storage::update_queue_run_token(&queue["run"]).as_deref()
            != Some(&token)
        {
            return Err("update queue ownership changed".into());
        }
        let ids = queue["run"]["itemIds"]
            .as_array()
            .ok_or("update queue run has no item list")?
            .iter()
            .filter_map(|id| id.as_str().map(str::to_owned))
            .collect::<Vec<_>>();
        migration_failed |= queue["items"].as_array().is_some_and(|items| {
            items.iter().any(|item| {
                ids.iter().any(|id| item["id"] == id.as_str())
                    && item["kind"] == "maintenance"
                    && item["state"] == "error"
                    && crate::maintenance_jobs::is_required_migration(item)
            })
        });
        if let Err(error) = scheduled::check_update_cancelled(root) {
            if error != "UPDATE_CANCELLED" {
                return Err(error);
            }
            drop(prepared);
            return crate::finish_cancelled_queue::finish_cancelled_queue(root, &token);
        }
        let mut made_progress = false;
        let batch = ids.iter().map(String::as_str).collect::<Vec<_>>();
        for (index, id) in ids.iter().enumerate() {
            if server_transfer && index != 0 {
                break;
            }
            let one = [id.as_str()];
            let affected = if server_transfer {
                batch.as_slice()
            } else {
                &one
            };
            let Some(item) = queue["items"]
                .as_array()
                .and_then(|items| items.iter().find(|item| item["id"].as_str() == Some(id)))
            else {
                return Err(format!("queue item '{id}' disappeared"));
            };
            if matches!(
                item["state"].as_str(),
                Some("complete" | "cancelled" | "error" | "awaitingDesktop")
            ) {
                continue;
            }
            if migration_failed {
                set_update_item_state(
                    root,
                    id,
                    "error",
                    Some("A required updater migration failed. Retry after resolving that error."),
                )?;
                continue;
            }
            update_update_queue(root, |queue| {
                if crate::update_queue_storage::update_queue_run_token(&queue["run"]).as_deref()
                    != Some(&token)
                {
                    return Err("update queue ownership changed".into());
                }
                queue["run"]["activeItemId"] = id.clone().into();
                queue["run"]["installing"] = false.into();
                queue["run"]["cancelable"] = true.into();
                Ok(())
            })?;
            let _diagnostics =
                shroudforge_logging::begin_diagnostic_operation(if server_transfer {
                    "server-transfer"
                } else {
                    match item["kind"].as_str() {
                        Some("mod" | "modpack" | "schematic") => "mod-package",
                        Some("system" | "installer") => "system-installation",
                        Some("maintenance") => "updater-maintenance",
                        _ => "update-queue",
                    }
                });
            let result: Result<Option<&str>, String> = (|| {
                crate::add_update_item::check_profile(root, item)?;
                if !prepared.contains_key(id) {
                    shroudforge_logging::diagnostic_step('I', "prepare-package");
                    let _ = shroudforge_logging::append(
                        root,
                        'T',
                        "updater",
                        &format!(
                            "Run {token}, item {id}: kind={}, operation={}",
                            item["kind"], item["operation"]
                        ),
                    );
                    set_update_item_state(root, id, "downloading", None)?;
                    let _ = shroudforge_logging::append(
                        root,
                        'D',
                        "updater",
                        &format!("Run {token}, item {id}: preparing verified package"),
                    );
                    let prepared_item = if server_transfer
                        || item["kind"] == "transfer"
                        || item["payload"]["remoteServer"] == true
                        || item["operation"] == "upload"
                    {
                        if transfer
                            .as_ref()
                            .is_none_or(|(expected, _)| *expected != ids.as_slice())
                        {
                            return Err("Review the transfer again".into());
                        }
                        PreparedItem::Complete
                    } else {
                        prepare_item(root, item, id)?
                    };
                    prepared.insert(id.clone(), prepared_item);
                    made_progress = true;
                }
                shroudforge_logging::diagnostic_step('I', "check-game-process");
                if prepared[id].needs_game_exit(root)? {
                    if item["state"] != "waitingForGame" {
                        set_update_item_state(
                            root,
                            id,
                            "waitingForGame",
                            Some(
                                "Download verified. Installation continues automatically after the game closes.",
                            ),
                        )?;
                    }
                    return Ok(None);
                }
                shroudforge_logging::diagnostic_step('I', "begin-installation");
                scheduled::check_update_cancelled(root)?;
                update_update_queue(root, |queue| {
                    if crate::update_queue_storage::update_queue_run_token(&queue["run"]).as_deref()
                        != Some(&token)
                    {
                        return Err("update queue ownership changed".into());
                    }
                    if queue["run"]["cancelRequested"] == true {
                        return Err("UPDATE_CANCELLED".into());
                    }
                    queue["run"]["installing"] = true.into();
                    queue["run"]["cancelable"] = false.into();
                    Ok(())
                })?;
                crate::set_update_item_state::set_update_items_state(
                    root,
                    affected,
                    "installing",
                    None,
                )?;
                if server_transfer
                    || item["kind"] == "transfer"
                    || item["payload"]["remoteServer"] == true
                    || item["operation"] == "upload"
                {
                    shroudforge_logging::diagnostic_step('I', "upload-server-files");
                    let (_, upload) = transfer.take().ok_or("Missing transfer confirmation")?;
                    upload()?;
                }
                shroudforge_logging::diagnostic_step('I', "install-package");
                let package = prepared.get_mut(id).expect("prepared item exists");
                let handoff = package.install(root)?;
                let handed_off = handoff.is_some();
                if let Some(launch) = handoff {
                    // Persist verification before setup can terminate this process.
                    crate::set_update_item_state::set_update_items_state(
                        root,
                        affected,
                        "awaitingDesktop",
                        None,
                    )?;
                    launch()?;
                }
                prepared.remove(id);
                Ok(Some(if handed_off {
                    "awaitingDesktop"
                } else {
                    "complete"
                }))
            })();
            match result {
                Ok(Some(state)) => {
                    if state != "awaitingDesktop" {
                        crate::set_update_item_state::set_update_items_state(
                            root, affected, state, None,
                        )?;
                    }
                    made_progress = true;
                }
                Ok(None) => {}
                Err(error) if error == "UPDATE_WAITING_FOR_GAME" => {
                    set_update_item_state(root, id, "waitingForGame", None)?;
                }
                Err(error) if error == "UPDATE_CANCELLED" => {
                    drop(prepared);
                    return crate::finish_cancelled_queue::finish_cancelled_queue(root, &token);
                }
                Err(error) => {
                    let phase = match item["kind"].as_str() {
                        Some("maintenance") => "migration",
                        Some("schematic") => "download-install",
                        Some("installer") if item["operation"] == "uninstall" => "uninstall",
                        Some("mod" | "modpack") if prepared.contains_key(id) => "install",
                        Some("mod" | "modpack") => "download-prepare",
                        Some("system" | "installer") if prepared.contains_key(id) => "replace",
                        Some("system" | "installer") => "download-stage",
                        _ if prepared.contains_key(id) => "install",
                        _ => "prepare",
                    };
                    prepared.remove(id);
                    if server_transfer && affected.len() > 1 {
                        crate::telemetry::report_update_failure(
                            root,
                            "server-transfer",
                            "server_transfer_failed",
                            phase,
                            &error,
                        );
                    } else {
                        crate::telemetry::report_queue_item_failure(root, item, phase, &error);
                    }
                    crate::set_update_item_state::set_update_items_state(
                        root,
                        affected,
                        "error",
                        Some(&error),
                    )?;
                    shroudforge_logging::write_activity(
                        root,
                        "Updates",
                        "Update queue item",
                        "Failed",
                        Some(&format!("Run {token}, {id}: {error}")),
                        "error",
                    );
                    migration_failed = item["kind"] == "maintenance"
                        && crate::maintenance_jobs::is_required_migration(item);
                    made_progress = true;
                }
            }
        }
        // Finish under the same lock used to append work, so a newly accepted item
        // cannot be stranded behind a completed run.
        let finished = update_update_queue(root, |queue| {
            if crate::update_queue_storage::update_queue_run_token(&queue["run"]).as_deref()
                != Some(&token)
            {
                return Err("update queue ownership changed".into());
            }
            let ids = queue["run"]["itemIds"]
                .as_array()
                .ok_or("update run has no items")?;
            let items = queue["items"]
                .as_array()
                .ok_or("update queue has no items")?;
            let selected = items
                .iter()
                .filter(|item| ids.iter().any(|id| id == &item["id"]))
                .collect::<Vec<_>>();
            let pending = selected.iter().any(|item| {
                !matches!(
                    item["state"].as_str(),
                    Some("complete" | "error" | "cancelled" | "awaitingDesktop")
                )
            });
            let awaiting_desktop = selected
                .iter()
                .any(|item| item["state"] == "awaitingDesktop");
            let system = selected.iter().any(|item| {
                item["kind"] == "system"
                    || (item["kind"] == "installer"
                        && matches!(
                            item["operation"].as_str(),
                            Some("install-latest" | "migrate-legacy")
                        ))
            });
            let uninstall = selected
                .iter()
                .any(|item| item["kind"] == "installer" && item["operation"] == "uninstall");
            let errors = selected
                .iter()
                .filter(|item| item["state"] == "error")
                .map(|item| {
                    format!(
                        "{}: {}",
                        item["title"].as_str().unwrap_or("Update"),
                        item["message"].as_str().unwrap_or("Failed")
                    )
                })
                .collect::<Vec<_>>();
            queue["run"]["activeItemId"] = serde_json::Value::Null;
            queue["run"]["installing"] = false.into();
            queue["run"]["cancelable"] = pending.into();
            if pending {
                return Ok(None);
            }
            queue["run"]["state"] = if !errors.is_empty() {
                "error"
            } else if awaiting_desktop {
                "awaitingDesktop"
            } else {
                "complete"
            }
            .into();
            queue["run"]["error"] = if errors.is_empty() {
                serde_json::Value::Null
            } else {
                errors.join("\n").into()
            };
            queue["run"]["finishedAt"] = serde_json::json!(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            );
            Ok(Some((errors, system, uninstall, awaiting_desktop)))
        })?;
        if let Some((errors, system, uninstall, awaiting_desktop)) = finished {
            let _ = std::fs::remove_file(
                shroudforge_loader_config::paths::updates_dir(root).join("cancel-system-update"),
            );
            let success = errors.is_empty();
            if !uninstall || !success {
                let status_message = if !success {
                    errors.join("\n")
                } else if awaiting_desktop {
                    "Waiting for ShroudForge Desktop to start and verify the selected build"
                        .to_owned()
                } else {
                    "Selected installations completed".to_owned()
                };
                scheduled::write_status(
                    root,
                    if !success {
                        "error"
                    } else if awaiting_desktop {
                        "awaitingDesktop"
                    } else if system {
                        "installed"
                    } else {
                        "ready"
                    },
                    &status_message,
                );
            }
            shroudforge_logging::write_activity(
                root,
                "Updates",
                "Run update queue",
                if !success {
                    "Completed with errors"
                } else if awaiting_desktop {
                    "Awaiting desktop verification"
                } else {
                    "Succeeded"
                },
                Some(&token),
                if success { "info" } else { "error" },
            );
            return if success {
                Ok(())
            } else {
                Err(errors.join("\n"))
            };
        }
        if !made_progress {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
}

#[cfg(all(test, windows))]
mod queue_result_tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        crate::update_queue_storage::update_update_queue(root.path(), |queue| {
            queue["items"] = json!([
                {"id":"first","kind":"unsupported","title":"First","state":"queued","selected":true,"runId":"test-run"},
                {"id":"second","kind":"unsupported","title":"Second","state":"queued","selected":true,"runId":"test-run"}
            ]);
            queue["run"] = json!({"state":"running","runId":"test-run","itemIds":["first","second"],"showWindow":false});
            Ok(())
        }).unwrap();
        root
    }

    #[test]
    fn queued_mod_update_without_version_stops_before_download() {
        let root = tempfile::tempdir().unwrap();
        let item = json!({
            "kind": "mod",
            "operation": "update",
            "payload": {
                "projectId": "example-project",
                "modId": "example-mod",
                "provider": crate::provider_config::CatalogProviderConfig::default()
            }
        });
        let error = match prepare_item(root.path(), &item, "example-update") {
            Err(error) => error,
            Ok(_) => panic!("a versionless mod update must not be prepared"),
        };
        assert!(error.contains("has no version"));
        assert!(!shroudforge_loader_config::paths::updates_dir(root.path()).exists());
    }

    #[test]
    fn failed_items_are_retained_and_do_not_report_a_successful_run() {
        let root = fixture();
        assert!(run_update_queue(root.path()).is_err());
        let queue = read_update_queue_value(root.path());
        assert_eq!(queue["run"]["state"], "error");
        assert_eq!(queue["history"].as_array().unwrap().len(), 2);
        for item in queue["items"].as_array().unwrap() {
            assert_eq!(item["state"], "error");
            assert!(item["finishedAt"].as_u64().is_some());
            assert_eq!(item["selected"], false);
        }
    }

    #[test]
    fn handed_off_installer_is_not_restarted_or_reported_as_installed() {
        let root = fixture();
        update_update_queue(root.path(), |queue| {
            for item in queue["items"].as_array_mut().unwrap() {
                item["state"] = "awaitingDesktop".into();
            }
            Ok(())
        })
        .unwrap();
        run_update_queue(root.path()).unwrap();
        let queue = read_update_queue_value(root.path());
        assert_eq!(queue["run"]["state"], "awaitingDesktop");
        assert!(
            queue["history"]
                .as_array()
                .is_none_or(|items| items.is_empty())
        );
        assert!(
            queue["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["state"] == "awaitingDesktop")
        );
    }

    #[test]
    fn cancellation_records_every_accepted_item_without_starting_it() {
        let root = fixture();
        crate::cancel_update_queue(root.path()).unwrap();
        run_update_queue(root.path()).unwrap();
        let queue = read_update_queue_value(root.path());
        assert_eq!(queue["run"]["state"], "cancelled");
        assert_eq!(queue["history"].as_array().unwrap().len(), 2);
        assert!(
            queue["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["state"] == "cancelled")
        );
    }

    #[test]
    fn repeat_install_cannot_replace_an_item_owned_by_the_current_run() {
        let root = fixture();
        assert!(
            !crate::enqueue_update_item(
                root.path(),
                json!({"id":"first","kind":"mod","state":"queued"})
            )
            .unwrap()
        );
        assert_eq!(
            read_update_queue_value(root.path())["items"][0]["kind"],
            "unsupported"
        );
        let mut progress =
            crate::set_update_item_state::QueueDownloadProgress::new(root.path(), Some("first"));
        update_update_queue(root.path(), |queue| {
            queue["run"]["runId"] = "new-run".into();
            Ok(())
        })
        .unwrap();
        progress.publish(100, Some(100), true).unwrap();
        assert!(read_update_queue_value(root.path())["items"][0]["progress"].is_null());
    }

    #[test]
    fn late_failure_and_cancellation_cannot_touch_a_new_run_or_its_staged_files() {
        let root = fixture();
        let updates = shroudforge_loader_config::paths::updates_dir(root.path());
        std::fs::create_dir_all(updates.join("pending")).unwrap();
        std::fs::write(updates.join("pending/owned-by-new-run"), b"keep").unwrap();
        std::fs::write(updates.join("cancel-system-update"), b"run:test-run\n").unwrap();
        let before = read_update_queue_value(root.path());
        crate::record_queue_worker_failure(root.path(), "old-run", "Late spawn failure").unwrap();
        crate::finish_cancelled_queue::finish_cancelled_queue(root.path(), "old-run").unwrap();
        assert_eq!(read_update_queue_value(root.path()), before);
        assert!(updates.join("pending/owned-by-new-run").is_file());
        assert_eq!(
            std::fs::read_to_string(updates.join("cancel-system-update")).unwrap(),
            "run:test-run\n"
        );
    }

    #[test]
    fn requesting_another_version_cannot_silently_start_the_previous_selection() {
        let root = fixture();
        update_update_queue(root.path(), |queue| {
            queue["items"][0]["payload"] = json!({"versionId":"version-1"});
            Ok(())
        })
        .unwrap();
        assert!(
            !crate::enqueue_update_item(
                root.path(),
                json!({"id":"first","payload":{"versionId":"version-1"}})
            )
            .unwrap()
        );
        assert!(
            crate::enqueue_update_item(
                root.path(),
                json!({"id":"first","payload":{"versionId":"version-2"}})
            )
            .unwrap_err()
            .contains("another version")
        );
        assert_eq!(
            read_update_queue_value(root.path())["items"][0]["payload"]["versionId"],
            "version-1"
        );
    }

    #[test]
    fn active_work_can_still_be_cancelled_after_disabling_the_updates_module() {
        let root = fixture();
        shroudforge_loader_config::config::initialize_loader_config(root.path()).unwrap();
        shroudforge_loader_config::config::update_loader(root.path(), |config| {
            config["modules"]["updates"]["enabled"] = false.into();
            Ok(())
        })
        .unwrap();
        let result = crate::run_request(root.path(), &json!({"command":"cancel-update"})).unwrap();
        assert_eq!(result["cancelRequested"], true);
        assert_eq!(
            read_update_queue_value(root.path())["run"]["state"],
            "running"
        );
        run_update_queue(root.path()).unwrap();
        assert_eq!(
            read_update_queue_value(root.path())["run"]["state"],
            "cancelled"
        );
    }
}

#[test]
fn desktop_handoff_does_not_wait_for_game_or_replace_its_files() {
    let fixture = tempfile::tempdir().unwrap();
    let mut update = PreparedItem::Desktop(Some(Box::new(|| Ok(()))));
    assert!(!update.needs_game_exit(fixture.path()).unwrap());
    update.install(fixture.path()).unwrap().unwrap()().unwrap();
    assert_eq!(std::fs::read_dir(fixture.path()).unwrap().count(), 0);
    assert!(update.install(fixture.path()).is_err());
}
