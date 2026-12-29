#[cfg(windows)]
use super::notify_command_result::notify_command_result;
use serde::{Deserialize, Serialize};
use shroudforge_logging::{LogLevel, write_activity_at_level};
use std::path::Path;

pub(crate) fn report_ui_error(root: &Path, role: &str, message: &str) {
    let (code, phase) = if message.starts_with("React render failed:") {
        ("webview_render_failed", "render")
    } else if message.starts_with("Unhandled promise rejection:") {
        ("webview_unhandled_rejection", "async-task")
    } else {
        ("webview_script_error", "script")
    };
    let _diagnostics = shroudforge_logging::begin_diagnostic_operation("modloader-ui");
    shroudforge_logging::diagnostic_step('E', phase);
    shroudforge_logging::capture_diagnostic_error(
        root,
        shroudforge_logging::DiagnosticCategory::ApplicationErrors,
        role,
        "modloader-ui",
        code,
        phase,
        None,
    );
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UiLogEvent {
    level: UiLogLevel,
    source: UiLogSource,
    operation: String,
    subject: String,
    message: String,
    #[serde(default)]
    notify: bool,
    #[serde(default, rename = "notifyMessage")]
    notify_message: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
enum UiLogLevel {
    Info,
    Warn,
    Error,
    Debug,
    Trace,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum UiLogSource {
    Wiki,
    Compatibility,
    Modloader,
}

#[cfg(windows)]
pub(crate) fn record_ui_log(root: &Path, webview: &wry::WebView, event: UiLogEvent) {
    if let Some((notification, level)) = write_ui_log(root, event) {
        notify_command_result(webview, "", Err(notification), "", level, None, false, None);
    }
}

pub(crate) fn write_ui_log(root: &Path, event: UiLogEvent) -> Option<(String, LogLevel)> {
    if !valid_text(&event.operation, 120)
        || !valid_text(&event.subject, 120)
        || !valid_text(&event.message, 2000)
    {
        let _ = shroudforge_logging::append(
            root,
            'W',
            "modloader-ui",
            "UI log event was ignored because its text was empty, too long or contained control characters.",
        );
        return None;
    }
    let level = match event.level {
        UiLogLevel::Info => LogLevel::Info,
        UiLogLevel::Warn => LogLevel::Warn,
        UiLogLevel::Error => LogLevel::Error,
        UiLogLevel::Debug => LogLevel::Debug,
        UiLogLevel::Trace => LogLevel::Trace,
    };
    let source = match event.source {
        UiLogSource::Wiki => "wiki",
        UiLogSource::Compatibility => "compatibility",
        UiLogSource::Modloader => "modloader",
    };
    write_activity_at_level(
        root,
        source,
        &event.operation,
        &event.subject,
        Some(&event.message),
        level,
    );
    if event.notify && matches!(level, LogLevel::Warn | LogLevel::Error) {
        let notification = event
            .notify_message
            .as_deref()
            .filter(|message| valid_text(message, 2000))
            .unwrap_or(&event.message);
        return Some((notification.to_owned(), level));
    }
    None
}

fn valid_text(value: &str, limit: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= limit
        && !value.chars().any(char::is_control)
}
