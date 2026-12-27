//! Render graph tests (F3-1): determinism, exact invalidation, the bounds, and that the graph's
//! temporal dependency agrees with the track model the renderer reads.

use super::*;
use cfa4_media::generators::GeneratorSource;
use cfa4_media::{Generator, MediaSource};
use cfa4_project::{Label, MediaClip, MediaRef, ParamValue, SequenceSettings, TrackKind};
use cfa4_time::{FrameRate, TICKS_PER_SECOND};

const R: FrameRate = FrameRate::FPS_24;

struct Scene {
    p: Project,
    seq: ItemId,
}

fn scene(tracks: usize) -> Scene {
    let mut p = Project::new("graph");
    let seq = p.new_sequence("s", SequenceSettings { width: 320, height: 180, frame_rate: R, ..Default::default() }, tracks, 0, None);
    Scene { p, seq }
}

fn matte(p: &mut Project, c: [f32; 4]) -> ItemId {
    let g = GeneratorSource::new(Generator::ColorMatte { color: c }, 320, 180, R, Tick(10 * TICKS_PER_SECOND));
    let info = g.info().clone();
    p.add_item(
        &info.name.clone(),
        Label::Iris,
        ItemKind::Media(MediaClip {
            media: MediaRef::Generator(g.generator.clone()),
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
    )
}

fn place_at(p: &mut Project, seq: ItemId, track: usize, item: ItemId, start: i64, frames: i64) -> ClipId {
    let mut ti = p.make_track_item(item, TrackKind::Video, Tick(start * R.tick_of(1).0), TimeRange::new(Tick::ZERO, R.tick_of(frames)), R).unwrap();
    ti.scale_to_frame = true;
    let id = ti.id;
    let s = p.sequence_mut(seq).unwrap();
    s.video_tracks[track].items.push(ti.into());
    s.video_tracks[track].sort();
    id
}

fn clip_mut(s: &mut Scene, c: ClipId) -> &mut TrackItem {
    s.p.sequence_mut(s.seq).unwrap().find_item_mut(c).unwrap().1
}

fn kinds(g: &RenderGraph, ids: &[NodeId]) -> Vec<NodeKind> {
    ids.iter().filter_map(|i| g.node(*i)).map(|n| n.kind).collect()
}

/// Two tracks, two clips on the lower one and one on the upper.
fn two_tracks() -> (Scene, ClipId, ClipId, ClipId, ItemId) {
    let mut s = scene(2);
    let red = matte(&mut s.p, [1.0, 0.0, 0.0, 1.0]);
    let blue = matte(&mut s.p, [0.0, 0.0, 1.0, 1.0]);
    let a = place_at(&mut s.p, s.seq, 0, red, 0, 24);
    let b = place_at(&mut s.p, s.seq, 0, red, 24, 24);
    let c = place_at(&mut s.p, s.seq, 1, blue, 0, 48);
    (s, a, b, c, red)
}

#[test]
fn the_same_project_always_gives_the_same_hashes() {
    let (s, ..) = two_tracks();
    let g1 = RenderGraph::build(&s.p, s.seq).unwrap();
    let g2 = RenderGraph::build(&s.p, s.seq).unwrap();
    let h = |g: &RenderGraph| g.nodes().iter().map(|n| n.hash).collect::<Vec<_>>();
    assert_eq!(h(&g1), h(&g2));
    assert_eq!(g1.root_hash(), g2.root_hash());
    assert_eq!(g1.root_hash().to_hex().len(), 64);
    // a clone of the project (an undo snapshot) hashes the same
    let g3 = RenderGraph::build(&s.p.clone(), s.seq).unwrap();
    assert_eq!(g1.root_hash(), g3.root_hash());
}

#[test]
fn nodes_are_stored_inputs_first_and_the_root_is_last() {
    let (s, ..) = two_tracks();
    let g = RenderGraph::build(&s.p, s.seq).unwrap();
    for (i, n) in g.nodes().iter().enumerate() {
        assert!(n.inputs.iter().all(|x| (x.0 as usize) < i), "node {i} reads a later node");
    }
    assert_eq!(g.root().0 as usize, g.nodes().len() - 1);
    assert_eq!(g.node(g.root()).unwrap().kind, NodeKind::Sequence(s.seq));
    // a shared source is one node: red feeds two clips
    let sources = g.nodes().iter().filter(|n| matches!(n.kind, NodeKind::Source(_))).count();
    assert_eq!(sources, 2);
}

#[test]
fn an_effect_change_invalidates_exactly_what_depends_on_it() {
    let (mut s, a, b, c, _) = two_tracks();
    let old = RenderGraph::build(&s.p, s.seq).unwrap();
    assert!(RenderGraph::build(&s.p, s.seq).unwrap().changed_since(&old).is_empty());
    let it = clip_mut(&mut s, a);
    it.effect_mut("motion").unwrap().params.get_mut("scale").unwrap().value = ParamValue::Float(50.0);
    let new = RenderGraph::build(&s.p, s.seq).unwrap();
    let changed = kinds(&new, &new.changed_since(&old));
    let clip = |id| NodeKind::Clip { sequence: s.seq, track: if id == c { 1 } else { 0 }, clip: id };
    assert!(changed.contains(&clip(a)));
    assert!(changed.contains(&NodeKind::Track { sequence: s.seq, track: 0 }));
    assert!(changed.contains(&NodeKind::Sequence(s.seq)));
    // the other clip of that track, the other track and every source stay valid
    assert!(!changed.contains(&clip(b)));
    assert!(!changed.contains(&clip(c)));
    assert!(!changed.contains(&NodeKind::Track { sequence: s.seq, track: 1 }));
    assert!(!changed.iter().any(|k| matches!(k, NodeKind::Source(_))));
    assert_eq!(changed.len(), 3);
}

#[test]
fn a_source_change_reaches_every_clip_that_uses_it() {
    let (mut s, a, b, c, red) = two_tracks();
    let old = RenderGraph::build(&s.p, s.seq).unwrap();
    let kind = &mut s.p.item_mut(red).unwrap().kind;
    let ItemKind::Media(m) = kind else { panic!("media item expected") };
    m.media = MediaRef::Generator(Generator::ColorMatte { color: [0.5, 0.0, 0.0, 1.0] });
    let new = RenderGraph::build(&s.p, s.seq).unwrap();
    let changed = kinds(&new, &new.changed_since(&old));
    assert!(changed.contains(&NodeKind::Source(red)));
    for id in [a, b] {
        assert!(changed.contains(&NodeKind::Clip { sequence: s.seq, track: 0, clip: id }));
    }
    assert!(!changed.contains(&NodeKind::Clip { sequence: s.seq, track: 1, clip: c }), "the blue clip does not read red");
    assert!(!changed.contains(&NodeKind::Track { sequence: s.seq, track: 1 }));
}

#[test]
fn names_labels_and_markers_do_not_invalidate() {
    let (mut s, a, ..) = two_tracks();
    let old = RenderGraph::build(&s.p, s.seq).unwrap();
    let it = clip_mut(&mut s, a);
    it.name = "renamed".into();
    it.label = Label::Rose;
    let seq = s.p.sequence_mut(s.seq).unwrap();
    seq.mark_in = Some(Tick(5));
    let new = RenderGraph::build(&s.p, s.seq).unwrap();
    assert!(new.changed_since(&old).is_empty());
    assert_eq!(new.root_hash(), old.root_hash());
}

#[test]
fn toggling_a_clip_or_a_track_changes_the_hash() {
    let (mut s, a, ..) = two_tracks();
    let old = RenderGraph::build(&s.p, s.seq).unwrap();
    clip_mut(&mut s, a).enabled = false;
    let off_clip = RenderGraph::build(&s.p, s.seq).unwrap();
    assert_ne!(off_clip.root_hash(), old.root_hash());
    s.p.sequence_mut(s.seq).unwrap().video_tracks[1].enabled = false;
    let off_track = RenderGraph::build(&s.p, s.seq).unwrap();
    assert_ne!(off_track.root_hash(), off_clip.root_hash());
}

#[test]
fn sequence_settings_change_the_root_only() {
    let (mut s, ..) = two_tracks();
    let old = RenderGraph::build(&s.p, s.seq).unwrap();
    s.p.sequence_mut(s.seq).unwrap().settings.width = 640;
    let new = RenderGraph::build(&s.p, s.seq).unwrap();
    assert_eq!(kinds(&new, &new.changed_since(&old)), vec![NodeKind::Sequence(s.seq)]);
}

#[test]
fn the_clips_feeding_a_frame_match_the_track_model() {
    let (mut s, a, b, c, _) = two_tracks();
    // a gap and a disabled clip: track 0 gets a third clip with a hole before it
    let red = matte(&mut s.p, [0.0, 1.0, 0.0, 1.0]);
    let d = place_at(&mut s.p, s.seq, 0, red, 60, 12);
    clip_mut(&mut s, b).enabled = false;
    let g = RenderGraph::build(&s.p, s.seq).unwrap();
    let seq = s.p.sequence(s.seq).unwrap();
    for frame in 0..80 {
        let t = R.tick_of(frame);
        let expected: Vec<ClipId> =
            seq.video_tracks.iter().filter(|tr| tr.enabled).filter_map(|tr| tr.item_at(t)).filter(|it| it.enabled).map(|it| it.id).collect();
        let got: Vec<ClipId> = g
            .active_clips_at(t)
            .iter()
            .filter_map(|n| match g.node(*n).map(|n| n.kind) {
                Some(NodeKind::Clip { clip, .. }) => Some(clip),
                _ => None,
            })
            .collect();
        assert_eq!(got, expected, "frame {frame}");
    }
    let _ = (a, c, d);
}

#[test]
fn a_sequence_that_contains_itself_is_an_error_not_a_hang() {
    let mut s = scene(1);
    let inner = s.p.new_sequence("inner", SequenceSettings { width: 320, height: 180, frame_rate: R, ..Default::default() }, 1, 0, None);
    place_at(&mut s.p, s.seq, 0, inner, 0, 24);
    place_at(&mut s.p, inner, 0, s.seq, 0, 24);
    assert_eq!(RenderGraph::build(&s.p, s.seq).unwrap_err(), GraphError::Cycle(s.seq));
    let direct = s.seq;
    place_at(&mut s.p, direct, 0, direct, 30, 6);
    assert!(matches!(RenderGraph::build(&s.p, direct), Err(GraphError::Cycle(_))));
}

#[test]
fn a_nested_sequence_is_one_shared_sub_graph() {
    let mut s = scene(1);
    let inner = s.p.new_sequence("inner", SequenceSettings { width: 320, height: 180, frame_rate: R, ..Default::default() }, 1, 0, None);
    let m = matte(&mut s.p, [1.0, 1.0, 0.0, 1.0]);
    place_at(&mut s.p, inner, 0, m, 0, 24);
    place_at(&mut s.p, s.seq, 0, inner, 0, 24);
    place_at(&mut s.p, s.seq, 0, inner, 24, 24);
    let g = RenderGraph::build(&s.p, s.seq).unwrap();
    let seqs = g.nodes().iter().filter(|n| matches!(n.kind, NodeKind::Sequence(_))).count();
    assert_eq!(seqs, 2, "outer and one shared inner");
    // editing the inner sequence invalidates the outer one
    let old = g;
    let c = s.p.sequence(inner).unwrap().video_tracks[0].items[0].id;
    let it = s.p.sequence_mut(inner).unwrap().find_item_mut(c).unwrap().1;
    it.effect_mut("motion").unwrap().params.get_mut("scale").unwrap().value = ParamValue::Float(10.0);
    let new = RenderGraph::build(&s.p, s.seq).unwrap();
    assert_ne!(new.root_hash(), old.root_hash());
    assert!(kinds(&new, &new.changed_since(&old)).contains(&NodeKind::Sequence(inner)));
}

#[test]
fn bounds_turn_into_errors() {
    let (s, ..) = two_tracks();
    assert_eq!(RenderGraph::build_limited(&s.p, s.seq, 3, MAX_DEPTH).unwrap_err(), GraphError::TooLarge);
    assert!(RenderGraph::build_limited(&s.p, s.seq, 64, MAX_DEPTH).is_ok());
    // nesting: each sequence holds one clip of the previous one
    let mut p = Project::new("deep");
    let mut prev = p.new_sequence("n0", SequenceSettings { width: 320, height: 180, frame_rate: R, ..Default::default() }, 1, 0, None);
    let m = matte(&mut p, [1.0, 0.0, 0.0, 1.0]);
    place_at(&mut p, prev, 0, m, 0, 24);
    for i in 1..6 {
        let next = p.new_sequence(&format!("n{i}"), SequenceSettings { width: 320, height: 180, frame_rate: R, ..Default::default() }, 1, 0, None);
        place_at(&mut p, next, 0, prev, 0, 24);
        prev = next;
    }
    assert!(RenderGraph::build_limited(&p, prev, 1000, 6).is_ok());
    assert_eq!(RenderGraph::build_limited(&p, prev, 1000, 5).unwrap_err(), GraphError::TooDeep);
}

#[test]
fn a_missing_sequence_is_reported() {
    let (s, ..) = two_tracks();
    assert_eq!(RenderGraph::build(&s.p, ItemId(u64::MAX)).unwrap_err(), GraphError::MissingItem(ItemId(u64::MAX)));
}
