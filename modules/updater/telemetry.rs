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
    shroudforge_logging::capture_diagnostic_error(
        root,
        DiagnosticCategory::UpdateFailures,
        "updater",
        component,
        code,
        phase,
        None,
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
        Some("installer") if operation == "install-latest" => {
            ("system-updater", "shroudforge_install_failed")
        }
        Some("installer") if operation == "uninstall" => {
            ("system-updater", "shroudforge_uninstall_failed")
        }
        Some("maintenance") => ("updater-maintenance", "updater_migration_failed"),
        _ => ("update-queue", "queued_update_failed"),
    };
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
        "install-mod" => match request["contentType"].as_str() {
            Some("schematic") => (
                "schematic-updater",
                "schematic_install_request_failed",
                "queue",
            ),
            Some("modpack") => ("modpack-updater", "modpack_install_request_failed", "queue"),
            _ => ("mod-package-updater", "mod_install_request_failed", "queue"),
        },
        "install-system-update" | "install-staged-update" | "queue-latest-installation" => (
            "system-updater",
            "shroudforge_update_request_failed",
            "queue",
        ),
        "start-update-queue" => ("update-queue", "update_queue_start_failed", "queue-start"),
        _ => return,
    };
    report_update_failure(root, component, code, phase, error);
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
