// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! The one `unsafe` step: loading the plugin's library (`clack-host`, CLAP 1.2).

#![allow(unsafe_code)]

use std::ffi::CString;

use cfa4_plugin_host_client::{PluginInfo, Request};
use clack_extensions::audio_ports::{AudioPortInfoBuffer, PluginAudioPorts};
use clack_extensions::note_ports::{NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent};
use clack_host::prelude::*;

/// Frames per `process` call.
pub(crate) const BLOCK: usize = 512;
/// Caps on what a plugin may declare.
const MAX_PORTS: u32 = 16;
const MAX_CHANNELS: u32 = 32;

struct Shared;

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

/// The channel counts of the plugin's audio ports; one stereo output when it declares none.
fn ports(instance: &mut PluginInstance<Handlers>, input: bool) -> Result<Vec<u32>, String> {
    let Some(ports) = instance.plugin_shared_handle().get_extension::<PluginAudioPorts>() else {
        return Ok(if input { Vec::new() } else { vec![2] });
    };
    let handle = instance.plugin_handle();
    let count = ports.count(&handle, input);
    if count > MAX_PORTS {
        return Err("the plugin declares too many audio ports".into());
    }
    let mut buffer = AudioPortInfoBuffer::new();
    (0..count)
        .map(|i| match ports.get(&handle, i, input, &mut buffer) {
            Some(info) if info.channel_count <= MAX_CHANNELS => Ok(info.channel_count),
            _ => Err("the plugin declares a bad audio port".to_string()),
        })
        .collect()
}

/// Whether notes must be sent as raw MIDI (the plugin takes no CLAP note events).
fn midi_only(instance: &mut PluginInstance<Handlers>) -> bool {
    let Some(ports) = instance.plugin_shared_handle().get_extension::<PluginNotePorts>() else { return false };
    let handle = instance.plugin_handle();
    let mut buffer = NotePortInfoBuffer::new();
    ports.get(&handle, 0, true, &mut buffer).is_some_and(|info| !info.supported_dialects.intersects(NoteDialects::from(NoteDialect::Clap)))
}

fn push(buffer: &mut EventBuffer, time: u32, status: u8, data1: u8, data2: u8, midi_only: bool) {
    let key = Pckn::new(0u16, u16::from(status & 0x0f), u16::from(data1 & 0x7f), clack_host::events::Match::All);
    let velocity = f64::from(data2) / 127.0;
    match status & 0xf0 {
        0x90 if !midi_only => buffer.push(&NoteOnEvent::new(time, key, velocity)),
        0x80 if !midi_only => buffer.push(&NoteOffEvent::new(time, key, velocity)),
        _ => buffer.push(&MidiEvent::new(time, 0, [status, data1, data2])),
    }
}

fn load(request: &Request) -> Result<PluginEntry, String> {
    // SAFETY: loading a plugin runs foreign native code, which cannot be checked. This process
    // exists to contain it: it is confined before this call and holds nothing but this render.
    unsafe { PluginEntry::load(&request.path) }.map_err(|e| format!("cannot load the plugin: {e}"))
}

/// The instruments of the file.
pub(crate) fn list(request: &Request) -> Result<Vec<PluginInfo>, String> {
    let entry = load(request)?;
    let factory = entry.get_plugin_factory().ok_or("the file has no plugin factory")?;
    let text = |s: &std::ffi::CStr| s.to_string_lossy().chars().take(200).collect::<String>();
    Ok(factory
        .plugin_descriptors()
        .filter(|d| d.features().any(|f| f.to_bytes() == b"instrument"))
        .filter_map(|d| d.id().map(|id| PluginInfo { id: text(id), name: text(d.name().unwrap_or(id)) }))
        .take(256)
        .collect())
}

pub(crate) fn render(request: &Request) -> Result<[Vec<f32>; 2], String> {
    let entry = load(request)?;
    let factory = entry.get_plugin_factory().ok_or("the file has no plugin factory")?;
    let id: CString = factory
        .plugin_descriptors()
        .filter_map(|d| d.id())
        .find(|id| request.plugin.as_deref().is_none_or(|wanted| id.to_bytes() == wanted.as_bytes()))
        .map(CString::from)
        .ok_or("no such plugin in the file")?;
    let info = HostInfo::new("CFA4", "CFA4", "https://github.com/ubuntuokos/CFA4-editor", env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    let mut instance = PluginInstance::<Handlers>::new(|()| Shared, |_| (), &entry, &id, &info).map_err(|e| format!("cannot start the plugin: {e}"))?;
    let inputs = ports(&mut instance, true)?;
    let outputs = ports(&mut instance, false)?;
    if outputs.first().copied().unwrap_or(0) == 0 {
        return Err("the plugin has no audio output".into());
    }
    let midi_only = midi_only(&mut instance);
    if let Some(preset) = &request.preset {
        let state = instance.plugin_shared_handle().get_extension::<PluginState>().ok_or("the plugin takes no preset")?;
        state.load(&instance.plugin_handle(), &mut preset.as_slice()).map_err(|_| "the plugin refused the preset")?;
    }
    let configuration = PluginAudioConfiguration { sample_rate: f64::from(request.rate), min_frames_count: 1, max_frames_count: BLOCK as u32 };
    let stopped = instance.activate(|_, _| (), configuration).map_err(|e| format!("cannot activate the plugin: {e}"))?;
    let mut processor = stopped.start_processing().map_err(|e| format!("cannot start processing: {e}"))?;

    let silence = |ports: &[u32]| -> Vec<Vec<Vec<f32>>> { ports.iter().map(|&n| vec![vec![0.0; BLOCK]; n as usize]).collect() };
    let (mut in_data, mut out_data) = (silence(&inputs), silence(&outputs));
    let total = |ports: &[u32]| ports.iter().map(|&n| n as usize).sum::<usize>();
    let mut in_ports = AudioPorts::with_capacity(total(&inputs), inputs.len());
    let mut out_ports = AudioPorts::with_capacity(total(&outputs), outputs.len());

    let mut result = [Vec::with_capacity(request.frames), Vec::with_capacity(request.frames)];
    let mut events = request.events.iter().peekable();
    let mut queued = EventBuffer::new();
    let mut produced = EventBuffer::new();
    let mut done = 0usize;
    while done < request.frames {
        let frames = BLOCK.min(request.frames - done);
        queued.clear();
        produced.clear();
        while let Some(&(at, status, data1, data2)) = events.next_if(|e| (e.0 as usize) < done + frames) {
            let time = (at as usize).saturating_sub(done) as u32;
            push(&mut queued, time, status, data1, data2, midi_only);
        }
        for channel in out_data.iter_mut().flatten() {
            channel.fill(0.0);
        }
        {
            let input = in_ports.with_input_buffers(in_data.iter_mut().map(|port| AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f32_input_only(port.iter_mut().filter_map(|c| c.get_mut(..frames)).map(InputChannel::constant)),
            }));
            let mut output = out_ports.with_output_buffers(out_data.iter_mut().map(|port| AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f32_output_only(port.iter_mut().filter_map(|c| c.get_mut(..frames))),
            }));
            let queued = InputEvents::from_buffer(&queued);
            let mut produced = OutputEvents::from_buffer(&mut produced);
            processor
                .process(&input, &mut output, &queued, &mut produced, Some(done as u64), None)
                .map_err(|e| format!("the plugin failed while processing: {e}"))?;
        }
        if let Some(main) = out_data.first() {
            for (side, out) in result.iter_mut().enumerate() {
                if let Some(channel) = main.get(side.min(main.len().saturating_sub(1))) {
                    out.extend_from_slice(channel.get(..frames).unwrap_or(&[]));
                }
            }
        }
        done += frames;
    }
    instance.deactivate(processor.stop_processing());
    Ok(result)
}
