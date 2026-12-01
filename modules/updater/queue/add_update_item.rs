use crate::update_queue_storage::update_update_queue;

pub(crate) fn enqueue_update_item(
    root: &std::path::Path,
    item: serde_json::Value,
) -> Result<bool, String> {
    let id = item["id"]
        .as_str()
        .ok_or("update queue item has no ID")?
        .to_owned();
    update_update_queue(root, |queue| {
        // Repeated Install clicks cannot replace work owned by an active run,
        // including an item which has finished while other items are waiting.
        let owned = queue["run"]["state"] == "running"
            && queue["run"]["itemIds"]
                .as_array()
                .is_some_and(|ids| ids.iter().any(|value| value == &id));
        let items = queue["items"]
            .as_array_mut()
            .ok_or("update queue has an invalid items list")?;
        let existing_index = items
            .iter()
            .position(|existing| existing["id"].as_str() == Some(&id));
        if owned && existing_index.is_none() {
            return Err("an item owned by the running queue is missing".into());
        }
        if let Some(index) = existing_index
            && (owned
                || !matches!(
                    items[index]["state"].as_str(),
                    Some("complete" | "error" | "cancelled")
                ))
        {
            if item["payload"]["versionId"].is_string()
                && items[index]["payload"]["versionId"] != item["payload"]["versionId"]
            {
                return Err("another version of this package is already queued. Finish or remove it before selecting a different version".into());
            }
            return Ok(false);
        }
        if item["kind"] == "installer" && item["operation"] == "uninstall" {
            for existing in items
                .iter_mut()
                .filter(|existing| existing["kind"] != "maintenance")
            {
                existing["selected"] = serde_json::Value::Bool(false);
            }
        }
        if let Some(existing_index) = existing_index {
            items[existing_index] = item;
        } else {
            items.push(item);
        }
        Ok(true)
    })
}
