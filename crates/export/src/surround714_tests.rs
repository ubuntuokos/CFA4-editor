// SPDX-License-Identifier: GPL-3.0-or-later
//! A 7.1.4 Mix exported as a 12-channel WAV (CFA4-BINAURAL-MONITOR-001, B-03b).

use super::*;
use cfa4_media::generators::GeneratorSource;
use cfa4_media::{Generator, MediaSource};
use cfa4_project::{AudioChannels, ItemKind, Label, MediaClip, MediaRef, SequenceSettings, TrackKind};
use cfa4_render::SourceMap;
use cfa4_time::TICKS_PER_SECOND;

#[test]
fn a_714_mix_exports_twelve_wav_channels() {
    let mut p = Project::new("714");
    let r = FrameRate::new(25, 1);
    let tone = GeneratorSource::new(Generator::Tone { hz: 440.0, db: -6.0 }, 64, 36, r, Tick(TICKS_PER_SECOND));
    let info = tone.info().clone();
    let a = p.add_item(
        &info.name.clone(),
        Label::Iris,
        ItemKind::Media(MediaClip {
            media: MediaRef::Generator(tone.generator.clone()),
            info,
            interpret: Default::default(),
            mark_in: None,
            mark_out: None,
            markers: vec![],
            offline: false,
            proxy: None,
            proxy_source: None,
            identity: None,
        }),
        None,
    );
    let seq = p.new_sequence("7.1.4", SequenceSettings { width: 64, height: 36, frame_rate: r, ..Default::default() }, 0, 1, None);
    let ai = p.make_track_item(a, TrackKind::Audio, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(25)), r).unwrap();
    let q = p.sequence_mut(seq).unwrap();
    q.audio_tracks[0].items.push(ai.into());
    q.settings.audio_master = AudioChannels::Surround714;
    let mut m = SourceMap::default();
    m.0.insert(a, Arc::new(tone));
    let d = std::env::temp_dir().join(format!("fc-export-714-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join("mix.wav").to_string_lossy().to_string();
    let s = ExportSettings {
        format: Format::Wav,
        path: path.clone(),
        audio: AudioSettings { bits: 16, sample_rate: Some(48_000), channels: 12, ..Default::default() },
        ..Default::default()
    };
    export(&Arc::new(p), seq, &s, &m, &Progress::default()).unwrap();
    let wav = std::fs::read(&path).unwrap();
    let fmt = wav.windows(4).position(|w| w == b"fmt ").unwrap();
    assert_eq!(u16::from_le_bytes([wav[fmt + 10], wav[fmt + 11]]), 12, "twelve channels in the header");
    let at = wav.windows(4).position(|w| w == b"data").unwrap();
    let data = &wav[at + 8..];
    assert_eq!(data.len() % 24, 0);
    assert!(data.len() >= 24 * 48_000 / 2);
    // the tone sits on the front pair and the centre only; the heights and rears are silent
    let mut peak = [0i16; 12];
    for frame in data.chunks_exact(24) {
        for (c, s) in frame.chunks_exact(2).enumerate() {
            peak[c] = peak[c].max(i16::from_le_bytes([s[0], s[1]]).saturating_abs());
        }
    }
    assert!(peak[0] > 1000 && peak[1] > 1000, "{peak:?}");
    assert!(peak[8..].iter().all(|&v| v == 0), "heights silent: {peak:?}");
}
