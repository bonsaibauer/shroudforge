//! Single process-wide ShroudForge logging pipeline.

use std::{
    fmt,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tracing::{Event, Subscriber, field::Visit};
use tracing_subscriber::{
    Layer,
    filter::LevelFilter,
    fmt::{FmtContext, FormatEvent, FormatFields, format::Writer},
    layer::SubscriberExt,
    registry::LookupSpan,
    util::SubscriberInitExt,
};

mod log_writer;
use log_writer::*;
mod format_log_line;
use format_log_line::LineFormat;
pub use format_log_line::{format_line, timestamp};
mod initialize_logging;
pub use initialize_logging::initialize;
mod sentry_telemetry;
mod diagnostic_operation;
pub use diagnostic_operation::{
    DiagnosticOperation, begin_diagnostic_operation, diagnostic_mod_failure, diagnostic_phase,
    diagnostic_step,
};
pub use sentry_telemetry::{
    DiagnosticCategory, TelemetryProcess, capture_diagnostic_error,
    capture_diagnostic_error_with_summary, capture_diagnostic_warning, flush_pending_telemetry,
    flush_telemetry, initialize_host_telemetry, initialize_telemetry, installation_telemetry_scope,
};
mod append_log;
pub use append_log::append;
mod lock_log_file;
use lock_log_file::with_log_lock;
mod log_level;
pub use log_level::LogLevel;
mod allows_log_level;
pub use allows_log_level::allows;
use allows_log_level::configured_level;
mod write_activity;
pub use write_activity::{activity_log_level, write_activity, write_activity_at_level};
mod read_activity;
pub use read_activity::{ActivityLogEntry, read_activity, read_activity_from_path};
