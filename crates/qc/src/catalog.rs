//! The checks CFA4 QC knows: stable ids, what each measures and in which unit.
//!
//! A profile may only name checks listed here, so a typo in a profile is an error instead of a
//! check that silently never runs. Ids are part of the report format: never rename one, add a new
//! id instead.

use serde::Serialize;

/// What a check reports as its measured value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Measure {
    /// A number in [`CheckInfo::unit`], compared with the profile's bounds.
    Value,
    /// No number: the check passes or fails on what it finds (events, missing streams).
    Findings,
}

/// One known check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckInfo {
    pub id: &'static str,
    /// Plan section the check belongs to (4.1 input, 4.2 integrity, 4.3 audio, 4.4 picture, captions).
    pub group: &'static str,
    pub title: &'static str,
    pub measure: Measure,
    /// Unit of the measured value ("" for [`Measure::Findings`]).
    pub unit: &'static str,
}

const fn value(id: &'static str, group: &'static str, title: &'static str, unit: &'static str) -> CheckInfo {
    CheckInfo { id, group, title, measure: Measure::Value, unit }
}

const fn findings(id: &'static str, group: &'static str, title: &'static str) -> CheckInfo {
    CheckInfo { id, group, title, measure: Measure::Findings, unit: "" }
}

/// Every check, in report order.
pub const CHECKS: &[CheckInfo] = &[
    // 4.1 input pre-check
    findings("probe.open", "input", "File opens and lists its streams"),
    findings("probe.video", "input", "Video stream parameters (codec, size, rate, time base, pixel format)"),
    findings("probe.color", "input", "Colour primaries, transfer, matrix and HDR metadata"),
    findings("probe.audio", "input", "Audio sample rate, channel count and layout"),
    findings("probe.timecode", "input", "Timecode track present, start timecode and a continuous counter"),
    findings("probe.consistency", "input", "Missing or contradicting critical metadata"),
    // 4.1 format requirements of a `cfa4-qc-profile/2` target
    findings("probe.container", "input", "Container against the profile's allowed containers"),
    findings("probe.videoFormat", "input", "Video codec, size, bit depth, chroma subsampling and alpha against the profile"),
    findings("probe.colorTarget", "input", "Colour primaries, transfer, matrix and range against the profile"),
    findings("probe.audioFormat", "input", "Audio codec, sample rate, bit depth and channels against the profile"),
    // 4.2 integrity after render
    findings("integrity.decode", "integrity", "Full decode of every stream"),
    value("integrity.frameCount", "integrity", "Frame count minus the render plan's", "frames"),
    value("integrity.duration", "integrity", "Duration minus the render plan's", "ms"),
    findings("integrity.frames", "integrity", "Damaged, missing or unexpectedly repeated frames"),
    value("integrity.avOffset", "integrity", "Audio end minus video end", "ms"),
    findings("integrity.streams", "integrity", "Expected audio tracks, channel layout and subtitle streams"),
    // 4.3 audio
    findings("audio.silence", "audio", "Silence and unexpected audio gaps"),
    value("audio.clipping", "audio", "Clipped samples", "samples"),
    value("audio.truePeak", "audio", "Maximum true peak (ITU-R BS.1770)", "dBTP"),
    value("audio.loudness", "audio", "Integrated loudness (ITU-R BS.1770 / EBU R128)", "LUFS"),
    value("audio.loudnessRange", "audio", "Loudness range (EBU Tech 3342)", "LU"),
    findings("audio.layout", "audio", "Channel layout and track choice against the export settings"),
    // MXF container metadata (TV-F1)
    findings("mxf.as11", "input", "AS-11 / UK DPP metadata against its shim (MXF)"),
    findings("mxf.mca", "input", "Multichannel audio channel labelling (MXF, ST 377-4)"),
    // 4.4 picture
    findings("video.contactSheet", "picture", "Contact sheet of selected frames"),
    findings("video.scan", "picture", "Declared field order against measured combing (interlaced or progressive)"),
    findings("video.black", "picture", "Black or blank frames"),
    findings("video.frozen", "picture", "Frozen picture (the same picture held for two seconds or more)"),
    findings(
        "video.flash",
        "picture",
        "Flash pre-screen (more than 3 general, area-weighted or red flashes in a second, regular stripe patterns; information, not certification)",
    ),
    value("video.clipBlack", "picture", "Pixels clipped to black", "%"),
    value("video.clipWhite", "picture", "Pixels clipped to white", "%"),
    value("video.referenceSsim", "picture", "SSIM of export frames against preview references", "SSIM"),
    // Captions (TV-F1d): rules on a caption file given with the run
    findings("captions.empty", "captions", "Cues without visible text"),
    findings("captions.order", "captions", "Cues that end before they start or start before the cue before them"),
    findings("captions.overlap", "captions", "Cues that overlap the next cue"),
    findings("captions.duration", "captions", "Cue on screen too short (under 833 ms) or too long (over 7 s)"),
    findings("captions.readingSpeed", "captions", "Reading speed above 17 characters per second"),
    findings("captions.lineLength", "captions", "Lines longer than 42 characters"),
    findings("captions.lineCount", "captions", "More than two lines in a cue"),
    // 4.5 second opinion (a second, independent media engine reads the file too)
    findings("crosscheck.streams", "crosscheck", "Streams, codecs, picture size and audio layout against the second engine"),
    value("crosscheck.duration", "crosscheck", "Duration minus the second engine's", "ms"),
    value("crosscheck.frameCount", "crosscheck", "Decoded picture count minus the second engine's", "frames"),
    value("crosscheck.loudness", "crosscheck", "Integrated loudness minus that of the second engine's decode", "LU"),
];

/// The check with this id.
pub fn check(id: &str) -> Option<&'static CheckInfo> {
    CHECKS.iter().find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_units_match_measure() {
        for (i, c) in CHECKS.iter().enumerate() {
            assert!(CHECKS.iter().skip(i + 1).all(|d| d.id != c.id), "duplicate id {}", c.id);
            assert_eq!(c.unit.is_empty(), c.measure == Measure::Findings, "{}", c.id);
        }
        assert!(check("audio.loudness").is_some());
        assert!(check("audio.loudnes").is_none());
    }
}
