use crate::*;
#[cfg(windows)]
pub fn run_scheduled_worker() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let root = args
        .windows(2)
        .find(|pair| pair[0] == "--root")
        .map(|pair| std::path::PathBuf::from(&pair[1]))
        .ok_or("missing --root")?;
    if root.is_dir() {
        let _ = shroudforge_logging::initialize(&root, false);
    }
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) => {
            let message = format!("could not resolve update worker installation: {error}");
            crate::telemetry::report_update_failure(
                &root,
                "update-queue",
                "update_queue_worker_start_failed",
                "resolve-root",
                &message,
            );
            return Err(message);
        }
    };
    let expected_token = args
        .windows(2)
        .find(|pair| pair[0] == "--run-id")
        .map(|pair| pair[1].as_str());
    let _profile = shroudforge_loader_config::client_profiles::acquire(&root, false)?;
    let worker_mutex_result = if expected_token.is_some() {
        wait_for_queue_worker_mutex(&root).map(Some)
    } else {
        acquire_queue_worker_mutex(&root)
    };
    let worker_mutex = match worker_mutex_result {
        Ok(worker_mutex) => worker_mutex,
        Err(error) => {
            let queue = read_update_queue_value(&root);
            let queue_owned_by_worker = expected_token.is_some_and(|token| {
                queue["run"]["state"] == "running"
                    && crate::update_queue_storage::update_queue_run_token(&queue["run"]).as_deref()
                        == Some(token)
            });
            if let Some(token) = expected_token.filter(|_| queue_owned_by_worker) {
                if record_queue_worker_failure(&root, token, &error).is_err() {
                    crate::telemetry::report_update_failure(
                        &root,
                        "update-queue",
                        "update_queue_worker_start_failed",
                        "lock",
                        &error,
                    );
                }
            } else {
                crate::telemetry::report_update_failure(
                    &root,
                    "update-queue",
                    "update_queue_worker_start_failed",
                    "lock",
                    &error,
                );
            }
            return Err(error);
        }
    };
    let Some(_worker_mutex) = worker_mutex else {
        let _ = shroudforge_logging::append(
            &root,
            'D',
            "updater",
            "A queue worker for this installation is already running",
        );
        return Ok(());
    };
    let initial_queue = read_update_queue_value(&root);
    if expected_token.is_some_and(|token| {
        initial_queue["run"]["state"] != "running"
            || crate::update_queue_storage::update_queue_run_token(&initial_queue["run"]).as_deref()
                != Some(token)
    }) {
        return Ok(());
    }
    let queue_result = (|| {
        let queue = read_update_queue_value(&root);
        if queue["run"]["state"] == "running" {
            return run_queue_with_failure_handling(&root);
        }

        // Old request files are imported by versioned jobs in the one update queue.
        // They are not processed by a second worker path.
        crate::maintenance_jobs::enqueue_before_update(&root)?;
        let queue = read_update_queue_value(&root);
        let ids = queue["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| item["kind"] == "maintenance" && item["state"] == "queued")
            .filter_map(|item| item["id"].as_str().map(str::to_owned))
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Ok(());
        }
        let updates = shroudforge_loader_config::paths::updates_dir(&root);
        let wait_for_game = updates.join("worker-queue.json").is_file();
        let wait_pid = std::fs::read(updates.join("worker-queue.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .and_then(|value| value["waitPid"].as_u64())
            .unwrap_or_default();
        crate::update_queue_storage::update_update_queue(&root, |queue| {
            if queue["run"]["state"] == "running" {
                return Err("the update queue is already running".into());
            }
            queue["run"] = serde_json::json!({
                "state": "running",
                "runId": crate::update_queue_storage::new_update_queue_run_id(),
                "waitForGame": wait_for_game,
                "waitPid": wait_pid,
                "showWindow": false,
                "itemIds": ids,
                "activeItemId": null,
                "installing": false,
                "startedAt": std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            });
            Ok(())
        })?;
        run_queue_with_failure_handling(&root)
    })();

    let completed_queue = read_update_queue_value(&root);
    if let Err(error) = &queue_result
        && completed_queue["run"]["state"] != "error"
    {
        crate::telemetry::report_update_failure(
            &root,
            "update-queue",
            "update_queue_worker_failed",
            "worker",
            error,
        );
    }
    let completed_token =
        crate::update_queue_storage::update_queue_run_token(&completed_queue["run"]);
    drop(_worker_mutex);
    let uninstall_selected = completed_queue["run"]["itemIds"]
        .as_array()
        .is_some_and(|ids| {
            ids.iter().filter_map(serde_json::Value::as_str).any(|id| {
                completed_queue["items"].as_array().is_some_and(|items| {
                    items.iter().any(|item| {
                        item["id"].as_str() == Some(id)
                            && item["kind"] == "installer"
                            && item["operation"] == "uninstall"
                    })
                })
            })
        });
    if !uninstall_selected && let Err(error) = run_installed_post_install_maintenance(&root) {
        let recorded = crate::update_queue_storage::update_update_queue(&root, |queue| {
            if queue["run"]["state"] != "running"
                && crate::update_queue_storage::update_queue_run_token(&queue["run"])
                    == completed_token
            {
                queue["run"]["state"] = "error".into();
                queue["run"]["error"] = format!("Post-install migration failed: {error}").into();
                scheduled::write_status(
                    &root,
                    "error",
                    &format!("Post-install migration failed: {error}"),
                );
                return Ok(true);
            }
            Ok(false)
        })
        .unwrap_or(false);
        if recorded {
            crate::telemetry::report_update_failure(
                &root,
                "updater-maintenance",
                "updater_migration_failed",
                "post-install-maintenance",
                &error,
            );
            shroudforge_logging::write_activity(
                &root,
                "Updates",
                "Post-install migration",
                "Failed",
                Some(&error),
                "error",
            );
        }
    }
    {
        let final_queue = read_update_queue_value(&root);
        if crate::update_queue_storage::update_queue_run_token(&final_queue["run"])
            == completed_token
        {
            restart_desktop_after_system_update(&root, &final_queue, completed_token.as_deref());
        }
    }
    queue_result
}

#[cfg(windows)]
fn restart_desktop_after_system_update(
    root: &std::path::Path,
    queue: &serde_json::Value,
    expected_token: Option<&str>,
) {
    let run = &queue["run"];
    if !matches!(
        run["state"].as_str(),
        Some("complete" | "error" | "cancelled")
    ) {
        return;
    }
    let Some(target) = run["restartDesktopTarget"].as_str() else {
        return;
    };
    if !matches!(target, "client" | "server") {
        record_desktop_restart_failure(
            root,
            expected_token,
            &format!("The saved desktop restart target is invalid: {target}"),
        );
        return;
    }
    let run_ids = run["itemIds"].as_array();
    let completed_system_update = run_ids.is_some_and(|ids| {
        ids.iter().filter_map(serde_json::Value::as_str).any(|id| {
            queue["items"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(queue["history"].as_array().into_iter().flatten())
                .any(|item| {
                    item["id"].as_str() == Some(id)
                        && item["state"] == "complete"
                        && (item["kind"] == "system"
                            || (item["kind"] == "installer"
                                && item["operation"] == "install-latest"))
                })
        })
    });
    if !completed_system_update && run["state"] != "error" && run["state"] != "cancelled" {
        return;
    }
    let executable = shroudforge_loader_config::paths::loader_executable(root);
    if !executable.is_file() {
        record_desktop_restart_failure(
            root,
            expected_token,
            &format!(
                "The update was installed, but the Modloader executable is missing: {}",
                executable.display()
            ),
        );
        return;
    }
    use std::os::windows::process::CommandExt;
    match std::process::Command::new(&executable)
        .args(["--module-ui", "--desktop", "--root"])
        .arg(root)
        .arg("--target")
        .arg(target)
        .creation_flags(0x08000000)
        .spawn()
    {
        Ok(child) => {
            let details = format!(
                "Started the desktop Modloader for the {target} installation (PID {}).",
                child.id()
            );
            let _ = shroudforge_logging::append(root, 'I', "updater", &details);
            shroudforge_logging::write_activity(
                root,
                "Updates",
                "Restart desktop Modloader",
                "Started",
                Some(&details),
                "info",
            );
        }
        Err(error) => record_desktop_restart_failure(
            root,
            expected_token,
            &format!(
                "The update was installed, but ShroudForge could not be opened again: {error}"
            ),
        ),
    }
}

#[cfg(windows)]
fn record_desktop_restart_failure(
    root: &std::path::Path,
    expected_token: Option<&str>,
    message: &str,
) {
    crate::telemetry::report_update_failure(
        root,
        "system-updater",
        "shroudforge_update_restart_failed",
        "restart",
        message,
    );
    let _ = shroudforge_logging::append(root, 'E', "updater", message);
    shroudforge_logging::write_activity(
        root,
        "Updates",
        "Restart desktop Modloader",
        "Failed",
        Some(message),
        "error",
    );
    let message = message.to_owned();
    let _ = crate::update_queue_storage::update_update_queue(root, |queue| {
        if matches!(
            queue["run"]["state"].as_str(),
            Some("complete" | "error" | "cancelled")
        ) && crate::update_queue_storage::update_queue_run_token(&queue["run"]).as_deref()
            == expected_token
        {
            queue["run"]["restartError"] = message.into();
        }
        Ok(())
    });
}

#[cfg(windows)]
fn run_installed_post_install_maintenance(root: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::{io::Write, process::Stdio};

    let executable = shroudforge_loader_config::paths::updater_executable(root);
    if !executable.is_file() && crate::scheduled::desktop_worker_active() {
        return crate::maintenance_jobs::run_after_install(root);
    }
    if !executable.is_file() {
        return Err(format!(
            "installed updater executable is missing: {}",
            executable.display()
        ));
    }
    let request = serde_json::to_vec(&serde_json::json!({
        "command": "run-post-install-maintenance"
    }))
    .map_err(|error| format!("could not encode post-install maintenance request: {error}"))?;
    let mut child = std::process::Command::new(&executable)
        .args(["--request", "--root"])
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|error| format!("could not start the installed updater: {error}"))?;
    child
        .stdin
        .take()
        .ok_or("installed updater request stdin is unavailable")?
        .write_all(&request)
        .map_err(|error| format!("could not send post-install maintenance request: {error}"))?;
    let output = child
        .wait_with_output()
        .map_err(|error| format!("could not read post-install maintenance result: {error}"))?;
    let response: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("installed updater returned an invalid response: {error}"))?;
    if !output.status.success() || response["ok"] != true {
        return Err(response["error"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| {
                "installed updater could not finish post-install maintenance".into()
            }));
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) use shroudforge_loader_config::update_queue_lock::{
    QueueWorkerMutex, acquire_queue_worker_mutex, wait_for_queue_worker_mutex,
};

#[cfg(windows)]
fn run_queue_with_failure_handling(root: &std::path::Path) -> Result<(), String> {
    let token =
        crate::update_queue_storage::update_queue_run_token(&read_update_queue_value(root)["run"])
            .ok_or("update queue run has no identity")?;
    match run_update_queue(root) {
        Ok(()) => Ok(()),
        Err(error) if error == "UPDATE_CANCELLED" => {
            crate::finish_cancelled_queue::finish_cancelled_queue(root, &token)
        }
        Err(error) => {
            if read_update_queue_value(root)["run"]["state"] != "running" {
                return Ok(());
            }
            record_queue_worker_failure(root, &token, &error)
        }
    }
}

pub(crate) fn record_queue_worker_failure(
    root: &std::path::Path,
    expected_token: &str,
    error: &str,
) -> Result<(), String> {
    let message = error.to_owned();
    let recorded = crate::update_queue_storage::update_update_queue(root, |queue| {
        if queue["run"]["state"] != "running"
            || crate::update_queue_storage::update_queue_run_token(&queue["run"]).as_deref()
                != Some(expected_token)
        {
            return Ok(false);
        }
        let ids = queue["run"]["itemIds"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for id in ids.iter().filter_map(serde_json::Value::as_str) {
            let failed = if let Some(item) = queue["items"]
                .as_array_mut()
                .and_then(|items| items.iter_mut().find(|item| item["id"] == id))
            {
                if matches!(
                    item["state"].as_str(),
                    Some("complete" | "cancelled" | "error" | "awaitingDesktop")
                ) {
                    false
                } else {
                    item["state"] = "error".into();
                    item["message"] = message.clone().into();
                    true
                }
            } else {
                false
            };
            if failed {
                crate::set_update_item_state::record_finished_item(queue, id)?;
            }
        }
        queue["run"]["activeItemId"] = serde_json::Value::Null;
        queue["run"]["state"] = serde_json::Value::String("error".into());
        queue["run"]["error"] = serde_json::Value::String(message.clone());
        queue["run"]["installing"] = serde_json::Value::Bool(false);
        queue["run"]["cancelable"] = serde_json::Value::Bool(false);
        queue["run"]["finishedAt"] = serde_json::json!(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        );
        Ok(true)
    })?;
    if !recorded {
        return Ok(());
    }
    let queue = crate::update_queue_storage::read_update_queue_value(root);
    let run_ids = queue["run"]["itemIds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .collect::<std::collections::HashSet<_>>();
    let failed_items = queue["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| {
            item["state"] == "error" && item["id"].as_str().is_some_and(|id| run_ids.contains(id))
        })
        .take(16)
        .cloned()
        .collect::<Vec<_>>();
    if failed_items.is_empty() {
        crate::telemetry::report_update_failure(
            root,
            "update-queue",
            "update_queue_worker_failed",
            "worker",
            error,
        );
    } else {
        for item in &failed_items {
            crate::telemetry::report_queue_item_failure(root, item, "worker", error);
        }
    }
    scheduled::write_status(root, "error", error);
    shroudforge_logging::write_activity(
        root,
        "Updates",
        "Run update queue",
        "Failed",
        Some(error),
        "error",
    );
    Ok(())
}
#[cfg(windows)]
pub fn run_module() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let root = args
        .windows(2)
        .find(|pair| pair[0] == "--root")
        .map(|pair| std::path::PathBuf::from(&pair[1]))
        .or_else(|| {
            if args.len() != 1 {
                return None;
            }
            std::env::current_exe()
                .ok()?
                .parent()?
                .parent()
                .map(std::path::Path::to_path_buf)
        });
    if let Some(root) = root {
        let expected_token = args
            .windows(2)
            .find(|pair| pair[0] == "--run-id")
            .map(|pair| pair[1].clone())
            .or_else(|| {
                crate::update_queue_storage::update_queue_run_token(
                    &read_update_queue_value(&root)["run"],
                )
            });
        match windows::hand_off_installed_process(&root) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => {
                if args.iter().any(|argument| argument == "--run-queue") {
                    // A duplicate or delayed handoff must not fail a worker that
                    // already owns this installation, or a later run.
                    let _failure_lease = wait_for_queue_worker_mutex(&root)?;
                    let Some(expected_token) = expected_token else {
                        return Err(error);
                    };
                    return match record_queue_worker_failure(&root, &expected_token, &error) {
                        Ok(()) => Ok(()),
                        Err(record_error) => Err(format!(
                            "could not start the independent updater worker: {error}. Could not record this failure in the update queue: {record_error}"
                        )),
                    };
                }
                return Err(error);
            }
        }
    }
    if args
        .iter()
        .any(|argument| argument == "--purge-shroudforge-data")
    {
        let root = args
            .windows(2)
            .find(|pair| pair[0] == "--root")
            .map(|pair| std::path::PathBuf::from(&pair[1]))
            .ok_or("missing --root")?;
        let wait_pid = args
            .windows(2)
            .find(|pair| pair[0] == "--wait-pid")
            .and_then(|pair| pair[1].parse::<u32>().ok())
            .ok_or("missing or invalid --wait-pid")?;
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        return windows::run_shroudforge_data_purge_worker(&root, wait_pid, &executable);
    }
    if args.iter().any(|arg| arg == "--restore-gamefiles-worker") {
        let root = args
            .windows(2)
            .find(|pair| pair[0] == "--root")
            .map(|pair| std::path::PathBuf::from(&pair[1]))
            .ok_or("missing --root")?;
        return windows::restore_gamefiles_worker(&root);
    }
    if args.iter().any(|a| a == "--run-queue") {
        return run_scheduled_worker();
    }
    if args.iter().any(|a| a == "--open-window") {
        let root = args
            .windows(2)
            .find(|pair| pair[0] == "--root")
            .map(|pair| std::path::PathBuf::from(&pair[1]))
            .ok_or("missing --root")?;
        return run_updater_window(root);
    }
    if args.len() == 1 {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let root = executable
            .parent()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
            .filter(|root| crate::installation::is_game_root(root));
        return match root {
            Some(root) => run_updater_window(root),
            None => crate::ui::host::window::run(None),
        };
    }
    windows::run()
}

#[cfg(windows)]
fn run_updater_window(root: std::path::PathBuf) -> Result<(), String> {
    if crate::installation::is_game_root(&root) {
        let _ = crate::run_request(
            &root,
            &serde_json::json!({"command":"run-post-install-maintenance"}),
        );
    }
    crate::ui::host::window::run(Some(root))
}

#[cfg(not(windows))]
pub fn run_module() -> Result<(), String> {
    Err("ShroudForge updater is available on Windows only".into())
}
