use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

const CONSENT_VERSION: u64 = 1;
static SENTRY_GUARD: OnceLock<Option<sentry::ClientInitGuard>> = OnceLock::new();

#[derive(Clone, Copy)]
pub enum DiagnosticCategory {
    ApplicationErrors,
    ModStartupErrors,
    UpdateFailures,
    SelectedWarnings,
}

impl DiagnosticCategory {
    fn config_key(self) -> &'static str {
        match self {
            Self::ApplicationErrors => "applicationErrors",
            Self::ModStartupErrors => "modStartupErrors",
            Self::UpdateFailures => "updateFailures",
            Self::SelectedWarnings => "selectedWarnings",
        }
    }

    fn tag(self) -> &'static str {
        self.config_key()
    }
}

/// Initialize the optional Sentry client once per process. Events remain gated
/// by the installation's current consent settings until they are sent.
pub fn initialize_telemetry(root: &Path) -> bool {
    let guard = SENTRY_GUARD.get_or_init(|| {
        let dsn = option_env!("SHROUDFORGE_SENTRY_DSN")
            .map(str::trim)
            .filter(|dsn| !dsn.is_empty())?;
        let release = format!("shroudforge@{}", installed_version(root));
        let root = root.to_path_buf();
        Some(sentry::init(
            sentry::ClientOptions::new()
                .dsn(dsn)
                .release(release)
                .environment(if cfg!(debug_assertions) {
                    "development"
                } else {
                    "production"
                })
                .send_default_pii(false)
                .attach_stacktrace(true)
                .max_breadcrumbs(32)
                .before_send(move |mut event| {
                    let event_root = event
                        .tags
                        .get("internal.consent_root")
                        .map(|path| PathBuf::from(path.as_str()))
                        .unwrap_or_else(|| root.clone());
                    let category = event
                        .tags
                        .get("diagnostics.category")
                        .map(String::as_str)
                        .unwrap_or("applicationErrors");
                    if !category_allowed(&event_root, category) {
                        return None;
                    }

                    if !event.tags.contains_key("diagnostics.code") {
                        event
                            .tags
                            .insert("diagnostics.category".into(), "applicationErrors".into());
                        event
                            .tags
                            .insert("diagnostics.code".into(), "uncaught_panic".into());
                        event
                            .tags
                            .insert("diagnostics.component".into(), "process".into());
                        event
                            .tags
                            .insert("diagnostics.phase".into(), "runtime".into());
                        event
                            .tags
                            .insert("diagnostics.role".into(), "process".into());
                    }

                    let component = event
                        .tags
                        .get("diagnostics.component")
                        .map(String::as_str)
                        .unwrap_or("process");
                    let code = event
                        .tags
                        .get("diagnostics.code")
                        .map(String::as_str)
                        .unwrap_or("unexpected_failure");
                    let phase = event
                        .tags
                        .get("diagnostics.phase")
                        .map(String::as_str)
                        .unwrap_or("runtime");
                    event.message = Some(format!("ShroudForge {component}: {code} during {phase}"));
                    event.logentry = None;
                    event.culprit = None;
                    event.transaction = None;
                    event.logger = None;
                    event.user = None;
                    event.request = None;
                    event.server_name = None;
                    event.contexts.clear();
                    let log_summary = event.tags.remove("diagnostics.log_summary");
                    event.extra.clear();
                    if let Some(summary) = log_summary.filter(|value| safe_summary(value)) {
                        event
                            .extra
                            .insert("diagnostics.log_context".into(), summary.clone().into());
                    }
                    event.modules.clear();
                    event.threads.values.clear();
                    event.breadcrumbs.values.retain(|breadcrumb| {
                        breadcrumb.category.as_deref() == Some("shroudforge::diagnostics")
                            && std::time::SystemTime::now()
                                .duration_since(breadcrumb.timestamp)
                                .is_ok_and(|age| age <= Duration::from_secs(300))
                    });
                    if event.breadcrumbs.values.len() > 8 {
                        let excess = event.breadcrumbs.values.len() - 8;
                        event.breadcrumbs.values.drain(..excess);
                    }
                    for breadcrumb in &mut event.breadcrumbs.values {
                        let component = breadcrumb
                            .data
                            .get("component")
                            .and_then(serde_json::Value::as_str)
                            .filter(|value| safe_identifier(value))
                            .unwrap_or("process");
                        let code = breadcrumb
                            .data
                            .get("code")
                            .and_then(serde_json::Value::as_str)
                            .filter(|value| safe_identifier(value))
                            .unwrap_or("diagnostic");
                        let phase = breadcrumb
                            .data
                            .get("phase")
                            .and_then(serde_json::Value::as_str)
                            .filter(|value| safe_identifier(value))
                            .unwrap_or("runtime");
                        breadcrumb.message =
                            Some(format!("ShroudForge {component}: {code} during {phase}"));
                        breadcrumb.data.retain(|key, _| {
                            matches!(
                                key.as_str(),
                                "category"
                                    | "role"
                                    | "component"
                                    | "code"
                                    | "phase"
                                    | "mod_id"
                                    | "summary"
                            )
                        });
                    }
                    event.tags.retain(|key, _| key.starts_with("diagnostics."));
                    event
                        .tags
                        .insert("environment.os".into(), std::env::consts::OS.into());
                    event
                        .tags
                        .insert("environment.arch".into(), std::env::consts::ARCH.into());
                    event.tags.insert(
                        "environment.shroudforge_version".into(),
                        installed_version(&event_root),
                    );
                    if let Some(game_version) = game_version(&event_root) {
                        event
                            .tags
                            .insert("environment.game_version".into(), game_version);
                    }
                    for exception in &mut event.exception {
                        exception.value = None;
                        scrub_stacktrace(exception.stacktrace.as_mut());
                        scrub_stacktrace(exception.raw_stacktrace.as_mut());
                    }
                    Some(event)
                }),
        ))
    });
    if guard.is_some() {
        flush_pending_bootstrap_events(root);
    }
    guard.is_some()
}

/// Flush errors queued by the native bootstrap after the Rust Sentry client
/// has started in another, longer-lived process such as the Debug Console.
pub fn flush_pending_telemetry(root: &Path) {
    if SENTRY_GUARD.get().is_some_and(Option::is_some) {
        flush_pending_bootstrap_events(root);
    }
}

pub fn flush_telemetry(timeout: Duration) -> bool {
    sentry::Hub::current()
        .client()
        .is_some_and(|client| client.flush(Some(timeout)))
}

pub fn capture_diagnostic_error(
    root: &Path,
    category: DiagnosticCategory,
    role: &str,
    component: &str,
    code: &str,
    phase: &str,
    mod_id: Option<&str>,
) -> Option<String> {
    capture(
        root,
        category,
        sentry::Level::Error,
        role,
        component,
        code,
        phase,
        mod_id,
        None,
    )
}

pub fn capture_diagnostic_error_with_summary(
    root: &Path,
    category: DiagnosticCategory,
    role: &str,
    component: &str,
    code: &str,
    phase: &str,
    summary: &str,
) -> Option<String> {
    capture(
        root,
        category,
        sentry::Level::Error,
        role,
        component,
        code,
        phase,
        None,
        Some(summary),
    )
}

pub fn capture_diagnostic_warning(
    root: &Path,
    category: DiagnosticCategory,
    role: &str,
    component: &str,
    code: &str,
    phase: &str,
) -> Option<String> {
    capture(
        root,
        category,
        sentry::Level::Warning,
        role,
        component,
        code,
        phase,
        None,
        None,
    )
}

fn capture(
    root: &Path,
    category: DiagnosticCategory,
    level: sentry::Level,
    role: &str,
    component: &str,
    code: &str,
    phase: &str,
    mod_id: Option<&str>,
    summary: Option<&str>,
) -> Option<String> {
    if !category_allowed(root, category.config_key()) || !sentry::Hub::current().client().is_some()
    {
        return None;
    }

    // Only this private target is bridged from tracing. It carries bounded
    // identifiers, never the original error string or a local path.
    tracing::info!(
        target: "shroudforge::diagnostics",
        category = category.tag(),
        role,
        component,
        code,
        phase,
        mod_id = mod_id.filter(|id| valid_mod_id(id)),
        summary = summary.filter(|value| safe_summary(value)),
        "ShroudForge diagnostic context"
    );

    Some(
        sentry::with_scope(
            |scope| {
                scope.set_tag("diagnostics.category", category.tag());
                scope.set_tag("diagnostics.role", role);
                scope.set_tag("diagnostics.component", component);
                scope.set_tag("diagnostics.code", code);
                scope.set_tag("diagnostics.phase", phase);
                if let Some(summary) = summary.filter(|value| safe_summary(value)) {
                    scope.set_tag("diagnostics.log_summary", summary);
                }
                scope.set_tag("internal.consent_root", root.to_string_lossy().as_ref());
                if let Some(mod_id) = mod_id.filter(|id| valid_mod_id(id)) {
                    scope.set_tag("diagnostics.mod_id", mod_id);
                }
                scope.set_fingerprint(Some(&[
                    "shroudforge",
                    category.tag(),
                    component,
                    code,
                    phase,
                ]));
            },
            || sentry::capture_message("ShroudForge unexpected failure", level),
        )
        .to_string(),
    )
}

fn safe_summary(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 160
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(byte, b' ' | b'.' | b',' | b':' | b'\'' | b'-' | b'(' | b')')
        })
}

fn safe_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 96
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn category_allowed(root: &Path, category: &str) -> bool {
    let Ok(config) = shroudforge_loader_config::config::read_loader(root) else {
        return false;
    };
    config
        .pointer("/modules/sentry/enabled")
        .and_then(serde_json::Value::as_bool)
        == Some(true)
        && config
            .pointer("/modules/sentry/consentVersion")
            .and_then(serde_json::Value::as_u64)
            == Some(CONSENT_VERSION)
        && config
            .pointer(&format!("/modules/sentry/categories/{category}"))
            .and_then(serde_json::Value::as_bool)
            == Some(true)
}

fn flush_pending_bootstrap_events(root: &Path) {
    let path = shroudforge_loader_config::paths::logs_dir(root).join("sentry-pending.jsonl");
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    if bytes.len() <= 16 * 1024 {
        for line in bytes.split(|byte| *byte == b'\n').take(32) {
            let Ok(event) = serde_json::from_slice::<serde_json::Value>(line) else {
                continue;
            };
            if event["schemaVersion"].as_u64() != Some(1)
                || event["component"].as_str() != Some("windows-bootstrap")
            {
                continue;
            }
            let (category, code, level) = match (event["category"].as_str(), event["code"].as_str())
            {
                (Some("applicationErrors"), Some("bootstrap_error")) => (
                    DiagnosticCategory::ApplicationErrors,
                    "bootstrap_error",
                    sentry::Level::Error,
                ),
                (Some("selectedWarnings"), Some("native_runtime_unavailable")) => (
                    DiagnosticCategory::SelectedWarnings,
                    "native_runtime_unavailable",
                    sentry::Level::Warning,
                ),
                _ => continue,
            };
            let Some(role) = event["role"]
                .as_str()
                .filter(|role| matches!(*role, "client" | "server"))
            else {
                continue;
            };
            let Some(phase) = event["phase"].as_str().filter(|phase| {
                !phase.is_empty()
                    && phase.len() <= 64
                    && phase.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
                    })
            }) else {
                continue;
            };
            capture(
                root,
                category,
                level,
                role,
                "windows-bootstrap",
                code,
                phase,
                None,
                Some("A native startup failure was recorded before regular logging was ready."),
            );
        }
    }
    let _ = std::fs::remove_file(path);
}

fn valid_mod_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 96
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn installed_version(root: &Path) -> String {
    read_version_field(root, "version").unwrap_or_else(|| env!("CARGO_PKG_VERSION").into())
}

fn game_version(root: &Path) -> Option<String> {
    read_version_field(root, "gameVersion")
}

fn read_version_field(root: &Path, field: &str) -> Option<String> {
    let bytes = std::fs::read(shroudforge_loader_config::paths::version_file(root)).ok()?;
    let value = serde_json::from_slice::<serde_json::Value>(&bytes).ok()?;
    let version = value.get(field)?.as_str()?.trim();
    (!version.is_empty()
        && version.len() <= 64
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+')))
    .then(|| version.to_owned())
}

fn scrub_stacktrace(stacktrace: Option<&mut sentry::protocol::Stacktrace>) {
    let Some(stacktrace) = stacktrace else {
        return;
    };
    stacktrace.registers.clear();
    for frame in &mut stacktrace.frames {
        frame.filename = frame.filename.as_deref().and_then(safe_source_filename);
        frame.abs_path = None;
        frame.pre_context.clear();
        frame.context_line = None;
        frame.post_context.clear();
        frame.vars.clear();
        frame.image_addr = None;
    }
}

fn safe_source_filename(value: &str) -> Option<String> {
    let filename = value.rsplit(['/', '\\']).next()?;
    (!filename.is_empty()
        && filename.len() <= 128
        && filename
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')))
    .then(|| filename.to_owned())
}
