use shroudforge_logging::DiagnosticCategory;
use std::path::Path;

pub(crate) fn report_update_failure(
    root: &Path,
    component: &'static str,
    code: &'static str,
    phase: &'static str,
    error: &str,
) {
    if error == "UPDATE_CANCELLED" || expected_environment_failure(error) {
        return;
    }
    let phase = shroudforge_logging::diagnostic_phase()
        .filter(|step| *step != "request-started")
        .unwrap_or(phase);
    shroudforge_logging::diagnostic_step('E', phase);
    shroudforge_logging::capture_diagnostic_error_with_summary(
        root,
        DiagnosticCategory::UpdateFailures,
        "updater",
        component,
        code,
        phase,
        failure_summary(error),
    );
}

pub(crate) fn report_queue_item_failure(
    root: &Path,
    item: &serde_json::Value,
    phase: &'static str,
    error: &str,
) {
    let operation = item["operation"].as_str().unwrap_or_default();
    let (component, code) = match item["kind"].as_str() {
        Some("mod") => ("mod-package-updater", "mod_package_update_failed"),
        Some("modpack") => ("modpack-updater", "modpack_update_failed"),
        Some("schematic") => ("schematic-updater", "schematic_update_failed"),
        Some("system") => ("system-updater", "shroudforge_update_failed"),
        Some("installer") if matches!(operation, "install-latest" | "migrate-legacy") => {
            ("system-updater", "shroudforge_install_failed")
        }
        Some("installer") if operation == "uninstall" => {
            ("system-updater", "shroudforge_uninstall_failed")
        }
        Some("maintenance") => ("updater-maintenance", "updater_migration_failed"),
        _ => ("update-queue", "queued_update_failed"),
    };
    if item["kind"] == "mod"
        && let Some(mod_id) = item["payload"]["modId"].as_str()
    {
        shroudforge_logging::diagnostic_mod_failure(mod_id);
    }
    report_update_failure(root, component, code, phase, error);
}

pub(crate) fn report_request_failure(
    root: &Path,
    command: &str,
    request: &serde_json::Value,
    error: &str,
) {
    let (component, code, phase) = match command {
        "check-system-update" => (
            "system-update-check",
            "shroudforge_update_check_failed",
            "check",
        ),
        "check-mod-updates" => ("mod-update-check", "mod_update_check_failed", "check"),
        "check-schematic-updates" => (
            "schematic-update-check",
            "schematic_update_check_failed",
            "check",
        ),
        "check-modpack-updates" => (
            "modpack-update-check",
            "modpack_update_check_failed",
            "check",
        ),
        "update-mod" => ("mod-package-updater", "mod_update_request_failed", "queue"),
        "update-schematic" => (
            "schematic-updater",
            "schematic_update_request_failed",
            "queue",
        ),
        "update-modpack" => ("modpack-updater", "modpack_update_request_failed", "queue"),
        "install-mod" | "install-mods" => match request["contentType"].as_str() {
            Some("schematic") => (
                "schematic-updater",
                "schematic_install_request_failed",
                "queue",
            ),
            Some("modpack") => ("modpack-updater", "modpack_install_request_failed", "queue"),
            _ => ("mod-package-updater", "mod_install_request_failed", "queue"),
        },
        "install-system-update"
        | "install-staged-update"
        | "queue-latest-installation"
        | "prepare-desktop-migration" => (
            "system-updater",
            "shroudforge_update_request_failed",
            "queue",
        ),
        "start-update-queue" => ("update-queue", "update_queue_start_failed", "queue-start"),
        _ => return,
    };
    if command == "update-mod"
        && let Some(mod_id) = request["modId"].as_str()
    {
        shroudforge_logging::diagnostic_mod_failure(mod_id);
    }
    report_update_failure(root, component, code, phase, error);
}

pub(crate) fn report_request_result(root: &Path, command: &str, result: &serde_json::Value) {
    let Some(failed) = result.get("failed").and_then(serde_json::Value::as_u64) else {
        return;
    };
    if failed == 0 {
        return;
    }
    let (component, code) = match command {
        "check-mod-updates" => ("mod-update-check", "mod_update_check_failed"),
        "check-schematic-updates" => ("schematic-update-check", "schematic_update_check_failed"),
        "check-modpack-updates" => ("modpack-update-check", "modpack_update_check_failed"),
        _ => return,
    };
    report_update_failure(
        root,
        component,
        code,
        "check",
        "one or more catalog update checks failed",
    );
}

fn failure_summary(error: &str) -> &'static str {
    let error = error.to_ascii_lowercase();
    if error.contains("timed out") || error.contains("timeout") {
        "A network request timed out."
    } else if error.contains("unreachable")
        || error.contains("connection refused")
        || error.contains("error trying to connect")
        || error.contains("connect error")
        || error.contains("failed to connect")
        || error.contains("dns")
    {
        "A remote service could not be reached."
    } else if error.contains("http 4") || error.contains("http 5") {
        "A remote service returned an HTTP error."
    } else if error.contains("checksum") || error.contains("digest") || error.contains("signature")
    {
        "Downloaded content failed integrity verification."
    } else if error.contains("permission denied") || error.contains("access is denied") {
        "The application could not access a required file."
    } else if error.contains("no space left") || error.contains("disk full") {
        "There is not enough disk space to complete the operation."
    } else if error.contains("archive") || error.contains("zip") || error.contains("sfpack") {
        "A downloaded package archive could not be read."
    } else if error.contains("schema")
        || error.contains("manifest")
        || error.contains("invalid json")
        || error.contains("invalid configuration")
    {
        "A package or configuration file did not pass validation."
    } else if error.contains("not found") || error.contains("missing") {
        "A required release or package item was not found."
    } else {
        "The updater operation failed. Check the local log for the full detail."
    }
}

fn expected_environment_failure(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    [
        "game must be closed",
        "updates module is disabled",
        "unavailable on this platform",
        "select at least one update",
        "already active",
        "an update or recovery action is already running",
        "wait for cancellation to finish",
        "wait for post-install maintenance to finish",
        "cannot be combined with other update or mod tasks",
        "desktop restart target must be",
        "select only one shroudforge release per installation",
    ]
    .iter()
    .any(|pattern| error.contains(pattern))
}
