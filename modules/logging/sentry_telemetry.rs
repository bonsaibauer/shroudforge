use std::{path::Path, sync::OnceLock, time::Duration};

use shroudforge_loader_config::config::SENTRY_CONSENT_VERSION;

static SENTRY_GUARD: OnceLock<Option<sentry::ClientInitGuard>> = OnceLock::new();

#[derive(Clone, Copy)]
pub enum TelemetryProcess {
    Desktop,
    DesktopWorker,
    Cli,
    CliWorker,
}

impl TelemetryProcess {
    fn tag(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::DesktopWorker => "desktop-updater",
            Self::Cli => "cli",
            Self::CliWorker => "cli-updater",
        }
    }
}

struct Reporter {
    process: TelemetryProcess,
    version: Option<&'static str>,
    build: Option<u64>,
}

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
    let active = initialize_client(Some(root), None);
    if active {
        flush_pending_bootstrap_events(root);
    }
    active
}

pub fn initialize_host_telemetry(
    process: TelemetryProcess,
    root: Option<&Path>,
    version: Option<&'static str>,
    build: Option<&str>,
) -> bool {
    initialize_client(
        root,
        Some(Reporter {
            process,
            version: version.filter(|version| safe_version(version)),
            build: build.and_then(|build| build.parse().ok()),
        }),
    )
}

/// Bind consent and the target to a single operation. Desktop requests may
/// run concurrently for different installations.
pub fn installation_telemetry_scope(
    root: &Path,
    server_transport: Option<&str>,
) -> sentry::ScopeGuard {
    let hub = sentry::Hub::current();
    let guard = hub.push_scope();
    hub.configure_scope(|scope| {
        scope.set_tag("internal.consent_root", root.to_string_lossy().as_ref());
        if let Some(transport) = server_transport.filter(|value| valid_transport(value)) {
            scope.set_tag("internal.server_transport", transport);
        }
    });
    guard
}

fn initialize_client(root: Option<&Path>, reporter: Option<Reporter>) -> bool {
    let guard = SENTRY_GUARD.get_or_init(|| {
        let dsn = option_env!("SHROUDFORGE_SENTRY_DSN")
            .map(str::trim)
            .filter(|dsn| !dsn.is_empty())?;
        let root = root.map(Path::to_path_buf);
        Some(sentry::init(
            sentry::ClientOptions::new()
                .dsn(dsn)
                .environment(if cfg!(debug_assertions) {
                    "development"
                } else {
                    "production"
                })
                .send_default_pii(false)
                .attach_stacktrace(true)
                .before_send(move |mut event| {
                    let event_root = event
                        .tags
                        .get("internal.consent_root")
                        .map(|path| Path::new(path.as_str()))
                        .or(root.as_deref())?
                        .to_path_buf();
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
                        event.tags.insert(
                            "diagnostics.phase".into(),
                            crate::diagnostic_phase().unwrap_or("runtime").into(),
                        );
                        event
                            .tags
                            .insert("diagnostics.role".into(), "process".into());
                    }
                    if !event.tags.contains_key("diagnostics.mod_id")
                        && let Some(mod_id) = crate::diagnostic_operation::failed_mod()
                    {
                        event.tags.insert("diagnostics.mod_id".into(), mod_id);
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
                    event
                        .threads
                        .values
                        .retain(|thread| thread.current || thread.crashed);
                    for thread in &mut event.threads.values {
                        thread.name = None;
                        scrub_stacktrace(thread.stacktrace.as_mut());
                        scrub_stacktrace(thread.raw_stacktrace.as_mut());
                    }
                    event.breadcrumbs.values.clear();
                    if let Some((id, diagnostics)) = crate::diagnostic_operation::snapshot() {
                        event.tags.insert("diagnostics.operation_id".into(), id);
                        event
                            .extra
                            .insert("diagnostics.operation".into(), diagnostics);
                    }
                    tag_environment(&mut event, &event_root, reporter.as_ref());
                    scrub_stacktrace(event.stacktrace.as_mut());
                    scrub_debug_images(event.debug_meta.to_mut());
                    for exception in &mut event.exception {
                        exception.value = None;
                        scrub_stacktrace(exception.stacktrace.as_mut());
                        scrub_stacktrace(exception.raw_stacktrace.as_mut());
                    }
                    Some(event)
                }),
        ))
    });
    guard.is_some()
}

fn valid_transport(value: &str) -> bool {
    matches!(value, "sftp" | "ftps" | "ftp")
}

fn tag_environment(
    event: &mut sentry::protocol::Event<'_>,
    root: &Path,
    reporter: Option<&Reporter>,
) {
    use shroudforge_loader_config::paths;

    let transport = event
        .tags
        .remove("internal.server_transport")
        .filter(|value| valid_transport(value));
    event.tags.retain(|key, _| key.starts_with("diagnostics."));
    let manifest = read_version_manifest(root);
    let installed = version_field(&manifest, "version");
    let (version, build, process) = match reporter {
        Some(reporter) => (
            reporter
                .version
                .unwrap_or(include_str!("../../VERSION").trim()),
            reporter.build,
            reporter.process.tag(),
        ),
        None => (
            include_str!("../../VERSION").trim(),
            option_env!("SHROUDFORGE_BUILD_NUMBER").and_then(|build| build.parse().ok()),
            match event.tags.get("diagnostics.role").map(String::as_str) {
                Some("updater") => "updater",
                Some("client" | "server") => "game-runtime",
                _ => "standalone",
            },
        ),
    };
    event.release = Some(
        match build {
            Some(build) => format!("shroudforge@{version}+{build}"),
            None => format!("shroudforge@{version}"),
        }
        .into(),
    );
    let target = if transport.is_some() {
        Some("remote-server")
    } else if paths::is_dedicated_server(root) {
        Some("server")
    } else if paths::is_game_root(root) {
        Some("client")
    } else {
        None
    };
    #[cfg(windows)]
    let execution = if !paths::running_under_wine() {
        "native"
    } else if std::env::var_os("STEAM_COMPAT_DATA_PATH").is_some() {
        "proton"
    } else if std::env::var_os("CX_BOTTLE_PATH").is_some() {
        "crossover"
    } else {
        "wine"
    };
    #[cfg(not(windows))]
    let execution = "native";

    for (key, value) in [
        ("os", Some(std::env::consts::OS)),
        ("arch", Some(std::env::consts::ARCH)),
        ("process", Some(process)),
        ("execution", Some(execution)),
        ("target", target),
        ("transport", transport.as_deref()),
        ("shroudforge_version", Some(version)),
        ("installed_version", installed),
    ] {
        if let Some(value) = value {
            event
                .tags
                .insert(format!("environment.{key}"), value.into());
        }
    }
    if let Some(build) = build {
        event
            .tags
            .insert("environment.shroudforge_build".into(), build.to_string());
    }
    if let Some(build) = manifest_build(&manifest) {
        event
            .tags
            .insert("environment.installed_build".into(), build.to_string());
    }
    if let Some(build) = paths::steam_game_build(root) {
        event
            .tags
            .insert("environment.game_build".into(), build.to_string());
    } else {
        event
            .tags
            .insert("environment.game_build".into(), "unknown".into());
    }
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
            == Some(SENTRY_CONSENT_VERSION)
        && config
            .pointer(&format!("/modules/sentry/categories/{category}"))
            .and_then(serde_json::Value::as_bool)
            == Some(true)
}

fn flush_pending_bootstrap_events(root: &Path) {
    let path = shroudforge_loader_config::paths::logs_dir(root).join("sentry-pending.jsonl");
    let Ok(bytes) = crate::with_log_lock(root, || {
        use std::io::Read;

        let mut bytes = Vec::new();
        std::fs::File::open(&path)?
            .take(16 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        std::fs::remove_file(&path)?;
        Ok(bytes)
    }) else {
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
                (Some("selectedWarnings"), Some("startup_update_required")) => (
                    DiagnosticCategory::SelectedWarnings,
                    "startup_update_required",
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
            let _diagnostics = crate::begin_diagnostic_operation("windows-bootstrap");
            let step_level = if level == sentry::Level::Warning {
                'W'
            } else {
                'E'
            };
            crate::diagnostic_step(step_level, code);
            capture(
                root,
                category,
                level,
                role,
                "windows-bootstrap",
                code,
                phase,
                None,
                None,
            );
        }
    }
}

pub(crate) fn valid_mod_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 96
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn read_version_manifest(root: &Path) -> serde_json::Value {
    std::fs::read(shroudforge_loader_config::paths::version_file(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn version_field<'a>(manifest: &'a serde_json::Value, field: &str) -> Option<&'a str> {
    let version = manifest[field].as_str()?.trim();
    safe_version(version).then_some(version)
}

fn manifest_build(manifest: &serde_json::Value) -> Option<u64> {
    let build = &manifest["build"];
    build.as_u64().or_else(|| build.as_str()?.parse().ok())
}

fn safe_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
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
    }
}

fn scrub_debug_images(meta: &mut sentry::protocol::DebugMeta) {
    use sentry::protocol::DebugImage;

    meta.images.retain_mut(|image| {
        let name = match image {
            DebugImage::Apple(image) => &mut image.name,
            DebugImage::Symbolic(image) => {
                image.debug_file = image.debug_file.as_deref().and_then(safe_source_filename);
                &mut image.name
            }
            _ => return false,
        };
        let Some(filename) = safe_source_filename(name) else {
            return false;
        };
        *name = filename;
        true
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    fn installation(
        executable: &str,
        version: &str,
        build: serde_json::Value,
    ) -> tempfile::TempDir {
        let target = tempfile::tempdir().unwrap();
        std::fs::write(target.path().join(executable), []).unwrap();
        let manifest = shroudforge_loader_config::paths::version_file(target.path());
        std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        std::fs::write(
            manifest,
            serde_json::json!({"version":version,"build":build}).to_string(),
        )
        .unwrap();
        target
    }

    #[test]
    fn desktop_reports_its_build_with_the_selected_game_installation() {
        let client = installation("enshrouded.exe", "1.8.5", "101".into());
        let server = installation("enshrouded_server.exe", "1.9.0", 102.into());
        let desktop = Reporter {
            process: TelemetryProcess::Desktop,
            version: Some("1.9.0"),
            build: Some(200),
        };
        for (root, role, version, build) in [
            (client.path(), "client", "1.8.5", "101"),
            (server.path(), "server", "1.9.0", "102"),
        ] {
            let mut event = sentry::protocol::Event::default();
            tag_environment(&mut event, root, Some(&desktop));
            assert_eq!(event.release.as_deref(), Some("shroudforge@1.9.0+200"));
            assert_eq!(event.tags["environment.process"], "desktop");
            assert_eq!(event.tags["environment.os"], std::env::consts::OS);
            assert_eq!(event.tags["environment.arch"], std::env::consts::ARCH);
            assert_eq!(event.tags["environment.target"], role);
            assert_eq!(event.tags["environment.shroudforge_build"], "200");
            assert_eq!(event.tags["environment.installed_version"], version);
            assert_eq!(event.tags["environment.installed_build"], build);
        }
    }

    #[test]
    fn remote_reports_expose_only_the_transport_and_keep_consent_per_target() {
        let target = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let config = serde_json::json!({
            "consentVersion":SENTRY_CONSENT_VERSION,
            "enabled":true,
            "categories":{
                "applicationErrors":false, "modStartupErrors":false,
                "updateFailures":true, "selectedWarnings":false
            }
        });
        shroudforge_loader_config::config::save_sentry_settings(target.path(), &config, None)
            .unwrap();
        assert!(category_allowed(target.path(), "updateFailures"));
        assert!(!category_allowed(target.path(), "applicationErrors"));
        assert!(!category_allowed(other.path(), "updateFailures"));

        let mut event = sentry::protocol::Event::default();
        event.tags.insert(
            "internal.consent_root".into(),
            target.path().display().to_string(),
        );
        event
            .tags
            .insert("internal.server_transport".into(), "sftp".into());
        event
            .tags
            .insert("server.hostname".into(), "private.example".into());
        tag_environment(
            &mut event,
            target.path(),
            Some(&Reporter {
                process: TelemetryProcess::CliWorker,
                version: Some("1.9.0"),
                build: Some(200),
            }),
        );
        assert_eq!(event.tags["environment.process"], "cli-updater");
        assert_eq!(event.tags["environment.target"], "remote-server");
        assert_eq!(event.tags["environment.transport"], "sftp");
        assert!(!event.tags.contains_key("internal.consent_root"));
        assert!(!event.tags.contains_key("server.hostname"));
        assert!(!event.tags.contains_key("environment.installed_version"));
    }
}
