use crate::{Result, message, read_limited};
use base64::{Engine, engine::general_purpose::STANDARD_NO_PAD};
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    time::Duration,
};
use suppaftp::{NativeTlsConnector, NativeTlsFtpStream, native_tls::TlsConnector, types::FileType};

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Sftp,
    Ftps,
    Ftp,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Server {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub profile_id: String,
    pub name: String,
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub directory: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub allow_plaintext: bool,
    #[serde(default)]
    pub implicit_tls: bool,
    #[serde(default)]
    pub private_key: String,
    #[serde(default)]
    pub panel_url: String,
    #[serde(default)]
    pub limit_kib: u32,
    #[serde(default)]
    pub remember: bool,
}

pub enum Connection {
    Sftp(ssh2::Sftp, PathBuf, u32),
    Ftp(Box<NativeTlsFtpStream>, u32),
}

fn socket(addr: SocketAddr) -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(12))?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    Ok(stream)
}

impl Server {
    pub fn id(&self) -> String {
        if self.profile_id.is_empty() {
            self.connection_id()
        } else {
            self.profile_id.clone()
        }
    }

    pub fn same_directory(&self, other: &Self) -> bool {
        self.host.trim().eq_ignore_ascii_case(other.host.trim())
            && self.user == other.user
            && self.directory.trim_end_matches('/') == other.directory.trim_end_matches('/')
    }

    pub fn connection_id(&self) -> String {
        use sha2::{Digest, Sha256};
        let identity = serde_json::json!([
            self.protocol,
            self.host.trim().to_ascii_lowercase(),
            self.port,
            self.user,
            self.directory.trim_end_matches('/')
        ]);
        format!("remote-{:x}", Sha256::digest(identity.to_string()))
    }

    pub fn validate(&self) -> Result<()> {
        if !self.profile_id.is_empty()
            && !self
                .profile_id
                .strip_prefix("remote-")
                .is_some_and(|id| id.len() == 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
        {
            return Err("Invalid server profile ID".into());
        }
        if self.port == 0
            || [&self.host, &self.name, &self.user, &self.directory]
                .iter()
                .any(|s| s.trim().is_empty() || s.len() > 1024 || s.chars().any(char::is_control))
            || self.directory.contains('\\')
            || self.directory.split('/').any(|s| matches!(s, ".." | "."))
        {
            return Err("Invalid connection settings".into());
        }
        if self.implicit_tls && self.protocol != Protocol::Ftps
            || self.limit_kib > 1048576
            || !self.private_key.is_empty()
                && (self.protocol != Protocol::Sftp || !Path::new(&self.private_key).is_absolute())
            || !self.panel_url.is_empty()
                && !url::Url::parse(&self.panel_url).is_ok_and(|url| {
                    url.scheme() == "https"
                        && url.has_host()
                        && url.username().is_empty()
                        && url.password().is_none()
                })
        {
            return Err("Invalid advanced connection settings".into());
        }
        if self.protocol == Protocol::Ftp && !self.allow_plaintext {
            return Err("Unencrypted FTP was not confirmed".into());
        }
        Ok(())
    }

    pub fn connect(&self, password: &str) -> Result<Connection> {
        self.validate()?;
        if password.chars().any(char::is_control) {
            return Err("Invalid password".into());
        }
        let connect = || {
            (self.host.as_str(), self.port)
                .to_socket_addrs()
                .map_err(message)?
                .find_map(|addr| socket(addr).ok())
                .ok_or_else(|| String::from("Connection failed"))
        };
        if self.protocol == Protocol::Sftp {
            let mut session = ssh2::Session::new().map_err(message)?;
            session.set_tcp_stream(connect()?);
            session.set_timeout(30000);
            session.handshake().map_err(message)?;
            let hash = session
                .host_key_hash(ssh2::HashType::Sha256)
                .ok_or("Missing SSH host key")?;
            let fingerprint = format!("SHA256:{}", STANDARD_NO_PAD.encode(hash));
            if self.fingerprint != fingerprint {
                return Err(format!("SSH host key: {fingerprint}"));
            }
            if self.private_key.is_empty() {
                session
                    .userauth_password(&self.user, password)
                    .map_err(message)?;
            } else {
                session
                    .userauth_pubkey_file(
                        &self.user,
                        None,
                        Path::new(&self.private_key),
                        (!password.is_empty()).then_some(password),
                    )
                    .map_err(message)?;
            }
            let sftp = session.sftp().map_err(message)?;
            let dir = sftp.realpath(Path::new(&self.directory)).map_err(message)?;
            Ok(Connection::Sftp(sftp, dir, self.limit_kib))
        } else {
            let mut ftp = if self.implicit_tls {
                NativeTlsFtpStream::connect_secure_implicit(
                    (self.host.as_str(), self.port),
                    NativeTlsConnector::from(TlsConnector::new().map_err(message)?),
                    &self.host,
                )
                .map_err(message)?
            } else {
                NativeTlsFtpStream::connect_with_stream(connect()?).map_err(message)?
            };
            if self.protocol == Protocol::Ftps && !self.implicit_tls {
                ftp = ftp
                    .into_secure(
                        NativeTlsConnector::from(TlsConnector::new().map_err(message)?),
                        &self.host,
                    )
                    .map_err(message)?;
            }
            ftp.set_passive_nat_workaround(true);
            let mut ftp = ftp.passive_stream_builder(|addr| {
                socket(addr).map_err(suppaftp::FtpError::ConnectionError)
            });
            ftp.login(self.user.as_str(), password)
                .map_err(|_| "FTP login failed")?;
            ftp.transfer_type(FileType::Binary).map_err(message)?;
            ftp.cwd(&self.directory).map_err(message)?;
            Ok(Connection::Ftp(Box::new(ftp), self.limit_kib))
        }
    }
}

fn remote(root: &Path, path: &str) -> PathBuf {
    PathBuf::from(format!(
        "{}/{}",
        root.to_string_lossy().trim_end_matches('/'),
        path
    ))
}

struct LimitedReader<'a> {
    data: &'a [u8],
    limit: u32,
    started: std::time::Instant,
    sent: usize,
}
impl Read for LimitedReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.limit == 0 {
            return self.data.read(buf);
        }
        let size = buf.len().min(self.limit as usize * 1024 / 10);
        let n = self.data.read(&mut buf[..size])?;
        self.sent += n;
        let due = Duration::from_secs_f64(self.sent as f64 / (self.limit as f64 * 1024.0));
        std::thread::sleep(due.saturating_sub(self.started.elapsed()));
        Ok(n)
    }
}

impl Connection {
    pub(crate) fn list(&mut self, path: &str) -> Result<Vec<String>> {
        match self {
            Self::Sftp(s, root, _) => Ok(s
                .readdir(&remote(root, path))
                .map_err(message)?
                .into_iter()
                .filter_map(|(p, _)| p.file_name()?.to_str().map(String::from))
                .collect()),
            Self::Ftp(f, _) => Ok(f
                .nlst((!path.is_empty()).then_some(path))
                .map_err(message)?
                .into_iter()
                .filter_map(|p| p.trim_end_matches('/').rsplit('/').next().map(String::from))
                .collect()),
        }
    }
    pub(crate) fn read(&mut self, path: &str, limit: u64) -> Result<Vec<u8>> {
        match self {
            Self::Sftp(s, root, _) => {
                read_limited(s.open(&remote(root, path)).map_err(message)?, limit)
            }
            Self::Ftp(f, _) => f
                .retr(path, |stream| Ok(read_limited(stream, limit)))
                .map_err(message)?,
        }
    }
    pub(crate) fn mkdir(&mut self, path: &str) -> Result<()> {
        match self {
            Self::Sftp(s, root, _) => s.mkdir(&remote(root, path), 0o755).map_err(message),
            Self::Ftp(f, _) => f.mkdir(path).map_err(message),
        }
    }
    pub(crate) fn remove_empty_dir(&mut self, path: &str) -> Result<()> {
        match self {
            Self::Sftp(s, root, _) => s.rmdir(&remote(root, path)).map_err(message),
            Self::Ftp(f, _) => f.rmdir(path).map_err(message),
        }
    }

    pub(crate) fn remove_file(&mut self, path: &str) -> Result<()> {
        match self {
            Self::Sftp(s, root, _) => s.unlink(&remote(root, path)).map_err(message),
            Self::Ftp(f, _) => f.rm(path).map_err(message),
        }
    }

    pub(crate) fn upload(&mut self, path: &str, data: &[u8]) -> Result<()> {
        let limit = match self {
            Self::Sftp(_, _, rate) | Self::Ftp(_, rate) => *rate,
        };
        let mut data = LimitedReader {
            data,
            limit,
            started: std::time::Instant::now(),
            sent: 0,
        };
        match self {
            Self::Sftp(s, root, _) => {
                let mut file = s
                    .open_mode(
                        &remote(root, path),
                        ssh2::OpenFlags::WRITE
                            | ssh2::OpenFlags::CREATE
                            | ssh2::OpenFlags::EXCLUSIVE,
                        0o644,
                        ssh2::OpenType::File,
                    )
                    .map_err(message)?;
                std::io::copy(&mut data, &mut file).map_err(message)?;
                file.close().map_err(message)
            }
            Self::Ftp(f, _) => f.put_file(path, &mut data).map(|_| ()).map_err(message),
        }
    }
    pub(crate) fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        match self {
            Self::Sftp(s, root, _) => s
                .rename(
                    &remote(root, from),
                    &remote(root, to),
                    Some(ssh2::RenameFlags::empty()),
                )
                .map_err(message),
            Self::Ftp(f, _) => f.rename(from, to).map_err(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_ownership_is_separate_from_display_name_and_credentials() {
        let mut profile = Server {
            profile_id: String::new(),
            name: "Server".into(),
            protocol: Protocol::Sftp,
            host: "example.org".into(),
            port: 22,
            user: "user".into(),
            directory: "/game".into(),
            fingerprint: String::new(),
            allow_plaintext: false,
            implicit_tls: false,
            private_key: String::new(),
            panel_url: String::new(),
            limit_kib: 0,
            remember: false,
        };
        let original = profile.id();
        profile.name = "New label".into();
        assert_eq!(original, profile.id());
        let mut saved = serde_json::to_value(&profile).unwrap();
        assert!(saved.get("password").is_none());
        saved["password"] = "invalid".into();
        assert!(serde_json::from_value::<Server>(saved).is_err());
        profile.directory = "/game2".into();
        assert_ne!(original, profile.id());
        profile.directory = "/../game".into();
        assert!(profile.validate().is_err());
        profile.directory = "/game".into();
        profile.profile_id = original.clone();
        profile.protocol = Protocol::Ftp;
        assert_eq!(profile.id(), original);
        assert_ne!(profile.connection_id(), original);
        assert!(profile.validate().is_err());
    }
}
