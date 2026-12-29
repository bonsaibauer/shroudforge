use crate::update_queue_storage::update_update_queue;

pub(crate) fn set_update_item_state(
    root: &std::path::Path,
    id: &str,
    state: &str,
    message: Option<&str>,
) -> Result<(), String> {
    set_update_items_state(root, &[id], state, message)
}

pub(crate) fn set_update_items_state(
    root: &std::path::Path,
    ids: &[&str],
    state: &str,
    message: Option<&str>,
) -> Result<(), String> {
    let changes = update_update_queue(root, |queue| {
        let run_id = queue["run"]["runId"].clone();
        let mut changes = Vec::new();
        for id in ids {
            let item = queue["items"]
                .as_array_mut()
                .and_then(|items| {
                    items
                        .iter_mut()
                        .find(|item| item["id"].as_str() == Some(id))
                })
                .ok_or_else(|| format!("update queue item '{id}' disappeared"))?;
            if item["runId"].is_null() {
                item["runId"] = run_id.clone();
            }
            let current_state = item["state"].as_str().unwrap_or("unknown");
            if current_state != state {
                changes.push((*id, current_state.to_owned()));
            }
            item["state"] = state.into();
            if state == "awaitingDesktop" {
                item["selected"] = false.into();
                item["progress"] = serde_json::Value::Null;
            }
            item["message"] = message.map_or(serde_json::Value::Null, serde_json::Value::from);
            if matches!(state, "complete" | "error" | "cancelled") {
                record_finished_item(queue, id)?;
            }
        }
        Ok(changes)
    })?;
    for (id, previous_state) in changes {
        let _ = shroudforge_logging::append(
            root,
            match state {
                "error" => 'E',
                "cancelled" => 'W',
                _ => 'I',
            },
            "updater",
            &format!("Update queue item {id}: {previous_state} -> {state}"),
        );
    }
    Ok(())
}

pub fn set_active_queue_item_state(
    root: &std::path::Path,
    id: &str,
    state: &str,
    message: Option<&str>,
) -> Result<(), String> {
    if id.is_empty() {
        return Ok(());
    }
    set_update_item_state(root, id, state, message)?;
    Ok(())
}

pub(crate) fn record_finished_item(queue: &mut serde_json::Value, id: &str) -> Result<(), String> {
    let item = queue["items"]
        .as_array_mut()
        .and_then(|items| items.iter_mut().find(|item| item["id"] == id))
        .ok_or("finished queue item disappeared")?;
    item["selected"] = false.into();
    item["finishedAt"] = serde_json::json!(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    );
    let mut finished = item.clone();
    if let Some(payload) = finished["payload"].as_object_mut() {
        payload.remove("provider");
    }
    if !queue["history"].is_array() {
        queue["history"] = serde_json::json!([]);
    }
    let history = queue["history"].as_array_mut().unwrap();
    if !history.iter().any(|previous| {
        previous["id"] == finished["id"]
            && previous["runId"] == finished["runId"]
            && previous["finishedAt"] == finished["finishedAt"]
    }) {
        history.push(finished);
    }
    if history.len() > 200 {
        history.drain(..history.len() - 200);
    }
    Ok(())
}

pub(crate) struct QueueDownloadProgress<'a> {
    root: &'a std::path::Path,
    id: Option<&'a str>,
    run_id: serde_json::Value,
    started: std::time::Instant,
    published: Option<std::time::Instant>,
}

// Keep the resolved display version in the existing queue/history, including
// Discover installs that selected the latest release without a version ID.
pub(crate) fn record_catalog_version(
    root: &std::path::Path,
    id: &str,
    project_id: &str,
    version_id: &str,
    version: &str,
) -> Result<(), String> {
    if id.is_empty() {
        return Ok(());
    }
    crate::update_queue_storage::update_update_queue(root, |queue| {
        if let Some(item) = queue["items"].as_array_mut().and_then(|items| {
            items
                .iter_mut()
                .find(|item| item["id"] == id && item["payload"]["projectId"] == project_id)
        }) {
            if item["payload"]["versionId"].is_null() || item["payload"]["versionId"] == version_id
            {
                item["payload"]["versionId"] = version_id.into();
                if item["version"].as_str().is_none_or(str::is_empty) {
                    item["version"] = version.into();
                }
            }
        }
        Ok(())
    })
}

impl<'a> QueueDownloadProgress<'a> {
    pub(crate) fn new(root: &'a std::path::Path, id: Option<&'a str>) -> Self {
        let run_id = if id.is_some() {
            crate::update_queue_storage::read_update_queue_value(root)["run"]["runId"].clone()
        } else {
            serde_json::Value::Null
        };
        Self {
            root,
            id,
            run_id,
            started: std::time::Instant::now(),
            published: None,
        }
    }
    pub(crate) fn publish(
        &mut self,
        received: u64,
        total: Option<u64>,
        finished: bool,
    ) -> Result<(), String> {
        let Some(id) = self.id else { return Ok(()) };
        if !finished
            && self
                .published
                .is_some_and(|time| time.elapsed() < std::time::Duration::from_millis(250))
        {
            return Ok(());
        }
        let speed = (received as f64 / self.started.elapsed().as_secs_f64().max(0.001)) as u64;
        crate::update_queue_storage::update_update_queue(self.root, |queue| {
            if queue["run"]["runId"] != self.run_id || queue["run"]["state"] != "running" {
                return Ok(());
            }
            if let Some(item) = queue["items"]
                .as_array_mut()
                .and_then(|items| items.iter_mut().find(|item| item["id"] == id))
            {
                item["progress"] = serde_json::json!({"downloadedBytes":received,"totalBytes":total,"bytesPerSecond":speed});
            }
            Ok(())
        })?;
        self.published = Some(std::time::Instant::now());
        Ok(())
    }
}
