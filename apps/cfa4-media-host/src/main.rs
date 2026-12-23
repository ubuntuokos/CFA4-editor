//! `cfa4-media-host`: FFmpeg and GStreamer in their own confined process (CFA4-SECURITY-001 B4).
//!
//! JSON lines on stdin/stdout ([`cfa4_media_host_client::PROTOCOL`]). Pictures go back through the
//! `cfa4-io-core` frame ring the engine created. The host opens the ring first, then confines
//! itself with the `mediaHost` profile (only the opened file, no write, no network, no exec).
//! `--allow-crash` is for the isolation test: `op: crash` then abort()s this process only.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use cfa4_frame::PixelData;
use cfa4_io_core::frame::{Frame, PixelFormat};
use cfa4_io_core::ring::RingWriter;
use cfa4_media::{FrameRequest, SharedSource};
use cfa4_media_host_client::protocol::{self, PROTOCOL, Reply, Request};
use cfa4_time::Tick;
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut unprotected = false;
    let mut allow_crash = false;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--unprotected" => unprotected = true,
            "--allow-crash" => allow_crash = true,
            "--version" => {
                println!("cfa4-media-host {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
    }
    match serve(unprotected, allow_crash) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cfa4-media-host: {e}");
            ExitCode::from(1)
        }
    }
}

fn serve(unprotected: bool, allow_crash: bool) -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut source: Option<SharedSource> = None;
    let mut writer: Option<RingWriter> = None;
    let mut confined = false;
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.len() > protocol::MAX_LINE {
            write_reply(&mut stdout, &Reply::err(0, "request line is too long"))?;
            continue;
        }
        if line.bytes().all(|b| b.is_ascii_whitespace()) {
            continue;
        }
        let req = match protocol::parse_request(line.as_bytes()) {
            Ok(r) => r,
            Err(e) => {
                write_reply(&mut stdout, &Reply::err(0, e))?;
                continue;
            }
        };
        if req.op == "crash" {
            if allow_crash {
                std::process::abort();
            }
            write_reply(&mut stdout, &Reply::err(req.id, "crash is only accepted with --allow-crash"))?;
            continue;
        }
        if req.op == "close" {
            write_reply(&mut stdout, &Reply::ok(req.id))?;
            return Ok(());
        }
        let reply = handle(&req, unprotected, &mut source, &mut writer, &mut confined);
        write_reply(&mut stdout, &reply)?;
    }
    Ok(())
}

fn handle(req: &Request, unprotected: bool, source: &mut Option<SharedSource>, writer: &mut Option<RingWriter>, confined: &mut bool) -> Reply {
    match req.op.as_str() {
        "hello" => {
            let mut r = Reply::ok(req.id);
            r.protocol = Some(PROTOCOL);
            r.host = Some("cfa4-media-host".into());
            r
        }
        "ping" => Reply::ok(req.id),
        "open" => match open_file(req, unprotected, writer, confined) {
            Ok(src) => {
                let mut r = Reply::ok(req.id);
                r.info = serde_json::to_value(src.info()).ok();
                *source = Some(src);
                r
            }
            Err(e) => Reply::err(req.id, e),
        },
        "frame" => match (source.as_ref(), writer.as_mut()) {
            (Some(src), Some(w)) => match write_frame(src, w, req.time.unwrap_or(0)) {
                Ok((seq, width, height)) => {
                    let mut r = Reply::ok(req.id);
                    r.seq = Some(seq);
                    r.width = Some(width);
                    r.height = Some(height);
                    r
                }
                Err(e) => Reply::err(req.id, e),
            },
            _ => Reply::err(req.id, "no file is open"),
        },
        "audio" => match source.as_ref() {
            Some(src) => {
                let start = req.start.unwrap_or(0);
                let frames = req.frames.unwrap_or(0) as usize;
                let rate = req.sample_rate.unwrap_or(48_000);
                match src.audio(start, frames, rate) {
                    Ok(buf) => {
                        let mut r = Reply::ok(req.id);
                        r.sample_rate = Some(buf.sample_rate);
                        r.audio = Some(buf.channels);
                        r
                    }
                    Err(e) => Reply::err(req.id, e.to_string()),
                }
            }
            None => Reply::err(req.id, "no file is open"),
        },
        other => Reply::err(req.id, format!("unknown op {other}")),
    }
}

fn open_file(req: &Request, unprotected: bool, writer: &mut Option<RingWriter>, confined: &mut bool) -> Result<SharedSource, String> {
    let path = protocol::check_path(req.path.as_deref().unwrap_or(""))?;
    if let Some(ring) = req.ring.as_deref() {
        let ring = protocol::check_path(ring)?;
        // open the ring before confinement: Landlock keeps already-open descriptors
        *writer = Some(RingWriter::open(&ring, 1).map_err(|e| e.to_string())?);
    }
    if !*confined {
        confine(&path, unprotected)?;
        *confined = true;
    }
    decode_open(&path)
}

fn confine(path: &Path, unprotected: bool) -> Result<(), String> {
    let ctx = cfa4_sandbox::Context { media_file: Some(path.to_path_buf()), ..cfa4_sandbox::Context::default() };
    let profile = cfa4_sandbox::Profile::for_process(cfa4_sandbox::ProcessKind::MediaHost, &ctx);
    let mode = if unprotected { cfa4_sandbox::Mode::Unprotected } else { cfa4_sandbox::Mode::Strict };
    match cfa4_sandbox::apply(&profile, mode) {
        Ok(_) => Ok(()),
        Err(cfa4_sandbox::SandboxError::Missing(_)) | Err(cfa4_sandbox::SandboxError::Unsupported) if unprotected => Ok(()),
        Err(e) if !unprotected => {
            // D4: without the protections the C decoder does not start
            Err(format!("the media host cannot protect itself, so the file was not opened: {e}"))
        }
        Err(e) => Err(e.to_string()),
    }
}

fn decode_open(path: &Path) -> Result<SharedSource, String> {
    if let Ok(s) = cfa4_ffmpeg::open(path) {
        return Ok(s);
    }
    if let Ok(s) = cfa4_gstreamer::open(path) {
        return Ok(s);
    }
    Err("neither FFmpeg nor GStreamer could open the file in the media host".into())
}

fn write_frame(src: &SharedSource, writer: &mut RingWriter, time: i64) -> Result<(u64, u32, u32), String> {
    let frame = src.video_frame(FrameRequest::full(Tick(time))).map_err(|e| e.to_string())?;
    let rgba = match &frame.data {
        PixelData::Rgba8(p) => p.as_ref().clone(),
        _ => {
            return Err("the media host currently returns RGBA 8-bit frames".into());
        }
    };
    let stride = frame.width.saturating_mul(4);
    let ring_frame = Frame { width: frame.width, height: frame.height, stride, format: PixelFormat::Rgba8, pts_ns: 0, data: rgba };
    // the ring created at 16×16 cannot hold a larger picture: recreate is the engine's job.
    // If the slot is too small the write fails and the engine reports it.
    let seq = writer.write(&ring_frame).map_err(|e| e.to_string())?;
    Ok((seq, frame.width, frame.height))
}

fn write_reply(out: &mut impl Write, reply: &Reply) -> Result<(), String> {
    let mut line = serde_json::to_vec(reply).map_err(|e| e.to_string())?;
    line.push(b'\n');
    out.write_all(&line).and_then(|()| out.flush()).map_err(|e| e.to_string())
}
