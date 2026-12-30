// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! A CLAP instrument for the host's tests: a sine per held note. Keys 0–3 misbehave on purpose:
//! 0 aborts, 1 never returns, 2 floods stdout, 3 is audible only if it can open a network socket.
//! Its state (a preset) is one byte: semitones added to every key.

#![allow(unsafe_code)] // the exported CLAP entry point

use std::io::{Read, Write};
use std::sync::atomic::{AtomicU8, Ordering};

use clack_extensions::state::{PluginState, PluginStateImpl};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};

struct TestSynth;

impl Plugin for TestSynth {
    type AudioProcessor<'a> = Voices;
    type Shared<'a> = Transpose;
    type MainThread<'a> = Main<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&Transpose>) {
        builder.register::<PluginState>();
    }
}

#[derive(Default)]
struct Transpose(AtomicU8);

impl PluginShared<'_> for Transpose {}

struct Main<'a>(&'a Transpose);

impl<'a> PluginMainThread<'a, Transpose> for Main<'a> {}

impl PluginStateImpl for Main<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        Ok(output.write_all(&[self.0.0.load(Ordering::Relaxed)])?)
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut byte = [0];
        input.read_exact(&mut byte)?;
        self.0.0.store(byte[0].min(24), Ordering::Relaxed);
        Ok(())
    }
}

impl DefaultPluginFactory for TestSynth {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new("org.cfa4.test-synth", "CFA4 test synth").with_features([clack_plugin::plugin::features::INSTRUMENT])
    }

    fn new_shared(_host: HostSharedHandle<'_>) -> Result<Self::Shared<'_>, PluginError> {
        Ok(Transpose::default())
    }

    fn new_main_thread<'a>(_host: HostMainThreadHandle<'a>, shared: &'a Transpose) -> Result<Main<'a>, PluginError> {
        Ok(Main(shared))
    }
}

struct Voices {
    rate: f64,
    transpose: u8,
    /// `(key, phase)` of the held notes.
    held: Vec<(u16, f64)>,
}

impl<'a> clack_plugin::plugin::PluginAudioProcessor<'a, Transpose, Main<'a>> for Voices {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main_thread: &Main<'a>,
        shared: &'a Transpose,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        Ok(Self { rate: config.sample_rate, transpose: shared.0.load(Ordering::Relaxed), held: Vec::new() })
    }

    fn process(&mut self, _process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        let mut changes = Vec::new();
        for event in events.input {
            match event.as_core_event() {
                Some(CoreEventSpace::NoteOn(e)) => changes.push((e.header().time(), e.key().into_specific(), true)),
                Some(CoreEventSpace::NoteOff(e)) => changes.push((e.header().time(), e.key().into_specific(), false)),
                _ => {}
            }
        }
        let frames = audio.frames_count() as usize;
        let mut samples = vec![0.0f32; frames];
        let mut next = 0;
        for (i, sample) in samples.iter_mut().enumerate() {
            while let Some(&(at, key, on)) = changes.get(next)
                && at as usize <= i
            {
                next += 1;
                let Some(key) = key else { continue };
                if on {
                    misbehave(key);
                    self.held.push((key, 0.0));
                } else {
                    self.held.retain(|v| v.0 != key);
                }
            }
            for (key, phase) in &mut self.held {
                if *key == 3 && std::net::UdpSocket::bind("127.0.0.1:0").is_err() {
                    continue;
                }
                *sample += 0.25 * (std::f64::consts::TAU * *phase).sin() as f32;
                *phase = (*phase + 440.0 * ((f64::from(*key) + f64::from(self.transpose) - 69.0) / 12.0).exp2() / self.rate).fract();
            }
        }
        if let Some(mut port) = audio.output_port(0)
            && let Some(mut channels) = port.channels()?.into_f32()
        {
            for channel in channels.iter_mut() {
                for (out, sample) in channel.iter_mut().zip(&samples) {
                    *out = *sample;
                }
            }
        }
        Ok(ProcessStatus::Continue)
    }
}

fn misbehave(key: u16) {
    match key {
        0 => std::process::abort(),
        1 => loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        },
        2 => {
            let mut out = std::io::stdout();
            while out.write_all(&[b'x'; 65536]).is_ok() {}
        }
        _ => {}
    }
}

clack_plugin::clack_export_entry!(SinglePluginEntry<TestSynth>);
