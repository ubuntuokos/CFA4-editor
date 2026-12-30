// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! `cfa4-plugin-host`: plays MIDI events through one CLAP or LV2 instrument in a confined process.
//!
//! It reads one request (`cfa4_plugin_host_client::Request`) from stdin, confines itself (Landlock
//! and seccomp: no network, no program start, no file write, reads of the plugin's folder) and only
//! then loads the plugin. A plugin that crashes takes this process with it and nothing else.

mod lv2;
mod plugin;

use std::io::{BufRead, BufReader, Read, Write};
use std::process::ExitCode;

use cfa4_plugin_host_client::{Answer, MAGIC, MAX_EVENTS, MAX_PRESET, PluginInfo, Request};
use cfa4_sandbox::{Context, Mode, ProcessKind, Profile, apply};

/// The longest request line accepted.
const MAX_LINE: u64 = 32 * 1024 * 1024;

fn request() -> Result<Request, String> {
    let mut line = Vec::new();
    BufReader::new(std::io::stdin().lock()).take(MAX_LINE + 1).read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
    if line.len() as u64 > MAX_LINE {
        return Err("the request is too long".into());
    }
    let request: Request = serde_json::from_slice(&line).map_err(|e| format!("bad request: {e}"))?;
    if request.events.len() > MAX_EVENTS
        || request.preset.as_ref().is_some_and(|p| p.len() > MAX_PRESET)
        || (request.frames == 0 && !request.list)
        || request.frames > 48_000 * 60 * 10
        || !(8_000..=384_000).contains(&request.rate)
    {
        return Err("the request is out of range".into());
    }
    Ok(request)
}

fn is_lv2(request: &Request) -> bool {
    request.path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("lv2"))
}

fn confine(request: &Request) -> Result<(), String> {
    // an LV2 plugin is a folder itself, a CLAP one a file in a folder
    let folder = if is_lv2(request) { request.path.as_path() } else { request.path.parent().ok_or("the plugin has no folder")? };
    let context = Context { plugin_dirs: vec![folder.to_path_buf()], ..Context::default() };
    apply(&Profile::for_process(ProcessKind::PluginHost, &context), Mode::Strict).map(|_| ()).map_err(|e| format!("cannot confine the plugin host: {e}"))
}

enum Output {
    Audio([Vec<f32>; 2]),
    Plugins(Vec<PluginInfo>),
}

fn answer(result: Result<Output, String>) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    out.write_all(MAGIC)?;
    let mut head = Answer { error: None, plugins: Vec::new() };
    let mut audio = None;
    match result {
        Err(error) => head.error = Some(error),
        Ok(Output::Plugins(plugins)) => head.plugins = plugins,
        Ok(Output::Audio(channels)) => audio = Some(channels),
    }
    writeln!(out, "{}", serde_json::to_string(&head).map_err(std::io::Error::other)?)?;
    for channel in audio.into_iter().flatten() {
        let bytes: Vec<u8> = channel.iter().flat_map(|v| v.to_le_bytes()).collect();
        out.write_all(&bytes)?;
    }
    out.flush()
}

fn work(request: &Request) -> Result<Output, String> {
    Ok(match (is_lv2(request), request.list) {
        (true, true) => Output::Plugins(lv2::list(request)?),
        (false, true) => Output::Plugins(plugin::list(request)?),
        (true, false) => Output::Audio(lv2::render(request)?),
        (false, false) => Output::Audio(plugin::render(request)?),
    })
}

fn main() -> ExitCode {
    let unconfined = std::env::args().nth(1).as_deref() == Some("--unconfined");
    let result = request().and_then(|request| {
        if !unconfined {
            confine(&request)?;
        }
        work(&request)
    });
    if answer(result).is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
