use serde_json::{Value, json};
use shroudforge_api::DiscordPresenceState;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::ERROR_NO_DATA;
use windows_sys::Win32::System::Pipes::{PIPE_NOWAIT, SetNamedPipeHandleState};

const RETRY: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_secs(1);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_PAYLOAD: usize = 64 * 1024;
const APPLICATION_ID: &str = "1582857807517192394";
const ACTIVITY_NONCE: &str = "shroudforge-presence";

// Dropping the runtime's sender wakes the worker and closes its Discord session.
pub(crate) struct DiscordPresence {
    _session: Sender<()>,
}

impl DiscordPresence {
    pub(crate) fn start(root: PathBuf, status: Arc<Mutex<DiscordPresenceState>>) -> Option<Self> {
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let (session, shutdown) = mpsc::channel();
        let worker_status = Arc::clone(&status);
        if std::thread::Builder::new()
            .name("shroudforge-discord".into())
            .spawn(move || run(root, started, shutdown, &worker_status))
            .is_err()
        {
            set_status(&status, DiscordPresenceState::Unavailable);
            return None;
        }
        Some(Self { _session: session })
    }
}

fn set_status(status: &Mutex<DiscordPresenceState>, value: DiscordPresenceState) {
    if let Ok(mut status) = status.lock() {
        *status = value;
    }
}

fn run(root: PathBuf, started: u64, shutdown: Receiver<()>, status: &Mutex<DiscordPresenceState>) {
    let mut was_enabled = false;
    let mut connection: Option<DiscordPipe> = None;
    let mut retry_at = Instant::now();

    loop {
        let enabled = shroudforge_loader_config::config::read_loader(&root)
            .is_ok_and(|settings| settings["general"]["discordRichPresence"] == true);
        if enabled != was_enabled {
            clear(connection.take());
            retry_at = Instant::now();
            was_enabled = enabled;
            set_status(status, DiscordPresenceState::Connecting);
        }
        if enabled {
            if let Some(pipe) = &mut connection {
                if pipe.next_message().is_err() {
                    connection = None;
                    retry_at = Instant::now();
                    set_status(status, DiscordPresenceState::Connecting);
                }
            } else if Instant::now() >= retry_at {
                match DiscordPipe::connect(started, &shutdown) {
                    Ok(pipe) => {
                        connection = Some(pipe);
                        set_status(status, DiscordPresenceState::Published);
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        set_status(status, DiscordPresenceState::DiscordNotRunning);
                    }
                    Err(_) => set_status(status, DiscordPresenceState::Unavailable),
                }
                retry_at = Instant::now() + RETRY;
            }
        }
        if shutdown.recv_timeout(POLL) != Err(RecvTimeoutError::Timeout) {
            clear(connection.take());
            return;
        }
    }
}

fn clear(pipe: Option<DiscordPipe>) {
    if let Some(mut pipe) = pipe {
        let _ = pipe.set_activity(Value::Null, "shroudforge-clear");
    }
}

struct DiscordPipe {
    file: File,
    pending: Vec<u8>,
}

impl DiscordPipe {
    fn connect(started: u64, shutdown: &Receiver<()>) -> io::Result<Self> {
        let mut open_error = io::Error::from(io::ErrorKind::NotFound);
        let file = (0..10)
            .find_map(|index| {
                match OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(format!(r"\\.\pipe\discord-ipc-{index}"))
                {
                    Ok(file) => Some(file),
                    Err(error) => {
                        if error.kind() != io::ErrorKind::NotFound {
                            open_error = error;
                        }
                        None
                    }
                }
            })
            .ok_or(open_error)?;
        // Nonblocking byte mode keeps the worker responsive if Discord stalls.
        if unsafe {
            SetNamedPipeHandleState(
                file.as_raw_handle(),
                &PIPE_NOWAIT,
                std::ptr::null(),
                std::ptr::null(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut pipe = Self {
            file,
            pending: Vec::new(),
        };
        pipe.send(
            0,
            json!({ "v": 1, "client_id": APPLICATION_ID })
                .to_string()
                .as_bytes(),
        )?;
        pipe.wait_for(shutdown, |message| message["evt"] == "READY")?;
        pipe.set_activity(
            json!({
                "type": 0,
                "details": "Enshrouded with ShroudForge",
                "status_display_type": 2,
                "timestamps": { "start": started },
                "buttons": [
                    {
                        "label": "Download ShroudForge",
                        "url": "https://shroudforge.net/"
                    },
                    {
                        "label": "Join the Discord",
                        "url": "https://discord.com/invite/jH2gNJYnt2"
                    }
                ]
            }),
            ACTIVITY_NONCE,
        )?;
        pipe.wait_for(shutdown, |message| message["nonce"] == ACTIVITY_NONCE)?;
        Ok(pipe)
    }

    fn set_activity(&mut self, activity: Value, nonce: &str) -> io::Result<()> {
        self.send(
            1,
            json!({
                "cmd": "SET_ACTIVITY",
                "args": { "pid": std::process::id(), "activity": activity },
                "nonce": nonce
            })
            .to_string()
            .as_bytes(),
        )
    }

    fn send(&mut self, opcode: u32, payload: &[u8]) -> io::Result<()> {
        let mut frame = Vec::with_capacity(8 + payload.len());
        frame.extend(opcode.to_le_bytes());
        frame.extend((payload.len() as u32).to_le_bytes());
        frame.extend(payload);
        self.file.write_all(&frame)
    }

    fn wait_for(
        &mut self,
        shutdown: &Receiver<()>,
        matches: impl Fn(&Value) -> bool,
    ) -> io::Result<()> {
        let deadline = Instant::now() + RESPONSE_TIMEOUT;
        while Instant::now() < deadline {
            if self
                .next_message()?
                .is_some_and(|message| matches(&message))
            {
                return Ok(());
            }
            if shutdown.recv_timeout(Duration::from_millis(40)) != Err(RecvTimeoutError::Timeout) {
                return Err(io::ErrorKind::Interrupted.into());
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    fn next_message(&mut self) -> io::Result<Option<Value>> {
        loop {
            if let Some(header) = self.pending.get(..8) {
                let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
                let length =
                    u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
                if length > MAX_PAYLOAD {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                if self.pending.len() >= 8 + length {
                    let frame: Vec<_> = self.pending.drain(..8 + length).collect();
                    match opcode {
                        1 => {
                            let message: Value = serde_json::from_slice(&frame[8..])?;
                            if message["evt"] == "ERROR" {
                                return Err(io::ErrorKind::ConnectionRefused.into());
                            }
                            return Ok(Some(message));
                        }
                        2 => return Err(io::ErrorKind::ConnectionAborted.into()),
                        3 => self.send(4, &frame[8..])?,
                        _ => {}
                    }
                    continue;
                }
            }
            let mut chunk = [0; 4096];
            match self.file.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(count) => self.pending.extend_from_slice(&chunk[..count]),
                Err(error) if error.raw_os_error() == Some(ERROR_NO_DATA as i32) => {
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        }
    }
}
