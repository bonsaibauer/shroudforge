//! File access does not confer live server administration rights.
mod connection;
pub use connection::{Connection, Protocol, Server};
mod package;
mod workspace;
pub use package::{Package, Plan};

use serde::Serialize;
use std::io::Read;

pub type Result<T> = std::result::Result<T, String>;
pub(crate) fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(crate) fn read_limited(reader: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(message)?;
    if bytes.len() as u64 > limit {
        return Err("File exceeds size limit".into());
    }
    Ok(bytes)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub version: Option<String>,
    pub build: Option<String>,
    pub game_version: Option<String>,
    pub mods: Vec<String>,
    pub backups: Vec<String>,
    pub recovery_required: bool,
}

impl Connection {
    pub fn status(&mut self) -> Result<Status> {
        let root = self.list("")?;
        if !root
            .iter()
            .any(|f| f == "enshrouded_server.exe" || f == "enshrouded_server.json")
        {
            return Err("Enshrouded dedicated server not found".into());
        }
        let data = if root.iter().any(|f| f == "shroudforge") {
            self.list("shroudforge")?
        } else {
            vec![]
        };
        let backups = data
            .iter()
            .filter(|name| name.starts_with("backup-"))
            .cloned()
            .collect();
        let manifest = if data.iter().any(|f| f == "version.json") {
            serde_json::from_slice(&self.read("shroudforge/version.json", 1024 * 1024)?)
                .map_err(message)?
        } else {
            serde_json::Value::Null
        };
        let mut mods = if root.iter().any(|f| f == "mods") {
            self.list("mods")?
        } else {
            vec![]
        };
        mods.retain(|name| !name.starts_with('.') && name != "README.md");
        mods.sort();
        Ok(Status {
            version: manifest["version"].as_str().map(String::from),
            game_version: manifest["gameVersion"]
                .as_str()
                .filter(|value| !value.trim().is_empty() && *value != "Automatisch erkannt")
                .map(str::to_owned),
            build: match &manifest["build"] {
                serde_json::Value::String(v) => Some(v.clone()),
                serde_json::Value::Number(v) => Some(v.to_string()),
                _ => None,
            },
            mods,
            backups,
            recovery_required: data.iter().any(|name| name == ".upload"),
        })
    }
}
