// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! MusicXML `score-partwise` import and export (notes, measures, tempo, metre, key).

use cfa4_time::Tick;

use crate::error::MidiError;
use crate::limits::{DEFAULT_PPQN, MAX_DOCUMENT_BYTES, MAX_XML_DEPTH};
use crate::score::{KeySignature, KeySignatureEvent, MidiNote, MidiTrack, ScoreDocument, TimeSignature};
use crate::tempo::{TempoEvent, TempoMap, TimeSignatureEvent};

/// Parse a MusicXML score-partwise document.
pub fn read_musicxml(xml: &str) -> Result<ScoreDocument, MidiError> {
    if xml.len() > MAX_DOCUMENT_BYTES {
        return Err(MidiError::range("MusicXML size", xml.len().to_string()));
    }
    let doc = roxmltree::Document::parse(xml).map_err(|e| MidiError::invalid("MusicXML", e.to_string()))?;
    let root = doc.root_element();
    if root.tag_name().name() != "score-partwise" {
        return Err(MidiError::invalid("MusicXML", "root is not score-partwise"));
    }
    depth_ok(root, 1)?;

    let title =
        root.descendants().find(|n| n.has_tag_name("work-title") || n.has_tag_name("movement-title")).and_then(|n| n.text()).unwrap_or("Untitled").to_string();

    let mut divisions = i64::from(DEFAULT_PPQN);
    let mut score = ScoreDocument::new(title);
    score.ppqn = DEFAULT_PPQN;
    score.tempo_map = TempoMap::constant_120();
    score.tracks.clear();

    let parts: Vec<_> = root.children().filter(|n| n.has_tag_name("part")).collect();
    if parts.is_empty() {
        return Err(MidiError::invalid("MusicXML", "no part"));
    }

    for (part_index, part) in parts.iter().enumerate() {
        let mut track = MidiTrack::new(part_name(root, *part), (part_index as u8) & 0x0F);
        let mut measure_start_div: i64 = 0;
        for measure in part.children().filter(|n| n.has_tag_name("measure")) {
            let mut cursor_div = measure_start_div;
            let mut measure_len_div = 0i64;
            for node in measure.children().filter(|n| n.is_element()) {
                match node.tag_name().name() {
                    "attributes" => {
                        if let Some(d) = child_text(node, "divisions") {
                            divisions = parse_i64(d, "divisions")?;
                            if divisions <= 0 {
                                return Err(MidiError::invalid("divisions", "must be positive"));
                            }
                        }
                        if let Some(time) = node.children().find(|n| n.has_tag_name("time")) {
                            let num = parse_u8(child_text(time, "beats").unwrap_or("4"), "beats")?;
                            let den = parse_u8(child_text(time, "beat-type").unwrap_or("4"), "beat-type")?;
                            let at = div_to_tick(&score.tempo_map, cursor_div, divisions)?;
                            score.tempo_map.time_signatures.push(TimeSignatureEvent { at, signature: TimeSignature::checked(num, den)? });
                        }
                        if let Some(key) = node.children().find(|n| n.has_tag_name("key")) {
                            let fifths = parse_i8(child_text(key, "fifths").unwrap_or("0"), "fifths")?;
                            let minor = child_text(key, "mode").is_some_and(|m| m.eq_ignore_ascii_case("minor"));
                            let at = div_to_tick(&score.tempo_map, cursor_div, divisions)?;
                            score.key_signatures.push(KeySignatureEvent { at, signature: KeySignature::checked(fifths, minor)? });
                        }
                    }
                    "direction" => {
                        if let Some(sound) = node.descendants().find(|n| n.has_tag_name("sound"))
                            && let Some(tempo) = sound.attribute("tempo")
                        {
                            let bpm = parse_f_tempo(tempo)?;
                            let us = bpm_to_us(bpm)?;
                            let at = div_to_tick(&score.tempo_map, cursor_div, divisions)?;
                            score.tempo_map.tempos.push(TempoEvent { at, microseconds_per_quarter: us });
                        }
                    }
                    "note" => {
                        let is_chord = node.children().any(|n| n.has_tag_name("chord"));
                        let is_rest = node.children().any(|n| n.has_tag_name("rest"));
                        let dur_div = child_text(node, "duration").map(|t| parse_i64(t, "duration")).transpose()?.unwrap_or(0);
                        if dur_div < 0 {
                            return Err(MidiError::invalid("duration", "negative"));
                        }
                        // Chord notes share the previous start; only a non-chord note advances the cursor.
                        let start_div = cursor_div;
                        if !is_rest {
                            let pitch_node = node.children().find(|n| n.has_tag_name("pitch")).ok_or_else(|| MidiError::invalid("note", "missing pitch"))?;
                            let midi_pitch = pitch_to_midi(pitch_node)?;
                            let velocity = 80u8;
                            let start = div_to_tick(&score.tempo_map, start_div, divisions)?;
                            let end = div_to_tick(&score.tempo_map, start_div.saturating_add(dur_div), divisions)?;
                            let duration = if end.0 > start.0 { end - start } else { Tick(1) };
                            track.notes.push(MidiNote::checked(midi_pitch, velocity, start, duration, track.channel)?);
                        }
                        if !is_chord {
                            cursor_div = cursor_div.saturating_add(dur_div);
                            measure_len_div = measure_len_div.saturating_add(dur_div);
                        }
                    }
                    "backup" => {
                        let dur_div = child_text(node, "duration").map(|t| parse_i64(t, "duration")).transpose()?.unwrap_or(0);
                        cursor_div = cursor_div.saturating_sub(dur_div);
                    }
                    "forward" => {
                        let dur_div = child_text(node, "duration").map(|t| parse_i64(t, "duration")).transpose()?.unwrap_or(0);
                        cursor_div = cursor_div.saturating_add(dur_div);
                        measure_len_div = measure_len_div.max(cursor_div.saturating_sub(measure_start_div));
                    }
                    _ => {}
                }
            }
            if measure_len_div <= 0 {
                // empty measure: advance by one bar of current metre if possible
                measure_len_div = divisions.saturating_mul(4);
            }
            measure_start_div = measure_start_div.saturating_add(measure_len_div);
        }
        score.tracks.push(track);
    }

    dedup_tempo(&mut score.tempo_map);
    score.ppqn = u16::try_from(divisions.clamp(1, 0x7FFF)).unwrap_or(DEFAULT_PPQN);
    score.tempo_map.ppqn = score.ppqn;
    score.validate()?;
    Ok(score)
}

/// Write a score-partwise MusicXML document.
pub fn write_musicxml(score: &ScoreDocument) -> Result<String, MidiError> {
    score.validate()?;
    let divisions = i64::from(score.ppqn.max(1));
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<score-partwise version=\"4.0\">\n");
    xml.push_str("  <work><work-title>");
    xml.push_str(&escape(&score.title));
    xml.push_str("</work-title></work>\n");
    xml.push_str("  <part-list>\n");
    for (i, track) in score.tracks.iter().enumerate() {
        xml.push_str(&format!("    <score-part id=\"P{}\"><part-name>{}</part-name></score-part>\n", i + 1, escape(&track.name)));
    }
    if score.tracks.is_empty() {
        xml.push_str("    <score-part id=\"P1\"><part-name>Music</part-name></score-part>\n");
    }
    xml.push_str("  </part-list>\n");

    let tracks: Vec<&MidiTrack> = if score.tracks.is_empty() { Vec::new() } else { score.tracks.iter().collect() };
    if tracks.is_empty() {
        xml.push_str("  <part id=\"P1\">\n    <measure number=\"1\">\n");
        write_attributes(&mut xml, score, divisions)?;
        xml.push_str("    </measure>\n  </part>\n");
    }
    for (i, track) in tracks.iter().enumerate() {
        xml.push_str(&format!("  <part id=\"P{}\">\n", i + 1));
        let ts = score.tempo_map.time_signatures.first().map(|e| e.signature).unwrap_or_default();
        let ticks_per_bar = bar_ticks(score, ts)?;
        let duration = score.duration().0.max(ticks_per_bar.0);
        let mut bar = 1u32;
        let mut bar_start = Tick::ZERO;
        while bar_start.0 < duration || bar == 1 {
            xml.push_str(&format!("    <measure number=\"{bar}\">\n"));
            if bar == 1 {
                write_attributes(&mut xml, score, divisions)?;
                write_tempo_direction(&mut xml, score)?;
            }
            let bar_end = bar_start + ticks_per_bar;
            let mut notes: Vec<MidiNote> = track.notes.iter().copied().filter(|n| n.start.0 >= bar_start.0 && n.start.0 < bar_end.0).collect();
            notes.sort_by_key(|n| (n.start, n.pitch));
            if notes.is_empty() {
                let rest_div = tick_span_to_div(score, ticks_per_bar, divisions)?;
                xml.push_str(&format!("      <note><rest/><duration>{rest_div}</duration></note>\n"));
            } else {
                let mut cursor = bar_start;
                for note in notes {
                    if note.start.0 > cursor.0 {
                        let gap = note.start - cursor;
                        let div = tick_span_to_div(score, gap, divisions)?;
                        if div > 0 {
                            xml.push_str(&format!("      <note><rest/><duration>{div}</duration></note>\n"));
                        }
                    }
                    let dur_ticks = if note.end().0 > bar_end.0 { bar_end - note.start } else { note.duration };
                    let div = tick_span_to_div(score, dur_ticks, divisions)?.max(1);
                    let (step, alter, octave) = midi_to_pitch(note.pitch);
                    xml.push_str("      <note><pitch>");
                    xml.push_str(&format!("<step>{step}</step>"));
                    if alter != 0 {
                        xml.push_str(&format!("<alter>{alter}</alter>"));
                    }
                    xml.push_str(&format!("<octave>{octave}</octave></pitch><duration>{div}</duration></note>\n"));
                    cursor = note.start + dur_ticks;
                }
                if cursor.0 < bar_end.0 {
                    let div = tick_span_to_div(score, bar_end - cursor, divisions)?;
                    if div > 0 {
                        xml.push_str(&format!("      <note><rest/><duration>{div}</duration></note>\n"));
                    }
                }
            }
            xml.push_str("    </measure>\n");
            bar_start = bar_end;
            bar = bar.saturating_add(1);
            if bar > 10_000 {
                return Err(MidiError::range("measure count", bar.to_string()));
            }
            if score.duration().0 == 0 {
                break;
            }
        }
        xml.push_str("  </part>\n");
    }
    xml.push_str("</score-partwise>\n");
    if xml.len() > MAX_DOCUMENT_BYTES {
        return Err(MidiError::range("MusicXML size", xml.len().to_string()));
    }
    Ok(xml)
}

fn write_attributes(xml: &mut String, score: &ScoreDocument, divisions: i64) -> Result<(), MidiError> {
    let ts = score.tempo_map.time_signatures.first().map(|e| e.signature).unwrap_or_default();
    let key = score.key_signatures.first().map(|e| e.signature).unwrap_or_default();
    xml.push_str("      <attributes>\n");
    xml.push_str(&format!("        <divisions>{divisions}</divisions>\n"));
    xml.push_str(&format!("        <key><fifths>{}</fifths><mode>{}</mode></key>\n", key.fifths, if key.minor { "minor" } else { "major" }));
    xml.push_str(&format!("        <time><beats>{}</beats><beat-type>{}</beat-type></time>\n", ts.numerator, ts.denominator));
    xml.push_str("        <clef><sign>G</sign><line>2</line></clef>\n");
    xml.push_str("      </attributes>\n");
    Ok(())
}

fn write_tempo_direction(xml: &mut String, score: &ScoreDocument) -> Result<(), MidiError> {
    let us = score.tempo_map.tempos.first().map(|t| t.microseconds_per_quarter).unwrap_or(500_000);
    if us == 0 {
        return Err(MidiError::Time("tempo is zero".into()));
    }
    let bpm = 60_000_000u64 / u64::from(us);
    xml.push_str(&format!("      <direction><sound tempo=\"{bpm}\"/></direction>\n"));
    Ok(())
}

fn bar_ticks(score: &ScoreDocument, ts: TimeSignature) -> Result<Tick, MidiError> {
    let quarters_num = i64::from(ts.numerator.max(1)).saturating_mul(4);
    let quarters_den = i64::from(ts.denominator.max(1));
    let midi_ticks = i64::from(score.ppqn.max(1)).saturating_mul(quarters_num) / quarters_den;
    score.tempo_map.midi_to_tick(u64::try_from(midi_ticks.max(1)).unwrap_or(1))
}

fn tick_span_to_div(score: &ScoreDocument, span: Tick, divisions: i64) -> Result<i64, MidiError> {
    let midi = score.tempo_map.tick_to_midi(span)?;
    // midi ticks are in score.ppqn; MusicXML duration is in `divisions`.
    let ppqn = i64::from(score.ppqn.max(1));
    if ppqn == 0 {
        return Err(MidiError::Time("ppqn is zero".into()));
    }
    Ok((i64::try_from(midi).unwrap_or(i64::MAX).saturating_mul(divisions) + ppqn / 2) / ppqn)
}

fn div_to_tick(map: &TempoMap, div: i64, divisions: i64) -> Result<Tick, MidiError> {
    if divisions <= 0 {
        return Err(MidiError::invalid("divisions", "must be positive"));
    }
    if div <= 0 {
        return Ok(Tick::ZERO);
    }
    let ppqn = i64::from(map.ppqn.max(1));
    let midi = (div.saturating_mul(ppqn) + divisions / 2) / divisions;
    map.midi_to_tick(u64::try_from(midi.max(0)).unwrap_or(0))
}

fn part_name(root: roxmltree::Node<'_, '_>, part: roxmltree::Node<'_, '_>) -> String {
    let id = part.attribute("id").unwrap_or("");
    root.descendants()
        .find(|n| n.has_tag_name("score-part") && n.attribute("id") == Some(id))
        .and_then(|n| n.children().find(|c| c.has_tag_name("part-name")))
        .and_then(|n| n.text())
        .unwrap_or("Part")
        .to_string()
}

fn child_text<'a>(node: roxmltree::Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.children().find(|n| n.has_tag_name(name)).and_then(|n| n.text())
}

fn parse_i64(s: &str, what: &'static str) -> Result<i64, MidiError> {
    s.trim().parse::<i64>().map_err(|_| MidiError::invalid(what, s.to_string()))
}

fn parse_u8(s: &str, what: &'static str) -> Result<u8, MidiError> {
    s.trim().parse::<u8>().map_err(|_| MidiError::invalid(what, s.to_string()))
}

fn parse_i8(s: &str, what: &'static str) -> Result<i8, MidiError> {
    s.trim().parse::<i8>().map_err(|_| MidiError::invalid(what, s.to_string()))
}

fn parse_f_tempo(s: &str) -> Result<u32, MidiError> {
    // Integer BPM only, to keep edit math off f64 seconds. Fractional tempi round to nearest.
    let t = s.trim();
    if let Ok(v) = t.parse::<u32>() {
        if v == 0 {
            return Err(MidiError::invalid("tempo", "zero"));
        }
        return Ok(v);
    }
    let (whole, frac) = t.split_once('.').ok_or_else(|| MidiError::invalid("tempo", t.to_string()))?;
    let w: u32 = whole.parse().map_err(|_| MidiError::invalid("tempo", t.to_string()))?;
    let first = frac.chars().next().and_then(|c| c.to_digit(10)).unwrap_or(0);
    Ok(if first >= 5 { w.saturating_add(1) } else { w }.max(1))
}

fn bpm_to_us(bpm: u32) -> Result<u32, MidiError> {
    if bpm == 0 {
        return Err(MidiError::Time("BPM is zero".into()));
    }
    Ok(60_000_000 / bpm)
}

fn pitch_to_midi(pitch: roxmltree::Node<'_, '_>) -> Result<u8, MidiError> {
    let step = child_text(pitch, "step").ok_or_else(|| MidiError::invalid("pitch", "missing step"))?;
    let octave = parse_i64(child_text(pitch, "octave").unwrap_or("4"), "octave")?;
    let alter = child_text(pitch, "alter").map(|a| parse_i64(a, "alter")).transpose()?.unwrap_or(0);
    let base = match step {
        "C" | "c" => 0,
        "D" | "d" => 2,
        "E" | "e" => 4,
        "F" | "f" => 5,
        "G" | "g" => 7,
        "A" | "a" => 9,
        "B" | "b" => 11,
        _ => return Err(MidiError::invalid("step", step.to_string())),
    };
    let midi = (octave + 1).saturating_mul(12).saturating_add(base).saturating_add(alter);
    if !(0..=127).contains(&midi) {
        return Err(MidiError::range("pitch", midi.to_string()));
    }
    Ok(midi as u8)
}

fn midi_to_pitch(pitch: u8) -> (&'static str, i8, i8) {
    const STEPS: [(&str, i8); 12] = [("C", 0), ("C", 1), ("D", 0), ("D", 1), ("E", 0), ("F", 0), ("F", 1), ("G", 0), ("G", 1), ("A", 0), ("A", 1), ("B", 0)];
    let pc = (pitch % 12) as usize;
    let (step, alter) = STEPS.get(pc).copied().unwrap_or(("C", 0));
    let octave = (pitch / 12) as i8 - 1;
    (step, alter, octave)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn depth_ok(node: roxmltree::Node<'_, '_>, depth: usize) -> Result<(), MidiError> {
    if depth > MAX_XML_DEPTH {
        return Err(MidiError::range("MusicXML depth", depth.to_string()));
    }
    for child in node.children().filter(|n| n.is_element()) {
        depth_ok(child, depth + 1)?;
    }
    Ok(())
}

fn dedup_tempo(map: &mut TempoMap) {
    map.tempos.sort_by_key(|t| t.at);
    map.tempos.dedup_by_key(|t| t.at);
    map.time_signatures.sort_by_key(|t| t.at);
    map.time_signatures.dedup_by_key(|t| t.at);
}
