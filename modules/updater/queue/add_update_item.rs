use crate::update_queue_storage::update_update_queue;

pub(crate) fn enqueue_update_item(
    root: &std::path::Path,
    mut item: serde_json::Value,
) -> Result<bool, String> {
    let _lease = shroudforge_loader_config::client_profiles::acquire(root, false)?;
    bind_profile(root, &mut item)?;
    update_update_queue(root, |queue| insert_update_item(queue, item))
}

pub(crate) fn bind_profile(
    root: &std::path::Path,
    item: &mut serde_json::Value,
) -> Result<(), String> {
    if matches!(item["kind"].as_str(), Some("mod" | "modpack"))
        && root.join("enshrouded.exe").is_file()
    {
        item["payload"]["clientProfile"] = shroudforge_loader_config::client_profiles::identity(
            &shroudforge_loader_config::config::read_loader(root)?,
        );
    }
    Ok(())
}

pub(crate) fn check_profile(
    root: &std::path::Path,
    item: &serde_json::Value,
) -> Result<(), String> {
    if !matches!(item["kind"].as_str(), Some("mod" | "modpack"))
        || !root.join("enshrouded.exe").is_file()
    {
        return Ok(());
    }
    let active = shroudforge_loader_config::client_profiles::identity(
        &shroudforge_loader_config::config::read_loader(root)?,
    );
    let bound = item["payload"]
        .get("clientProfile")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({"id":"default","revision":0}));
    if active != bound {
        return Err("The client profile changed after this mod task was queued. Remove the task and queue it again in the intended profile.".into());
    }
    Ok(())
}

pub(crate) fn insert_update_item(
    queue: &mut serde_json::Value,
    item: serde_json::Value,
) -> Result<bool, String> {
    let id = item["id"]
        .as_str()
        .ok_or("update queue item has no ID")?
        .to_owned();
    // Repeated Install clicks cannot replace work owned by an active run,
    // including an item which has finished while other items are waiting.
    let owned_by_run = |id: &serde_json::Value| {
        queue["run"]["state"] == "running"
            && queue["run"]["itemIds"]
                .as_array()
                .is_some_and(|ids| ids.contains(id))
    };
    let pending = |item: &serde_json::Value| {
        !matches!(
            item["state"].as_str(),
            Some("complete" | "error" | "cancelled")
        )
    };
    let owned = owned_by_run(&item["id"]);
    if is_release_task(&item)
        && queue["items"].as_array().is_some_and(|items| {
            items.iter().any(|existing| {
                existing["id"] != id
                    && is_release_task(existing)
                    && (existing["payload"]["desktopOnly"] == true)
                        == (item["payload"]["desktopOnly"] == true)
                    && same_release(existing, &item)
                    && (pending(existing) || owned_by_run(&existing["id"]))
            })
        })
    {
        return Err("A ShroudForge installation task for this release is already queued.".into());
    }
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
        && (owned || pending(&items[index]))
    {
        if item["payload"]["clientProfile"] != items[index]["payload"]["clientProfile"] {
            return Err("This package is already queued for another client profile. Remove the old task before queueing it again.".into());
        }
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
}

fn is_release_task(item: &serde_json::Value) -> bool {
    item["kind"] == "system"
        || (item["kind"] == "installer"
            && matches!(
                item["operation"].as_str(),
                Some("install-latest" | "migrate-legacy")
            ))
}

fn same_release(left: &serde_json::Value, right: &serde_json::Value) -> bool {
    (left["version"].is_string() && left["version"] == right["version"])
        || (left["payload"]["baseVersion"].is_string()
            && left["payload"]["baseVersion"] == right["payload"]["baseVersion"]
            && left["payload"]["build"].is_u64()
            && left["payload"]["build"] == right["payload"]["build"])
}

#[test]
fn repair_and_update_for_the_same_build_share_the_queue_lock() {
    use serde_json::json;
    let update = json!({
        "id":"system:1.9.0-build.12","version":"1.9.0-build.12","kind":"system",
        "state":"queued","payload":{"baseVersion":"1.9.0","build":12}
    });
    let repair = json!({
        "id":"installer:install-latest:1.9.0-build.12","version":"1.9.0-build.12",
        "kind":"installer","operation":"install-latest","state":"queued",
        "payload":{"baseVersion":"1.9.0","build":12}
    });
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let ready = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let update_request = scope.spawn(|| {
            ready.wait();
            enqueue_update_item(root, update)
        });
        ready.wait();
        let repair_result = enqueue_update_item(root, repair);
        let update_result = update_request.join().unwrap();
        let (accepted, rejected) = if repair_result.is_ok() {
            (repair_result, update_result)
        } else {
            (update_result, repair_result)
        };
        assert!(accepted.unwrap());
        assert!(rejected.unwrap_err().contains("already queued"));
    });
    let queue = crate::update_queue_storage::try_read_update_queue_value(root).unwrap();
    assert_eq!(queue["items"].as_array().unwrap().len(), 1);
}

#[test]
fn legacy_migration_and_installation_for_the_same_release_share_the_queue_lock() {
    use serde_json::json;

    let mut queue = json!({"items":[],"run":{"state":"idle"}});
    let migration = json!({
        "id":"installer:migrate-legacy:1.9.0-build.12",
        "version":"1.9.0-build.12",
        "kind":"installer",
        "operation":"migrate-legacy",
        "state":"queued",
        "payload":{"baseVersion":"1.9.0","build":12,"migrateLegacy":true}
    });
    let installation = json!({
        "id":"installer:install-latest:1.9.0-build.12",
        "version":"1.9.0-build.12",
        "kind":"installer",
        "operation":"install-latest",
        "state":"queued",
        "payload":{"baseVersion":"1.9.0","build":12}
    });

    assert!(insert_update_item(&mut queue, migration).unwrap());
    assert!(
        insert_update_item(&mut queue, installation)
            .unwrap_err()
            .contains("already queued")
    );
    assert_eq!(queue["items"].as_array().unwrap().len(), 1);
}
