//! Start `cfa4-media-host`, handshake, and turn a crash into [`HostError::Crashed`].

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::protocol::{self, PROGRAM, PROGRAM_ENV, PROTOCOL, Reply, Request};

/// How long a host may stay silent.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Why a host call failed. A crash is an error; the engine keeps running.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("cfa4-media-host was not found")]
    NotFound,
    #[error("media host: {0}")]
    Protocol(String),
    #[error("media host crashed")]
    Crashed,
    #[error("media host: {0}")]
    Io(String),
    #[error("media host timed out")]
    Timeout,
}

/// Where `cfa4-media-host` is: [`PROGRAM_ENV`] when set, else next to the running program.
pub fn locate() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(PROGRAM_ENV).filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.join(PROGRAM);
    p.is_file().then_some(p)
}

/// One confined host process, one opened file.
pub struct Host {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    next_id: u64,
    ring: Option<PathBuf>,
}

impl Host {
    /// Spawn `program`, handshake, leave the file unopened until [`Host::open`].
    pub fn spawn(program: &Path) -> Result<Self, HostError> {
        Self::spawn_with(program, &[])
    }

    /// Like [`spawn`], with extra args (`--unprotected`, `--allow-crash`).
    pub fn spawn_with(program: &Path, extra: &[&str]) -> Result<Self, HostError> {
        let mut child = Command::new(program)
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| HostError::Io(e.to_string()))?;
        let stdin = child.stdin.take().ok_or_else(|| HostError::Io("host stdin missing".into()))?;
        let stdout = child.stdout.take().ok_or_else(|| HostError::Io("host stdout missing".into()))?;
        let mut host = Self { child, stdin, stdout: BufReader::new(stdout), next_id: 1, ring: None };
        let reply = host.call(Request::new(0, "hello"))?;
        if reply.protocol != Some(PROTOCOL) {
            let _ = host.child.kill();
            return Err(HostError::Protocol(format!("host protocol {:?} is not {PROTOCOL}", reply.protocol)));
        }
        Ok(host)
    }

    /// Confine the host to `path` and open it. Creates a frame ring the host writes into.
    pub fn open(&mut self, path: &Path) -> Result<Reply, HostError> {
        protocol::check_path(&path.to_string_lossy()).map_err(HostError::Protocol)?;
        let abs = std::path::absolute(path).map_err(|e| HostError::Io(e.to_string()))?;
        protocol::check_path(&abs.to_string_lossy()).map_err(HostError::Protocol)?;
        // 4K RGBA slots: smaller pictures fit; a larger frame is an error the engine reports
        let ring = cfa4_io_core::ring::create_format(&cfa4_io_core::ring::default_dir(), 3840, 2160, cfa4_io_core::frame::PixelFormat::Rgba8, 0)
            .map_err(|e| HostError::Io(e.to_string()))?;
        let mut req = Request::new(0, "open");
        req.path = Some(abs.to_string_lossy().into_owned());
        req.ring = Some(ring.to_string_lossy().into_owned());
        match self.call(req) {
            Ok(r) => {
                self.ring = Some(ring);
                Ok(r)
            }
            Err(e) => {
                cfa4_io_core::ring::remove(&ring);
                Err(e)
            }
        }
    }

    pub fn ping(&mut self) -> Result<(), HostError> {
        self.call(Request::new(0, "ping")).map(|_| ())
    }

    pub fn frame(&mut self, time: i64) -> Result<cfa4_frame::VideoFrame, HostError> {
        let mut req = Request::new(0, "frame");
        req.time = Some(time);
        let reply = self.call(req)?;
        let ring = self.ring.as_ref().ok_or_else(|| HostError::Protocol("no frame ring".into()))?;
        let reader = cfa4_io_core::ring::RingReader::open(ring).map_err(|e| HostError::Io(e.to_string()))?;
        let frame = reader.latest().map_err(|e| HostError::Io(e.to_string()))?.ok_or_else(|| HostError::Protocol("host wrote no frame".into()))?;
        let _ = reply;
        frame.frame.to_video_frame().ok_or_else(|| HostError::Protocol("host frame is not consistent".into()))
    }

    pub fn audio(&mut self, start: i64, frames: u32, sample_rate: u32) -> Result<cfa4_frame::AudioBuffer, HostError> {
        let mut req = Request::new(0, "audio");
        req.start = Some(start);
        req.frames = Some(frames);
        req.sample_rate = Some(sample_rate);
        let reply = self.call(req)?;
        let channels = reply.audio.unwrap_or_default();
        let rate = reply.sample_rate.unwrap_or(sample_rate);
        Ok(cfa4_frame::AudioBuffer { sample_rate: rate, channels })
    }

    /// Ask the host to abort (tests). The next call reports [`HostError::Crashed`].
    pub fn crash(&mut self) -> Result<(), HostError> {
        let req = Request::new(0, "crash");
        let id = self.alloc();
        let mut req = req;
        req.id = id;
        self.write_req(&req)?;
        // the host dies without a reply
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return Ok(()),
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                Ok(None) => {
                    let _ = self.child.kill();
                    return Err(HostError::Timeout);
                }
                Err(e) => return Err(HostError::Io(e.to_string())),
            }
        }
    }

    fn alloc(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    fn call(&mut self, mut req: Request) -> Result<Reply, HostError> {
        req.id = self.alloc();
        req.v = PROTOCOL;
        req.validate().map_err(HostError::Protocol)?;
        self.write_req(&req)?;
        let reply = self.read_reply()?;
        if reply.id != req.id {
            return Err(HostError::Protocol("reply id does not match".into()));
        }
        if !reply.ok {
            return Err(HostError::Protocol(reply.error.unwrap_or_else(|| "host refused the request".into())));
        }
        Ok(reply)
    }

    fn write_req(&mut self, req: &Request) -> Result<(), HostError> {
        if self.child.try_wait().map_err(|e| HostError::Io(e.to_string()))?.is_some() {
            return Err(HostError::Crashed);
        }
        let mut line = serde_json::to_vec(req).map_err(|e| HostError::Protocol(e.to_string()))?;
        line.push(b'\n');
        self.stdin.write_all(&line).and_then(|()| self.stdin.flush()).map_err(|_| HostError::Crashed)
    }

    fn read_reply(&mut self) -> Result<Reply, HostError> {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if Instant::now() > deadline {
                return Err(HostError::Timeout);
            }
            if self.child.try_wait().map_err(|e| HostError::Io(e.to_string()))?.is_some() {
                return Err(HostError::Crashed);
            }
            let mut line = Vec::new();
            match self.stdout.read_until(b'\n', &mut line) {
                Ok(0) => return Err(HostError::Crashed),
                Ok(_) => {
                    if line.len() > protocol::MAX_LINE {
                        return Err(HostError::Protocol("reply line is too long".into()));
                    }
                    return protocol::parse_reply(&line).map_err(HostError::Protocol);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return Err(HostError::Crashed),
            }
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.stdin.write_all(b"{\"v\":1,\"id\":0,\"op\":\"close\"}\n");
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(ring) = &self.ring {
            cfa4_io_core::ring::remove(ring);
        }
    }
}

/// Shared host handle for a [`crate::source::RemoteSource`].
pub type SharedHost = Mutex<Host>;
