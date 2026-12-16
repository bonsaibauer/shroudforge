pub(crate) fn hotkey_result(
    result: Result<shroudforge_package::HotkeyAssessment, String>,
    request_id: &str,
) -> (serde_json::Value, Option<String>) {
    match result {
        Ok(shroudforge_package::HotkeyAssessment::Allowed) => (
            serde_json::json!({ "requestId": request_id, "allowed": true }),
            None,
        ),
        Ok(shroudforge_package::HotkeyAssessment::Confirm(key)) => (
            serde_json::json!({
                "requestId": request_id,
                "allowed": true,
                "confirmation": key,
            }),
            None,
        ),
        Ok(shroudforge_package::HotkeyAssessment::Cancel) => (
            serde_json::json!({
                "requestId": request_id,
                "allowed": false,
                "cancelled": true,
            }),
            None,
        ),
        Err(error) => (
            serde_json::json!({ "requestId": request_id, "allowed": false }),
            Some(error),
        ),
    }
}
