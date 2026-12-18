use crate::update_queue_storage::{try_read_update_queue_value, update_update_queue};
use serde_json::Value;
use std::path::Path;

/// Called once by the newly started desktop, never by its queue worker.
pub fn verify_desktop_update(root: &Path, bridge_handoff: bool) -> Result<(), String> {
    let Some(&(version, build, _)) = crate::DESKTOP_VERSION.get() else {
        return Ok(());
    };
    verify_pending(root, version, build, bridge_handoff)
}

fn verify_pending(
    root: &Path,
    version: &str,
    build: u64,
    bridge_handoff: bool,
) -> Result<(), String> {
    let snapshot = try_read_update_queue_value(root)?;
    let items = snapshot["items"].as_array().ok_or("Missing update queue")?;
    // The bridge recorded success at installer launch. Only revisit its latest
    // handoff during import, never on unrelated future desktop launches.
    let bridge = items
        .iter()
        .filter(|item| {
            bridge_handoff
                && item["operation"] == "desktop-install"
                && item["state"] == "complete"
                && item["payload"]["desktopInstaller"]["version"] == item["version"]
        })
        .max_by_key(|item| item["finishedAt"].as_u64());
    for pending in items
        .iter()
        .filter(|item| item["state"] == "awaitingDesktop")
        .chain(bridge)
    {
        let legacy = pending["operation"] == "desktop-install";
        let id = pending["id"].as_str().ok_or("Missing desktop queue ID")?;
        let target = pending["version"].as_str().unwrap_or_default();
        let desktop_matches = crate::parse_release_tag(target)
            .is_ok_and(|(base, number)| base == version.trim_start_matches('v') && number == build);
        let installed = crate::installed_release(root);
        let matches = desktop_matches
            && (!legacy
                || (shroudforge_loader_config::desktop::managed_client(root)
                    && installed.version == version.trim_start_matches('v')
                    && installed.build == build
                    && crate::missing_required_files(root).is_empty()));
        if legacy && desktop_matches && !matches {
            update_update_queue(root, |queue| {
                if let Some(item) = queue["items"]
                    .as_array_mut()
                    .into_iter()
                    .flatten()
                    .find(|item| **item == *pending)
                {
                    item["state"] = "awaitingDesktop".into();
                    item["message"] =
                        "Desktop installed. The client runtime installation is still pending."
                            .into();
                }
                Ok(())
            })?;
            continue;
        }
        let message = if matches {
            format!("Verified ShroudForge Desktop {target}")
        } else {
            format!(
                "Expected ShroudForge Desktop {target}, started {version} build {build}. Check the installer and retry."
            )
        };
        let state = if matches { "complete" } else { "error" };
        let recorded = update_update_queue(root, |queue| {
            let Some(item) = queue["items"]
                .as_array_mut()
                .into_iter()
                .flatten()
                .find(|item| **item == *pending)
            else {
                return Ok(false);
            };
            item["state"] = state.into();
            item["message"] = message.clone().into();
            if legacy {
                if let Some(record) = queue["history"]
                    .as_array_mut()
                    .into_iter()
                    .flatten()
                    .find(|record| record["id"] == id && record["runId"] == pending["runId"])
                {
                    record["state"] = state.into();
                    record["message"] = message.clone().into();
                }
            } else {
                crate::set_update_item_state::record_finished_item(queue, id)?;
            }
            // Post-install maintenance or another run may already own the global status.
            if queue["run"]["state"] == pending["state"]
                && queue["run"]["runId"] == pending["runId"]
            {
                queue["run"]["state"] = state.into();
                queue["run"]["error"] = if matches {
                    Value::Null
                } else {
                    message.clone().into()
                };
                queue["run"]["finishedAt"] = serde_json::json!(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs()
                );
                crate::write_update_status::write_status_with_version(
                    root,
                    if matches { "installed" } else { "error" },
                    &message,
                    Some(target),
                );
            }
            Ok(true)
        })?;
        if recorded {
            let _ = shroudforge_logging::append(
                root,
                if matches { 'I' } else { 'E' },
                "updater",
                &message,
            );
        }
    }
    Ok(())
}

#[test]
fn desktop_verification_requires_exact_build_and_preserves_a_newer_run() {
    use serde_json::json;
    for (version, build, expected, newer_run) in [
        ("2.4.0", 73, "complete", false),
        ("2.4.0", 72, "error", false),
        ("2.3.9", 73, "error", false),
        ("2.4.0", 73, "complete", true),
    ] {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path();
        update_update_queue(root, |queue| {
            queue["items"] = json!([{"id":"desktop","runId":"original","kind":"system",
                "version":"v2.4.0-dev.73","state":"awaitingDesktop","selected":false}]);
            queue["run"] = if newer_run {
                json!({"runId":"other","state":"running"})
            } else {
                json!({"runId":"original","state":"awaitingDesktop"})
            };
            Ok(())
        })
        .unwrap();
        verify_pending(root, version, build, false).unwrap();
        verify_pending(root, version, build, false).unwrap();
        let queue = try_read_update_queue_value(root).unwrap();
        assert_eq!(queue["items"][0]["state"], expected);
        assert_eq!(
            queue["run"]["state"],
            if newer_run { "running" } else { expected }
        );
        assert_eq!(queue["history"].as_array().unwrap().len(), 1);
        assert_eq!(queue["history"][0]["state"], expected);
    }
}

#[test]
fn bridge_success_is_rechecked_only_when_importing_its_handoff() {
    use serde_json::json;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    update_update_queue(root, |queue| {
        let item = json!({"id":"bridge","runId":"original","kind":"installer",
            "operation":"desktop-install","version":"2.4.0-dev.73","state":"complete",
            "payload":{"desktopInstaller":{"version":"2.4.0-dev.73"}}});
        queue["items"] = json!([item]);
        queue["history"] = queue["items"].clone();
        queue["run"] = json!({"runId":"original","state":"complete"});
        Ok(())
    })
    .unwrap();
    verify_pending(root, "2.4.0", 72, false).unwrap();
    assert_eq!(
        try_read_update_queue_value(root).unwrap()["items"][0]["state"],
        "complete"
    );
    verify_pending(root, "2.4.0", 72, true).unwrap();
    let queue = try_read_update_queue_value(root).unwrap();
    assert_eq!(queue["items"][0]["state"], "error");
    assert_eq!(queue["history"][0]["state"], "error");
    assert_eq!(queue["history"].as_array().unwrap().len(), 1);
    assert_eq!(queue["run"]["state"], "error");
}
