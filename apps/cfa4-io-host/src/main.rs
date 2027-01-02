//! `cfa4-io-host`: the process that owns the capture and playout devices (CFA4-DECKLINK-001 F1b.3,
//! ADR 0019).
//!
//! The vendor library of a capture card is closed C++ code; a fault in it ends this process, never
//! the editor. The engine's supervisor (`cfa4_io::Supervisor`) starts it, watches it and restarts it.
//!
//! ```text
//! cfa4-io-host [--provider decklink|mock] [--generation N]
//! ```
//!
//! Protocol: JSON lines of [`cfa4_capture::protocol`]. Events go to stdout (the first line is
//! `ready`: the protocol version, the provider and whether the vendor software is there); commands
//! come on stdin (`hello`, `devices`, `ping`, `quit`; end of input also quits). Device events
//! (hot-plug, signal, format, drops, busy) are polled from the provider about ten times a second
//! and sent as they come. Log lines go to stderr; so does anything the vendor library prints.
//!
//! Not built yet: opening an input (`openInput` answers `unsupported`; F1b.5, needs the
//! reference card) and applying the `ioHost` sandbox profile (F1b.4, the device nodes must be
//! checked on the card first).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use cfa4_capture::mock::{MockConfig, MockProvider};
use cfa4_capture::protocol::{self, Command, ErrorCode, Event, Line};
use cfa4_capture::{CaptureError, DeviceProvider};
use std::io::{BufReader, Write};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

const USAGE: &str = "usage: cfa4-io-host [--provider decklink|mock] [--generation N]";

/// How often the provider's events are polled while no command arrives.
const POLL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    DeckLink,
    Mock,
}

struct Args {
    provider: Which,
    /// Test hook: abort (as a C crash would) after this many milliseconds.
    abort_after: Option<u64>,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut provider = Which::DeckLink;
    let mut abort_after = None;
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{a} needs a value\n{USAGE}"));
        match a.as_str() {
            "--provider" => {
                provider = match value()?.as_str() {
                    "decklink" => Which::DeckLink,
                    "mock" => Which::Mock,
                    other => return Err(format!("unknown provider `{other}`\n{USAGE}")),
                }
            }
            "--generation" => {
                let v = value()?;
                v.parse::<u32>().map_err(|_| format!("--generation: `{v}` is not a number"))?;
            }
            "--test-abort-after-ms" => {
                let v = value()?;
                abort_after = Some(v.parse::<u64>().map_err(|_| format!("--test-abort-after-ms: `{v}` is not a number"))?);
            }
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok(Args { provider, abort_after })
}

/// The event channel: the process's original stdout.
struct Events(std::fs::File);

impl Events {
    fn send(&mut self, e: &Event) {
        if let Ok(line) = protocol::encode_line(e) {
            let _ = self.0.write_all(line.as_bytes());
            let _ = self.0.flush();
        }
    }

    fn error(&mut self, request: Option<u64>, code: ErrorCode, message: impl Into<String>) {
        self.send(&Event::Error { request, code, message: message.into() });
    }
}

/// Keeps the original stdout for events and points fd 1 at stderr.
fn take_stdout() -> Result<Events, String> {
    let original = rustix::io::dup(std::io::stdout()).map_err(|e| format!("dup stdout: {e}"))?;
    rustix::stdio::dup2_stdout(std::io::stderr()).map_err(|e| format!("redirect stdout: {e}"))?;
    Ok(Events(std::fs::File::from(original)))
}

fn error_code(e: &CaptureError) -> ErrorCode {
    match e {
        CaptureError::DeviceNotFound(_) => ErrorCode::DeviceNotFound,
        CaptureError::DeviceBusy(_) => ErrorCode::DeviceBusy,
        CaptureError::Unsupported(_) => ErrorCode::Unsupported,
        CaptureError::NoSignal => ErrorCode::NoSignal,
        CaptureError::Timeout | CaptureError::Provider(_) => ErrorCode::Internal,
    }
}

/// What the stdin thread hands over.
enum Incoming {
    Command(Command),
    /// A line the host could not use (already logged).
    Ignored,
    /// End of input: quit.
    End,
}

fn read_commands(tx: mpsc::Sender<Incoming>) {
    let mut reader = BufReader::new(std::io::stdin());
    loop {
        let msg = match protocol::read_line(&mut reader) {
            Ok(Some(Line::Text(t))) if t.trim().is_empty() => continue,
            Ok(Some(Line::Text(t))) => match protocol::decode_line::<Command>(&t) {
                Ok(c) => Incoming::Command(c),
                Err(protocol::ProtocolError::Unknown(what)) => {
                    eprintln!("cfa4-io-host: ignored {what}");
                    Incoming::Ignored
                }
                Err(e) => {
                    eprintln!("cfa4-io-host: bad command line: {e}");
                    Incoming::Ignored
                }
            },
            Ok(Some(Line::TooLong(n))) => {
                eprintln!("cfa4-io-host: a command line of {n} bytes was thrown away");
                Incoming::Ignored
            }
            Ok(None) | Err(_) => Incoming::End,
        };
        let end = matches!(msg, Incoming::End);
        if tx.send(msg).is_err() || end {
            return;
        }
    }
}

fn make_provider(which: Which) -> Box<dyn DeviceProvider> {
    match which {
        Which::DeckLink => Box::new(cfa4_decklink::DeckLinkProvider::new()),
        Which::Mock => Box::new(MockProvider::new(MockConfig::new("1"))),
    }
}

fn run(args: &Args, events: &mut Events) -> ExitCode {
    let mut provider = make_provider(args.provider);
    events.send(&Event::Ready { protocol_version: protocol::PROTOCOL_VERSION, provider: provider.kind(), availability: provider.available() });
    let (tx, rx) = mpsc::channel();
    if std::thread::Builder::new().name("cfa4-io-host-stdin".into()).spawn(move || read_commands(tx)).is_err() {
        events.error(None, ErrorCode::Internal, "cannot start the command reader");
        return ExitCode::FAILURE;
    }
    loop {
        match rx.recv_timeout(POLL) {
            Ok(Incoming::Command(Command::Quit)) | Ok(Incoming::End) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                events.send(&Event::Stopped);
                return ExitCode::SUCCESS;
            }
            Ok(Incoming::Command(cmd)) => {
                if let Some(code) = handle(&mut *provider, cmd, events) {
                    return code;
                }
            }
            Ok(Incoming::Ignored) | Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        for change in provider.poll_events() {
            events.send(&Event::Device { change });
        }
    }
}

/// Answers one command; `Some` ends the process.
fn handle(provider: &mut dyn DeviceProvider, cmd: Command, events: &mut Events) -> Option<ExitCode> {
    match cmd {
        Command::Hello { protocol_version } => {
            if let Err(e) = protocol::check_version(protocol_version) {
                events.error(None, ErrorCode::BadRequest, e.to_string());
                return Some(ExitCode::from(3));
            }
        }
        Command::Devices { request } => match provider.devices() {
            Ok(devices) => events.send(&Event::Devices { request, devices }),
            Err(e) => events.error(Some(request), error_code(&e), e.to_string()),
        },
        Command::OpenInput { request, device, config } => match provider.open_input(&device, &config) {
            // the frame ring and the capture thread come with F1b.5; a stream the provider opens
            // today (the mock) is not attached to a ring yet
            Ok(_) => events.error(Some(request), ErrorCode::Unsupported, "the host does not attach an input to a ring yet (F1b.5)"),
            Err(e) => events.error(Some(request), error_code(&e), e.to_string()),
        },
        Command::StartCapture { .. } | Command::StopCapture { .. } | Command::CloseInput { .. } => {
            events.error(None, ErrorCode::BadRequest, "no such input is open");
        }
        Command::Ping { nonce } => events.send(&Event::Pong { nonce }),
        Command::Quit => return Some(ExitCode::SUCCESS),
    }
    None
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("cfa4-io-host: {e}");
            return ExitCode::from(2);
        }
    };
    let mut events = match take_stdout() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("cfa4-io-host: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(ms) = args.abort_after {
        let _ = std::thread::Builder::new().name("cfa4-io-host-test-abort".into()).spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            std::process::abort();
        });
    }
    // a panic anywhere is a crash the supervisor handles, but it is reported on the way out
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&args, &mut events))) {
        Ok(code) => code,
        Err(_) => {
            events.error(None, ErrorCode::Internal, "the I/O host failed unexpectedly");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn arguments_are_checked() {
        assert_eq!(parse_args(&s(&[])).map(|a| a.provider), Ok(Which::DeckLink));
        assert_eq!(parse_args(&s(&["--provider", "mock", "--generation", "3"])).map(|a| a.provider), Ok(Which::Mock));
        assert!(parse_args(&s(&["--provider", "nope"])).is_err());
        assert!(parse_args(&s(&["--provider"])).is_err());
        assert!(parse_args(&s(&["--generation", "x"])).is_err());
        assert!(parse_args(&s(&["--bogus"])).is_err());
        assert_eq!(parse_args(&s(&["--test-abort-after-ms", "50"])).map(|a| a.abort_after), Ok(Some(50)));
    }
}
