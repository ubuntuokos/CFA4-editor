// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! LV2 instruments (`livi` over the system `liblilv`): the second place with `unsafe`
//! (instantiating and running a plugin).

#![allow(unsafe_code)]

use std::fmt::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use cfa4_plugin_host_client::{PluginInfo, Request};
use livi::event::LV2AtomSequence;
use livi::{FeaturesBuilder, PortConnections, World};

use crate::plugin::BLOCK;

/// Caps on what a plugin may declare.
const MAX_PORTS: usize = 64;
/// Bytes of one block's event sequence.
const ATOM_CAPACITY: usize = 256 * 1024;

/// `file://` URI of the bundle folder, percent-encoded, with the trailing slash lilv wants.
fn bundle_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/_.~-".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            // writing to a String cannot fail
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri.push('/');
    uri
}

fn load(request: &Request) -> Result<World, String> {
    if !request.path.is_dir() {
        return Err("an LV2 plugin is a .lv2 folder".into());
    }
    Ok(World::with_load_bundle(&bundle_uri(&request.path)))
}

/// The instruments of the bundle: a MIDI input, audio out and no audio in.
pub(crate) fn list(request: &Request) -> Result<Vec<PluginInfo>, String> {
    let text = |s: String| s.chars().take(200).collect::<String>();
    Ok(load(request)?
        .iter_plugins()
        .filter(|p| {
            let c = p.port_counts();
            c.atom_sequence_inputs > 0 && c.audio_outputs > 0 && c.audio_inputs == 0
        })
        .map(|p| PluginInfo { id: text(p.uri()), name: text(p.name()) })
        .take(256)
        .collect())
}

pub(crate) fn render(request: &Request) -> Result<[Vec<f32>; 2], String> {
    let world = load(request)?;
    let plugin = world
        .iter_plugins()
        .find(|p| match &request.plugin {
            Some(wanted) => &p.uri() == wanted,
            None => p.port_counts().atom_sequence_inputs > 0 && p.port_counts().audio_outputs > 0,
        })
        .ok_or("no such instrument in the bundle (or it needs a feature CFA4 does not have)")?;
    let counts = plugin.port_counts();
    let declared = [counts.audio_inputs, counts.audio_outputs, counts.atom_sequence_inputs, counts.atom_sequence_outputs, counts.cv_inputs, counts.cv_outputs];
    if declared.iter().any(|&n| n > MAX_PORTS) {
        return Err("the plugin declares too many ports".into());
    }
    if counts.atom_sequence_inputs == 0 || counts.audio_outputs == 0 {
        return Err("the plugin is not an instrument (it needs a MIDI input and an audio output)".into());
    }
    let features = world.try_build_features(FeaturesBuilder { min_block_length: 1, max_block_length: BLOCK }).map_err(|e| e.to_string())?;
    // SAFETY: instantiating a plugin runs foreign native code, which cannot be checked. This process
    // exists to contain it: it is confined before this call and holds nothing but this render.
    let mut instance = unsafe { plugin.instantiate(features.clone(), f64::from(request.rate)) }.map_err(|e| format!("cannot start the plugin: {e}"))?;

    if let Some(preset) = &request.preset {
        let turtle = std::str::from_utf8(preset).map_err(|_| "an LV2 preset is a Turtle text file")?;
        let state = world.state_from_string(&features, turtle).map_err(|e| format!("cannot read the preset: {e}"))?;
        instance.restore_state(&state).map_err(|e| format!("cannot load the preset: {e}"))?;
    }

    let audio = |n: usize| vec![vec![0.0f32; BLOCK]; n];
    let (audio_in, mut audio_out) = (audio(counts.audio_inputs), audio(counts.audio_outputs));
    let (cv_in, mut cv_out) = (audio(counts.cv_inputs), audio(counts.cv_outputs));
    let sequences = |n: usize| (0..n).map(|_| LV2AtomSequence::new(&features, ATOM_CAPACITY)).collect::<Vec<_>>();
    let (mut atom_in, mut atom_out) = (sequences(counts.atom_sequence_inputs), sequences(counts.atom_sequence_outputs));

    let mut result = [Vec::with_capacity(request.frames), Vec::with_capacity(request.frames)];
    let mut events = request.events.iter().peekable();
    let mut done = 0usize;
    while done < request.frames {
        let frames = BLOCK.min(request.frames - done);
        if let Some(midi) = atom_in.first_mut() {
            midi.clear();
            while let Some(&(at, status, data1, data2)) = events.next_if(|e| (e.0 as usize) < done + frames) {
                let time = (at as usize).saturating_sub(done) as i64;
                // program change and channel pressure are two bytes long
                let bytes = [status, data1, data2];
                let length = if matches!(status & 0xf0, 0xc0 | 0xd0) { 2 } else { 3 };
                let message = bytes.get(..length).unwrap_or(&bytes);
                midi.push_midi_event::<3>(time, features.midi_urid(), message).map_err(|e| format!("too many events in one block: {e}"))?;
            }
        }
        for channel in &mut audio_out {
            channel.fill(0.0);
        }
        let ports = PortConnections {
            audio_inputs: audio_in.iter().map(Vec::as_slice),
            audio_outputs: audio_out.iter_mut().map(Vec::as_mut_slice),
            atom_sequence_inputs: atom_in.iter(),
            atom_sequence_outputs: atom_out.iter_mut(),
            cv_inputs: cv_in.iter().map(Vec::as_slice),
            cv_outputs: cv_out.iter_mut().map(Vec::as_mut_slice),
        };
        // SAFETY: every buffer is `BLOCK` >= `frames` long and outlives the call; the iterators are
        // exact and built from the plugin's own port counts, with the sequences made for `features`.
        // The plugin itself is contained by this process, as above.
        unsafe { instance.run(frames, ports) }.map_err(|e| format!("the plugin failed while processing: {e}"))?;
        for (side, out) in result.iter_mut().enumerate() {
            if let Some(channel) = audio_out.get(side.min(audio_out.len().saturating_sub(1))) {
                out.extend_from_slice(channel.get(..frames).unwrap_or(&[]));
            }
        }
        done += frames;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_bundle_path_becomes_a_uri() {
        assert_eq!(super::bundle_uri(std::path::Path::new("/a b/é#.lv2")), "file:///a%20b/%C3%A9%23.lv2/");
    }
}
