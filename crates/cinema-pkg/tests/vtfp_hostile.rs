//! Virtual track fingerprints on odd compositions (plan ch.8 items 6 and 8, CC-8b): duplicate
//! identifiers, stereo resources, and the spellings that must not change a fingerprint.

use cfa4_cinema_pkg::vtfp;

const IMG: &str = "11111111-2222-3333-4444-555555555555";
const AUD: &str = "66666666-7777-8888-9999-000000000000";
const F1: &str = "aaaaaaaa-bbbb-cccc-dddd-000000000001";
const F2: &str = "aaaaaaaa-bbbb-cccc-dddd-000000000002";
const F3: &str = "aaaaaaaa-bbbb-cccc-dddd-000000000003";

fn cpl(sequences: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<CompositionPlaylist xmlns="http://www.smpte-ra.org/schemas/2067-3/2016" xmlns:cc="http://www.smpte-ra.org/schemas/2067-2/2016"><SegmentList>{sequences}</SegmentList></CompositionPlaylist>"#
    )
}

fn segment(seqs: &str) -> String {
    format!("<Segment><SequenceList>{seqs}</SequenceList></Segment>")
}

fn mono(kind: &str, track: &str, file: &str, entry: u64, dur: u64) -> String {
    format!(
        "<cc:{kind}><TrackId>urn:uuid:{track}</TrackId><ResourceList><Resource><IntrinsicDuration>1000</IntrinsicDuration><EntryPoint>{entry}</EntryPoint><SourceDuration>{dur}</SourceDuration><TrackFileId>urn:uuid:{file}</TrackFileId></Resource></ResourceList></cc:{kind}>"
    )
}

fn stereo(track: &str, left: &str, right: &str) -> String {
    let eye = |tag: &str, f: &str| format!("<{tag}><TrackFileId>urn:uuid:{f}</TrackFileId><SourceDuration>50</SourceDuration></{tag}>");
    format!(
        "<cc:StereoImageTrackFileResource><TrackId>urn:uuid:{track}</TrackId><ResourceList><Resource><IntrinsicDuration>1000</IntrinsicDuration>{}{}</Resource></ResourceList></cc:StereoImageTrackFileResource>",
        eye("LeftEye", left),
        eye("RightEye", right)
    )
}

fn fp(xml: &str, id: &str) -> String {
    vtfp::fingerprint(xml, id).unwrap().to_urn()
}

#[test]
fn different_content_gives_a_different_fingerprint() {
    let base = fp(&cpl(&segment(&mono("MainImageSequence", IMG, F1, 0, 100))), IMG);
    for (what, xml) in [
        ("other track file", mono("MainImageSequence", IMG, F2, 0, 100)),
        ("other entry point", mono("MainImageSequence", IMG, F1, 1, 100)),
        ("other duration", mono("MainImageSequence", IMG, F1, 0, 101)),
    ] {
        assert_ne!(fp(&cpl(&segment(&xml)), IMG), base, "{what}");
    }
}

#[test]
fn stereo_resources_depend_on_each_eye_and_their_order() {
    let lr = fp(&cpl(&segment(&stereo(IMG, F1, F2))), IMG);
    assert_ne!(fp(&cpl(&segment(&stereo(IMG, F1, F3))), IMG), lr, "another right eye");
    assert_ne!(fp(&cpl(&segment(&stereo(IMG, F3, F2))), IMG), lr, "another left eye");
    assert_ne!(fp(&cpl(&segment(&stereo(IMG, F2, F1))), IMG), lr, "eyes swapped");
    assert_eq!(fp(&cpl(&segment(&stereo(IMG, F1, F2))), IMG), lr, "same stereo content, same fingerprint");
}

#[test]
fn spelling_of_the_identifiers_does_not_matter() {
    let xml = cpl(&segment(&mono("MainImageSequence", IMG, F1, 0, 100)));
    let upper = xml.replace(F1, &F1.to_uppercase()).replace(IMG, &IMG.to_uppercase());
    assert_eq!(fp(&upper, IMG), fp(&xml, IMG));
    assert_eq!(fp(&xml, &format!("urn:uuid:{}", IMG.to_uppercase())), fp(&xml, IMG));
}

#[test]
fn a_track_spread_over_two_segments_is_one_timeline() {
    let one = cpl(&segment(&mono("MainImageSequence", IMG, F1, 0, 200)));
    let two = cpl(&format!("{}{}", segment(&mono("MainImageSequence", IMG, F1, 0, 100)), segment(&mono("MainImageSequence", IMG, F1, 100, 100))));
    assert_eq!(fp(&one, IMG), fp(&two, IMG));
    assert_eq!(vtfp::virtual_tracks(&two).unwrap().iter().map(|t| t.resources).collect::<Vec<_>>(), [2]);
}

#[test]
fn one_track_id_for_different_sequence_types_is_refused() {
    // An image and an audio sequence cannot be the same virtual track.
    let xml = cpl(&segment(&format!("{}{}", mono("MainImageSequence", IMG, F1, 0, 100), mono("MainAudioSequence", IMG, F2, 0, 100))));
    assert!(vtfp::virtual_tracks(&xml).is_err(), "virtual_tracks");
    assert!(vtfp::fingerprint(&xml, IMG).is_err(), "fingerprint");
}

#[test]
fn the_same_content_in_two_tracks_has_one_fingerprint() {
    let xml = cpl(&segment(&format!("{}{}", mono("MainImageSequence", IMG, F1, 0, 100), mono("MainAudioSequence", AUD, F1, 0, 100))));
    assert_eq!(vtfp::virtual_tracks(&xml).unwrap().len(), 2);
    // A fingerprint identifies the timeline, not the track id or the kind of sequence.
    assert_eq!(fp(&xml, IMG), fp(&xml, AUD));
}
