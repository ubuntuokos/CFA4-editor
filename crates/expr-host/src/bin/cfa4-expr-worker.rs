//! `cfa4-expr-worker`: evaluates property expressions in a confined process (CFA4-VFX-001 VFX-4).
//!
//! It confines itself (Landlock and seccomp, `cfa4-sandbox`, strict mode) before it reads its first
//! request: after that it reads no file but the system libraries, writes no file, opens no network
//! socket and starts no program. Requests arrive as JSON lines on stdin and answers leave on stdout
//! (`cfa4_expr_host::wire`). If the confinement is not possible, nothing runs: the error is printed as
//! one `{"op":"error",...}` line and the exit code is 2. The tests use `--unconfined`, which the
//! host never passes.

use std::io::{BufRead, BufReader, Write};
use std::process::ExitCode;

use cfa4_expr::{Evaluation, Host, KeyInfo, Value, evaluate};
use cfa4_expr_host::wire::{FromWorker, ToWorker, WireValue};
use cfa4_sandbox::{Context, Mode, Network, ProcessKind, Profile, apply};

/// The longest request line accepted (a hostile or damaged host cannot make the worker allocate more).
const MAX_LINE: u64 = 8 * 1024 * 1024;

fn send(out: &mut impl Write, m: &FromWorker) -> bool {
    match serde_json::to_string(m) {
        Ok(line) => writeln!(out, "{line}").and_then(|()| out.flush()).is_ok(),
        Err(_) => false,
    }
}

/// Read one line of at most [`MAX_LINE`] bytes. `None`: end of input, an error or an over-long line.
fn read_line(input: &mut impl BufRead) -> Option<ToWorker> {
    use std::io::Read;
    let mut buf = Vec::new();
    let n = input.by_ref().take(MAX_LINE + 1).read_until(b'\n', &mut buf).ok()?;
    if n == 0 || n as u64 > MAX_LINE {
        return None;
    }
    serde_json::from_slice(&buf).ok()
}

/// Reads other properties by asking the host. Any broken channel answers "no such property".
struct Remote<'a, R: BufRead, W: Write> {
    io: std::cell::RefCell<(&'a mut R, &'a mut W)>,
}

impl<R: BufRead, W: Write> Remote<'_, R, W> {
    fn ask(&self, q: &FromWorker) -> Option<ToWorker> {
        let mut io = self.io.try_borrow_mut().ok()?;
        let (input, out) = &mut *io;
        if !send(out, q) {
            return None;
        }
        read_line(input)
    }
}

impl<R: BufRead, W: Write> Host for Remote<'_, R, W> {
    fn key_info(&self, path: &str) -> Option<KeyInfo> {
        match self.ask(&FromWorker::KeyInfo { path: path.to_string() })? {
            ToWorker::Keys { keys } => keys.map(KeyInfo::from),
            _ => None,
        }
    }
    fn value_at(&self, path: &str, time: f64) -> Option<Value> {
        match self.ask(&FromWorker::ValueAt { path: path.to_string(), time })? {
            ToWorker::Value { value } => value.map(Value::from),
            _ => None,
        }
    }
}

fn confine() -> Result<(), String> {
    let mut profile = Profile::for_process(ProcessKind::ModelConverter, &Context::default());
    profile.read = Vec::new();
    profile.write = Vec::new();
    profile.outputs = Vec::new();
    profile.exec = Vec::new();
    profile.network = Network::None;
    apply(&profile, Mode::Strict).map(|_| ()).map_err(|e| format!("cannot confine the expression worker: {e}"))
}

fn main() -> ExitCode {
    let unconfined = std::env::args().nth(1).as_deref() == Some("--unconfined");
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    if !unconfined && let Err(e) = confine() {
        send(&mut out, &FromWorker::Error { message: e });
        return ExitCode::from(2);
    }
    let stdin = std::io::stdin();
    let mut input = BufReader::new(stdin.lock());
    while let Some(msg) = read_line(&mut input) {
        let ToWorker::Eval(req) = msg else { continue };
        let value = Value::from(req.value.clone());
        let reply = {
            let remote = Remote { io: std::cell::RefCell::new((&mut input, &mut out)) };
            let e = Evaluation {
                text: &req.text,
                time: cfa4_time::Tick(req.tick),
                value,
                property: &req.property,
                property_uid: req.property_uid,
                layer_index: req.layer_index,
                frame_duration: req.frame_duration,
                host: &remote,
            };
            match evaluate(&e) {
                Ok(v) => FromWorker::Done { value: WireValue::from(&v) },
                Err(err) => FromWorker::Error { message: err.0 },
            }
        };
        if !send(&mut out, &reply) {
            break;
        }
    }
    ExitCode::SUCCESS
}
