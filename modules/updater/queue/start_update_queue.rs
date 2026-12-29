use crate::scheduled;
use crate::update_queue_storage::update_update_queue;

pub fn start_update_queue(
    root: &std::path::Path,
    ids: &[String],
    _wait_for_game: bool,
    show_window: bool,
) -> Result<(), String> {
    start_update_queue_with_restart(root, ids, _wait_for_game, show_window, None)
}

pub fn start_update_queue_with_restart(
    root: &std::path::Path,
    ids: &[String],
    _wait_for_game: bool,
    show_window: bool,
    desktop_restart_target: Option<&str>,
) -> Result<(), String> {
    start_update_queue_inner(
        root,
        ids,
        _wait_for_game,
        show_window,
        desktop_restart_target,
        Vec::new(),
        None,
    )
    .map(|_| ())
}

pub(crate) fn start_update_queue_with_item(
    root: &std::path::Path,
    ids: &[String],
    wait_for_game: bool,
    show_window: bool,
    item: serde_json::Value,
) -> Result<(), String> {
    start_update_queue_with_items(root, ids, wait_for_game, show_window, vec![item])
}

pub(crate) fn start_update_queue_with_items(
    root: &std::path::Path,
    ids: &[String],
    wait_for_game: bool,
    show_window: bool,
    items: Vec<serde_json::Value>,
) -> Result<(), String> {
    start_update_queue_inner(root, ids, wait_for_game, show_window, None, items, None).map(|_| ())
}

pub(crate) type Transfer<'a> = Box<dyn FnOnce() -> Result<(), String> + 'a>;

/// Keep the authenticated session in memory. Persist only the reviewed plan ID.
pub fn run_server_transfer(
    root: &std::path::Path,
    confirmation: &str,
    transfer: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if confirmation.len() != 64 || !confirmation.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid transfer confirmation".into());
    }
    let id = format!("transfer:{confirmation}");
    let item = serde_json::json!({"id":id,"kind":"transfer","title":"ShroudForge","operation":"upload","state":"queued","selected":true});
    start_update_queue_inner(
        root,
        &[id],
        false,
        false,
        None,
        vec![item],
        Some(QueueAction::Transfer(None, Box::new(transfer))),
    )
    .map(|_| ())
}

pub fn run_reviewed_transfer(
    root: &std::path::Path,
    reviewed: &[serde_json::Value],
    transfer: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let ids = reviewed
        .iter()
        .map(|item| {
            item["id"]
                .as_str()
                .map(str::to_owned)
                .ok_or("Missing server update ID")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if ids.is_empty() {
        return Err("Select at least one server update".into());
    }
    start_update_queue_inner(
        root,
        &ids,
        false,
        false,
        None,
        Vec::new(),
        Some(QueueAction::Transfer(Some(reviewed), Box::new(transfer))),
    )
    .map(|_| ())
}

enum QueueAction<'a> {
    Transfer(Option<&'a [serde_json::Value]>, Transfer<'a>),
    #[cfg(target_os = "linux")]
    Scheduled(&'a [serde_json::Value]),
}

pub(crate) fn approve_server_updates(
    root: &std::path::Path,
    ids: &[String],
) -> Result<bool, String> {
    if !cfg!(target_os = "linux") || !shroudforge_loader_config::paths::is_dedicated_server(root) {
        return Ok(false);
    }
    let config = shroudforge_loader_config::config::read_loader(root)?;
    if config
        .pointer("/modules/updates/automatic/serverWindow")
        .and_then(serde_json::Value::as_str)
        .is_none_or(str::is_empty)
    {
        return Ok(false);
    }
    crate::installation::validate_server_window(&config)?;
    update_update_queue(root, |queue| {
        let items = queue["items"].as_array().ok_or("Missing update queue")?;
        let mut reviewed = Vec::new();
        for id in ids {
            let item = items
                .iter()
                .find(|item| item["id"] == id.as_str())
                .filter(|item| {
                    item["selected"] == true
                        && matches!(
                            item["state"].as_str(),
                            Some("queued" | "error" | "cancelled")
                        )
                })
                .ok_or("The server update selection changed")?;
            if !matches!(item["kind"].as_str(), Some("system" | "mod")) {
                if ids.len() == 1 && item["kind"] == "installer" {
                    return Ok(false);
                }
                return Err(
                    "Select only ShroudForge and mod updates for the maintenance window".into(),
                );
            }
            if item["kind"] == "mod" && !item["payload"]["versionId"].is_string() {
                return Err("Select a specific mod version for the maintenance window".into());
            }
            if reviewed.contains(item) {
                return Err("The update selection contains duplicate items".into());
            }
            reviewed.push(item.clone());
        }
        if reviewed.is_empty() || queue["run"]["state"] == "running" {
            return Err("Select updates when the server queue is idle".into());
        }
        queue["serverApproval"] = crate::update_queue_storage::server_approval(&reviewed);
        Ok(true)
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn start_approved_server_updates(
    root: &std::path::Path,
    reviewed: &[serde_json::Value],
) -> Result<String, String> {
    let ids = reviewed
        .iter()
        .map(|item| {
            item["id"]
                .as_str()
                .map(str::to_owned)
                .ok_or("Missing approved item ID")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if ids.is_empty() {
        return Err("No server updates were approved".into());
    }
    start_update_queue_inner(
        root,
        &ids,
        true,
        false,
        None,
        Vec::new(),
        Some(QueueAction::Scheduled(reviewed)),
    )
}

fn start_update_queue_inner(
    root: &std::path::Path,
    ids: &[String],
    _wait_for_game: bool,
    show_window: bool,
    desktop_restart_target: Option<&str>,
    mut queued_items: Vec<serde_json::Value>,
    action: Option<QueueAction<'_>>,
) -> Result<String, String> {
    let _profile = shroudforge_loader_config::client_profiles::acquire(root, false)?;
    for item in &mut queued_items {
        crate::add_update_item::bind_profile(root, item)?;
    }
    let transfer = matches!(action, Some(QueueAction::Transfer(..)));
    #[cfg(target_os = "linux")]
    let scheduled = matches!(action, Some(QueueAction::Scheduled(_)));
    #[cfg(not(target_os = "linux"))]
    let scheduled = false;
    let reviewed = match &action {
        Some(QueueAction::Transfer(reviewed, _)) => *reviewed,
        #[cfg(target_os = "linux")]
        Some(QueueAction::Scheduled(reviewed)) => Some(*reviewed),
        None => None,
    };
    if desktop_restart_target.is_some_and(|target| !matches!(target, "client" | "server")) {
        return Err("desktop restart target must be client or server".into());
    }
    let start_lock = crate::acquire_queue_worker_mutex(root)?;
    ensure_gamefiles_restore_idle(root)?;
    if action.is_some() && start_lock.is_none() {
        return Err("Server transfer already active".into());
    }
    // A running worker already owns its before-update jobs. Enqueueing them
    // again would reject an append or reset repeatable jobs in that same run.
    if !transfer && crate::read_update_queue_value(root)["run"]["state"] != "running" {
        crate::maintenance_jobs::enqueue_before_update(root)?;
    }
    let (run_token, spawn) = update_update_queue(root, |queue| {
        let running = queue["run"]["state"] == "running";
        if !running && start_lock.is_none() {
            return Err("an update or recovery action is already running".into());
        }
        if running
            && (action.is_some()
                || queue["run"]["serverTransfer"] == true
                || queue["run"]["serverMaintenance"] == true)
        {
            return Err("Another server operation owns the update queue".into());
        }
        if let Some(reviewed) = reviewed
            && !queue["items"].as_array().is_some_and(|items| {
                reviewed.iter().all(|item| {
                    item["selected"] == true
                        && matches!(
                            item["state"].as_str(),
                            Some("queued" | "error" | "cancelled")
                        )
                        && items.contains(item)
                })
            })
        {
            return Err("The selected server updates changed. Review them again.".into());
        }
        if scheduled
            && crate::update_queue_storage::approved_server_items(queue).as_deref() != reviewed
        {
            return Err("The approved server maintenance changed".into());
        }
        if running && queue["run"]["cancelRequested"] == true {
            return Err("wait for cancellation to finish before installing more updates".into());
        }
        if running && queue["run"]["trigger"] == "after-install" {
            return Err(
                "wait for post-install maintenance to finish before installing updates".into(),
            );
        }
        for item in queued_items {
            crate::insert_update_item(queue, item)?;
        }
        let existing_ids = if running {
            queue["run"]["itemIds"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let run_id = if running {
            let token = crate::update_queue_storage::update_queue_run_token(&queue["run"])
                .ok_or("the running update queue has no identity")?;
            queue["run"]["runId"] = token.clone().into();
            token
        } else {
            crate::update_queue_storage::new_update_queue_run_id()
        };
        let items = queue["items"]
            .as_array_mut()
            .ok_or("update queue has an invalid items list")?;
        let mut selected_ids = if ids.is_empty() {
            items
                .iter()
                .filter(|item| item["selected"].as_bool() == Some(true))
                .filter_map(|item| item["id"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        } else {
            ids.to_vec()
        };
        let mut unique_ids = std::collections::HashSet::new();
        if selected_ids.iter().any(|id| !unique_ids.insert(id)) {
            return Err("the update selection contains duplicate item IDs".into());
        }
        if selected_ids.is_empty()
            && !items
                .iter()
                .any(|item| item["kind"] == "maintenance" && item["state"] == "queued")
        {
            return Err("select at least one update before starting the queue".into());
        }
        let maintenance_ids = items
            .iter()
            .filter(|item| !transfer && item["kind"] == "maintenance" && item["state"] == "queued")
            .filter_map(|item| item["id"].as_str().map(str::to_owned))
            .collect::<Vec<_>>();
        for id in maintenance_ids.into_iter().rev() {
            if !selected_ids.contains(&id) {
                selected_ids.insert(0, id);
            }
        }
        let only_installer_work = !selected_ids.is_empty()
            && selected_ids.iter().all(|id| {
                items
                    .iter()
                    .find(|item| item["id"].as_str() == Some(id.as_str()))
                    .is_some_and(|item| {
                        matches!(item["kind"].as_str(), Some("installer" | "maintenance"))
                    })
            });
        if !crate::update_check::updates_enabled(root) && !only_installer_work {
            return Err(crate::UPDATE_MODULE_DISABLED_MESSAGE.into());
        }
        let combined_ids = selected_ids
            .iter()
            .cloned()
            .chain(
                existing_ids
                    .iter()
                    .filter_map(|id| id.as_str().map(str::to_owned)),
            )
            .collect::<Vec<_>>();
        let uninstall_selected = combined_ids.iter().any(|id| {
            items.iter().any(|item| {
                item["id"].as_str() == Some(id.as_str())
                    && item["kind"] == "installer"
                    && item["operation"] == "uninstall"
            })
        });
        let other_work_selected = combined_ids.iter().any(|id| {
            items.iter().any(|item| {
                item["id"].as_str() == Some(id.as_str())
                    && item["kind"] != "maintenance"
                    && !(item["kind"] == "installer" && item["operation"] == "uninstall")
            })
        });
        if uninstall_selected && other_work_selected {
            return Err("uninstallation cannot be combined with other update or mod tasks".into());
        }
        let system_count = items
            .iter()
            .filter(|item| {
                combined_ids
                    .iter()
                    .any(|id| item["id"].as_str() == Some(id))
                    && item["state"] != "complete"
                    && (item["kind"] == "system"
                        || (item["kind"] == "installer"
                            && matches!(
                                item["operation"].as_str(),
                                Some("install-latest" | "migrate-legacy")
                            )))
            })
            .count();
        if system_count > 1 {
            return Err("select only one ShroudForge release per installation".into());
        }
        let restart_target = desktop_restart_target.filter(|_| system_count > 0);
        selected_ids.retain(|id| {
            !existing_ids
                .iter()
                .any(|existing| existing.as_str() == Some(id))
        });
        if running && selected_ids.is_empty() {
            if let Some(target) = restart_target {
                queue["run"]["restartDesktopTarget"] = target.into();
            }
            return Ok((run_id, start_lock.is_some()));
        }
        let run_wait_for_game = uninstall_selected;
        for id in &selected_ids {
            let item = items
                .iter_mut()
                .find(|item| item["id"].as_str() == Some(id.as_str()))
                .ok_or_else(|| format!("update queue item '{id}' was not found"))?;
            crate::add_update_item::check_profile(root, item)?;
            if matches!(
                item["state"].as_str(),
                Some("downloading" | "installing" | "awaitingDesktop")
            ) {
                return Err(format!("update queue item '{id}' is already active"));
            }
            item["message"] = serde_json::Value::Null;
            item["finishedAt"] = serde_json::Value::Null;
            item["progress"] = serde_json::Value::Null;
            item["runId"] = run_id.clone().into();
            item["state"] = serde_json::Value::String("queued".into());
            item["selected"] = serde_json::Value::Bool(true);
            item["waitForGame"] = serde_json::Value::Bool(run_wait_for_game);
        }
        let wait_pid = if action.is_some() {
            0
        } else {
            selected_ids
                .iter()
                .find_map(|id| {
                    items
                        .iter()
                        .find(|item| item["id"].as_str() == Some(id.as_str()))
                        .and_then(|item| item["payload"]["waitPid"].as_u64())
                })
                .unwrap_or_else(default_queue_wait_pid)
        };
        if running {
            queue["run"]["itemIds"]
                .as_array_mut()
                .ok_or("update run has no item list")?
                .extend(selected_ids.iter().cloned().map(serde_json::Value::String));
            if let Some(target) = restart_target {
                queue["run"]["restartDesktopTarget"] = target.into();
            }
            return Ok((run_id, start_lock.is_some()));
        }
        let cancel_path =
            shroudforge_loader_config::paths::updates_dir(root).join("cancel-system-update");
        match std::fs::remove_file(cancel_path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "could not clear an old update cancellation request: {error}"
                ));
            }
        }
        queue["run"] = serde_json::json!({
            "state": "running",
            "runId": run_id,
            "waitForGame": run_wait_for_game,
            "serverTransfer": transfer,
            "serverMaintenance": scheduled,
            "waitPid": wait_pid,
            "showWindow": show_window,
            "restartDesktopTarget": restart_target,
            "itemIds": selected_ids,
            "installing": false,
            "cancelable": true,
            "cancelRequested": false,
            "startedAt": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        });
        if scheduled {
            queue["serverApproval"] = serde_json::Value::Null;
        }
        scheduled::write_status(root, "queued", "Selected updates are queued");
        Ok((run_id, true))
    })?;
    if !spawn {
        return Ok(run_token);
    }
    if let Some(action) = action {
        let result = match action {
            QueueAction::Transfer(_, transfer) => {
                crate::run_update_queue::run_with_transfer(root, Some((ids, transfer)))
            }
            #[cfg(target_os = "linux")]
            QueueAction::Scheduled(_) => crate::run_update_queue::run_update_queue(root),
        };
        if let Err(error) = &result {
            crate::record_queue_worker_failure(root, &run_token, error)?;
        }
        result?;
        if scheduled {
            if crate::read_update_queue(root)["run"]["state"] != "complete" {
                return Err("Server maintenance did not complete".into());
            }
            drop(start_lock);
            crate::maintenance_jobs::run_after_install(root)?;
        }
        return Ok(run_token);
    }
    // Keep the existing worker lease until process creation succeeds. The tagged
    // child waits for this lease, so an overlapping Start only appends work.
    if let Err(error) = scheduled::start_system_waiter(root, &run_token) {
        let _ = crate::record_queue_worker_failure(root, &run_token, &error);
        return Err(error);
    }
    drop(start_lock);
    Ok(run_token)
}

fn default_queue_wait_pid() -> u64 {
    let args = std::env::args_os().collect::<Vec<_>>();
    let persistent_window = args.len() == 1 || args.iter().any(|arg| arg == "--open-window");
    if persistent_window {
        0
    } else {
        std::process::id() as u64
    }
}

pub fn ensure_gamefiles_restore_idle(root: &std::path::Path) -> Result<(), String> {
    use std::io::ErrorKind;

    let path =
        shroudforge_loader_config::paths::backups_dir(root).join("gamefiles-restore-status.json");
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(format!(
                "could not inspect game file restoration status {}: {error}",
                path.display()
            ));
        }
    };
    if !metadata.file_type().is_file() {
        return Err(format!(
            "game file restoration status {} is not a regular file",
            path.display()
        ));
    }
    let bytes = std::fs::read(&path).map_err(|error| {
        format!(
            "could not read game file restoration status {}: {error}",
            path.display()
        )
    })?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "game file restoration status {} contains invalid JSON: {error}",
            path.display()
        )
    })?;
    let status = value["status"].as_str().ok_or_else(|| {
        format!(
            "game file restoration status {} has no valid status",
            path.display()
        )
    })?;
    if matches!(status, "queued" | "waitingForGame" | "restoring") {
        return Err(
            "game files are being restored. Wait for restoration to finish before starting updates"
                .into(),
        );
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod append_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn install_appends_once_to_a_worker_owned_run_and_preserves_active_work() {
        let root = tempfile::tempdir().unwrap();
        shroudforge_loader_config::config::initialize_loader_config(root.path()).unwrap();
        shroudforge_loader_config::config::update_loader(root.path(), |config| {
            config["modules"]["updates"]["enabled"] = true.into();
            Ok(())
        })
        .unwrap();
        update_update_queue(root.path(), |queue| {
            queue["items"] = json!([
                {"id":"first","kind":"mod","title":"First","state":"waitingForGame","selected":true,"runId":"existing"},
                {"id":"second","kind":"schematic","title":"Second","state":"queued","selected":true}
            ]);
            queue["run"] = json!({"state":"running","runId":"existing","itemIds":["first"],"activeItemId":"first"});
            Ok(())
        }).unwrap();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel();
        let worker_root = root.path().to_owned();
        let worker = std::thread::spawn(move || {
            let _owner = crate::acquire_queue_worker_mutex(&worker_root)
                .unwrap()
                .unwrap();
            ready_tx.send(()).unwrap();
            let _ = stop_rx.recv();
        });
        ready_rx.recv().unwrap();
        start_update_queue(root.path(), &["second".into()], false, false).unwrap();
        start_update_queue(root.path(), &["second".into()], false, false).unwrap();
        let queue = crate::read_update_queue_value(root.path());
        assert_eq!(queue["run"]["runId"], "existing");
        assert_eq!(queue["items"][0]["state"], "waitingForGame");
        assert_eq!(
            queue["run"]["itemIds"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|id| **id == "second")
                .count(),
            1
        );
        assert_eq!(queue["items"][1]["runId"], "existing");
        update_update_queue(root.path(), |queue| {
            for index in 0..8 {
                queue["items"].as_array_mut().unwrap().push(json!({
                    "id":format!("parallel-{index}"),"kind":"mod","state":"queued","selected":true
                }));
            }
            Ok(())
        })
        .unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let starts = (0..8)
            .map(|index| {
                let root = root.path().to_owned();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    start_update_queue(
                        &root,
                        &[format!("parallel-{index}"), "second".into()],
                        false,
                        false,
                    )
                })
            })
            .collect::<Vec<_>>();
        for start in starts {
            start.join().unwrap().unwrap();
        }
        let queue = crate::read_update_queue_value(root.path());
        assert_eq!(queue["run"]["itemIds"].as_array().unwrap().len(), 10);
        assert_eq!(queue["run"]["runId"], "existing");
        update_update_queue(root.path(), |queue| {
            queue["run"]["cancelRequested"] = true.into();
            Ok(())
        })
        .unwrap();
        assert!(start_update_queue(root.path(), &["second".into()], false, false).is_err());
        crate::finish_cancelled_queue::finish_cancelled_queue(root.path(), "existing").unwrap();
        let queue = crate::read_update_queue_value(root.path());
        assert_eq!(queue["history"].as_array().unwrap().len(), 10);
        assert!(
            queue["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["state"] == "cancelled")
        );
        stop_tx.send(()).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn user_work_cannot_bypass_before_update_jobs_by_joining_after_install_maintenance() {
        let root = tempfile::tempdir().unwrap();
        update_update_queue(root.path(), |queue| {
            queue["items"] = json!([{"id":"mod","kind":"mod","state":"queued"}]);
            queue["run"] = json!({"state":"running","runId":"migration","trigger":"after-install","itemIds":[]});
            Ok(())
        }).unwrap();
        let before = crate::read_update_queue_value(root.path());
        assert!(
            start_update_queue(root.path(), &["mod".into()], false, false)
                .unwrap_err()
                .contains("post-install maintenance")
        );
        assert_eq!(crate::read_update_queue_value(root.path()), before);
    }
}

#[test]
fn transfer_runs_once_and_records_failure_without_credentials() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut count = 0;
    run_server_transfer(root, &"a".repeat(64), || {
        count += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(count, 1);
    assert_eq!(crate::read_update_queue(root)["run"]["state"], "complete");
    assert!(
        run_server_transfer(root, &"b".repeat(64), || Err("transfer interrupted".into())).is_err()
    );
    assert_eq!(crate::read_update_queue(root)["run"]["state"], "error");
    run_server_transfer(root, &"b".repeat(64), || Ok(())).unwrap();
    assert_eq!(crate::read_update_queue(root)["run"]["state"], "complete");
}

#[test]
fn reviewed_server_transfer_requires_the_same_selected_items() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let mut system = serde_json::json!({
        "id":"system:1.9.0-build.123", "kind":"system", "selected":true, "state":"queued",
        "payload":{"remoteServer":true,"checksum":"a".repeat(64)}
    });
    let package = serde_json::json!({
        "id":"mod-update:test:test", "kind":"mod", "selected":true, "state":"queued",
        "payload":{"projectId":"test","modId":"test","versionId":"123"}
    });
    let reviewed = vec![system.clone(), package.clone()];
    let queue = |system: &serde_json::Value| {
        crate::update_queue_storage::update_update_queue(root, |queue| {
            queue["items"] = serde_json::json!([system, package]);
            Ok(())
        })
        .unwrap();
    };
    system["selected"] = false.into();
    queue(&system);
    assert!(run_reviewed_transfer(root, &reviewed, || panic!("unselected")).is_err());
    system["selected"] = true.into();
    system["payload"]["checksum"] = "b".repeat(64).into();
    queue(&system);
    assert!(run_reviewed_transfer(root, &reviewed, || panic!("stale")).is_err());
    queue(&reviewed[0]);
    run_reviewed_transfer(root, &reviewed, || Ok(())).unwrap();
    for item in crate::read_update_queue(root)["items"].as_array().unwrap() {
        assert_eq!(item["state"], "complete");
    }
    assert!(run_reviewed_transfer(root, &reviewed, || panic!("already installed")).is_err());
}

#[test]
fn competing_transfers_have_one_worker_per_server() {
    use std::sync::mpsc::sync_channel;
    use std::time::Duration;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let (begin, begun) = sync_channel(0);
    let (done, finish) = sync_channel(1);
    std::thread::scope(|scope| {
        let first = scope.spawn(move || {
            run_server_transfer(root, &"a".repeat(64), || {
                begin.send(()).map_err(|error| error.to_string())?;
                finish
                    .recv_timeout(Duration::from_secs(10))
                    .map_err(|error| error.to_string())
            })
        });
        begun.recv_timeout(Duration::from_secs(10)).unwrap();
        let second = run_server_transfer(root, &"b".repeat(64), || panic!("duplicate transfer"));
        done.send(()).unwrap();
        assert!(second.unwrap_err().contains("already active"));
        first.join().unwrap().unwrap();
    });
    assert_eq!(crate::read_update_queue(root)["run"]["state"], "complete");
}
