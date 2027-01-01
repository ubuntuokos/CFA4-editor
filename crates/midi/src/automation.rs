// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Channel automation the offline synths follow: volume (CC 7), pan (CC 10), expression (CC 11),
//! the sustain pedal (CC 64) and pitch bend (±2 semitones, the General MIDI default).
//! Other controllers and aftertouch have no effect on the built-in voices.

use std::collections::BTreeMap;

use crate::score::{MidiNote, ScoreDocument};

/// Semitones at full pitch bend.
const BEND_RANGE: f64 = 2.0;

/// Stepped values over time: `(frame, value)`, sorted, one entry per frame.
#[derive(Debug, Default)]
struct Curve(Vec<(usize, f32)>);

impl Curve {
    fn new(points: BTreeMap<usize, f32>) -> Self {
        Self(points.into_iter().collect())
    }
}

/// Reads one curve at rising frames.
pub(crate) struct Cursor<'a> {
    rest: &'a [(usize, f32)],
    value: f32,
}

impl<'a> Cursor<'a> {
    fn new(curve: Option<&'a Curve>, frame: usize, default: f32) -> Self {
        let points = curve.map_or(&[][..], |c| &c.0);
        let next = points.partition_point(|(at, _)| *at <= frame);
        let value = next.checked_sub(1).and_then(|i| points.get(i)).map_or(default, |(_, v)| *v);
        Self { rest: points.get(next..).unwrap_or(&[]), value }
    }

    pub(crate) fn at(&mut self, frame: usize) -> f32 {
        while let Some((&(at, value), rest)) = self.rest.split_first() {
            if at > frame {
                break;
            }
            self.value = value;
            self.rest = rest;
        }
        self.value
    }
}

#[derive(Debug, Default)]
struct Channel {
    volume: Curve,
    expression: Curve,
    pan: Curve,
    bend: Curve,
    /// Pedal state changes: `true` while the pedal is down.
    pedal: Vec<(usize, bool)>,
}

/// The automation of one score at one sample rate.
pub(crate) struct Automation {
    channels: Vec<Channel>,
    /// Where a pedal that is never lifted lets go.
    end: usize,
}

/// What one voice reads while it sounds.
pub(crate) struct Voice<'a> {
    volume: Cursor<'a>,
    expression: Cursor<'a>,
    pan: Cursor<'a>,
    bend: Cursor<'a>,
}

impl Voice<'_> {
    /// Left gain, right gain and pitch ratio at `frame`.
    pub(crate) fn at(&mut self, frame: usize) -> (f32, f32, f64) {
        // General MIDI: both level controllers follow a square curve.
        let level = self.volume.at(frame).powi(2) * self.expression.at(frame).powi(2);
        let pan = self.pan.at(frame);
        let ratio = (f64::from(self.bend.at(frame)) * BEND_RANGE / 12.0).exp2();
        (level * (1.0 - pan).min(1.0), level * (1.0 + pan).min(1.0), ratio)
    }
}

fn frame_of(at: cfa4_time::Tick, sample_rate: u32) -> usize {
    usize::try_from(at.to_units_floor(i64::from(sample_rate))).unwrap_or(0)
}

impl Automation {
    pub(crate) fn new(score: &ScoreDocument, sample_rate: u32) -> Self {
        type Points = BTreeMap<usize, f32>;
        let mut raw: Vec<[Points; 5]> = (0..16).map(|_| Default::default()).collect();
        for track in &score.tracks {
            // Stable by time, so of two events on one frame the later one wins.
            let mut controls: Vec<_> = track.controls.iter().collect();
            controls.sort_by_key(|c| c.at);
            for cc in controls {
                let slot = match cc.controller {
                    7 => 0,
                    11 => 1,
                    10 => 2,
                    64 => 4,
                    _ => continue,
                };
                let value = match cc.controller {
                    10 => ((f32::from(cc.value) - 64.0) / 63.0).clamp(-1.0, 1.0),
                    64 => f32::from(u8::from(cc.value >= 64)),
                    _ => f32::from(cc.value) / 127.0,
                };
                if let Some(points) = raw.get_mut(usize::from(cc.channel)).and_then(|c| c.get_mut(slot)) {
                    points.insert(frame_of(cc.at, sample_rate), value);
                }
            }
            let mut bends: Vec<_> = track.bends.iter().collect();
            bends.sort_by_key(|b| b.at);
            for bend in bends {
                if let Some(channel) = raw.get_mut(usize::from(bend.channel)) {
                    channel[3].insert(frame_of(bend.at, sample_rate), f32::from(bend.value) / 8192.0);
                }
            }
        }
        let channels = raw
            .into_iter()
            .map(|[volume, expression, pan, bend, pedal]| Channel {
                volume: Curve::new(volume),
                expression: Curve::new(expression),
                pan: Curve::new(pan),
                bend: Curve::new(bend),
                pedal: pedal.into_iter().map(|(at, v)| (at, v > 0.5)).collect(),
            })
            .collect();
        Self { channels, end: frame_of(score.duration(), sample_rate) }
    }

    /// The frame where the key and the pedal have both let go of the note.
    pub(crate) fn release(&self, note: &MidiNote, sample_rate: u32) -> usize {
        let off = frame_of(note.end(), sample_rate);
        let Some(channel) = self.channels.get(usize::from(note.channel)) else { return off };
        let next = channel.pedal.partition_point(|(at, _)| *at <= off);
        let down = next.checked_sub(1).and_then(|i| channel.pedal.get(i)).is_some_and(|p| p.1);
        if !down {
            return off;
        }
        channel.pedal.get(next..).and_then(|later| later.iter().find(|p| !p.1)).map_or(self.end.max(off), |p| p.0)
    }

    pub(crate) fn voice(&self, channel: u8, frame: usize) -> Voice<'_> {
        let channel = self.channels.get(usize::from(channel));
        Voice {
            volume: Cursor::new(channel.map(|c| &c.volume), frame, 1.0),
            expression: Cursor::new(channel.map(|c| &c.expression), frame, 1.0),
            pan: Cursor::new(channel.map(|c| &c.pan), frame, 0.0),
            bend: Cursor::new(channel.map(|c| &c.bend), frame, 0.0),
        }
    }
}
