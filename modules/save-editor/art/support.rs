//! Host services used by the migrated Kiln artwork extraction.
use serde::{Serialize, de::DeserializeOwned};
use std::{fmt, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Parse,
    Unsupported,
    Conflict,
    Refused,
    Canceled,
    Internal,
    NotFound,
}
#[derive(Debug)]
pub struct Error {
    pub code: ErrorCode,
    pub message: String,
}
pub type Result<T> = std::result::Result<T, Error>;
impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }
    pub fn with_detail(mut self, detail: impl Serialize) -> Self {
        if let Ok(detail) = serde_json::to_string(&detail) {
            self.message.push_str(&format!(". {detail}"));
        }
        self
    }
}
impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.message)
    }
}
impl std::error::Error for Error {}
pub trait Progress {
    fn report(&mut self, progress: Option<f32>, message: &str);
    fn canceled(&self) -> bool {
        false
    }
}
pub fn io_at(path: &Path, operation: &str) -> impl Fn(std::io::Error) -> Error + use<> {
    let path = path.to_owned();
    let operation = operation.to_owned();
    move |error| {
        Error::new(
            ErrorCode::Internal,
            format!("{operation} {}: {error}", path.display()),
        )
    }
}
pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn now_rfc3339() -> String {
    crate::now()
}
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(path).map_err(io_at(path, "reading"))?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| Error::new(ErrorCode::Parse, error.to_string()))
}
pub fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    let value = serde_json::to_value(value)
        .map_err(|error| Error::new(ErrorCode::Parse, error.to_string()))?;
    shroudforge_loader_config::config::write_json(path, &value)
        .map_err(|error| Error::new(ErrorCode::Internal, error))
}
