//! The render graph feature flag (CFA4-RENDER-INTEGRATION-PLAN-001 F3-7): flag off is the old path,
//! flag on only adds the graph's root hash, the frames stay bit-identical.

use super::*;

fn pipe(on: bool) -> (pipeline::Pipeline, cfa4_render::SourceMap) {
    let (p, seq, m) = crate::tests::project();
    let s = ExportSettings::default();
    (pipeline::Pipeline::new(p, seq, &s, false).unwrap().with_render_graph(on), m)
}

#[test]
fn flag_off_builds_no_graph() {
    let (off, _) = pipe(false);
    assert_eq!(off.render_graph_hash(), None);
}

#[test]
fn flag_on_gives_a_stable_hash_and_bit_identical_frames() {
    let (off, m) = pipe(false);
    let (on, _) = pipe(true);
    let (on2, _) = pipe(true);
    let h = on.render_graph_hash().expect("a graph hash with the flag on");
    assert_eq!(h.len(), 64, "a BLAKE3 hash in hex");
    assert_eq!(on2.render_graph_hash().as_deref(), Some(h.as_str()), "the same project, the same hash");
    for f in [0, 1, 7, 23] {
        assert_eq!(off.frame(f, &m), on.frame(f, &m), "frame {f} differs with the flag on");
    }
}
