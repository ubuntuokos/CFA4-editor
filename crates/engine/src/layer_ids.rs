//! Stable graphic layer ids (CFA4-OPENFILM-CAPABILITY-ADAPTATION-001, OF-1).
//!
//! Every graphic layer of a clip has its own [`uid`](cfa4_project::graphic_design::LayerExtra)
//! that survives reordering, so a command can name a layer without counting positions. Layers
//! saved before the uid existed, and pasted copies that would repeat one, get a new id after the
//! command that opened or changed the project.

use std::collections::BTreeSet;
use std::sync::Arc;

use cfa4_project::{EffectInstance, ItemKind, Project, graphic};

use cfa4_project::gtemplate::layer_uid;

/// An id not in `used` and not 0: the one above the largest, or, when a project file already
/// carries the largest possible id, the smallest free one.
pub(crate) fn free_uid(used: &BTreeSet<u64>) -> u64 {
    match used.last() {
        None => 1,
        // `used` cannot hold every id, so the search ends
        Some(m) => m.checked_add(1).unwrap_or_else(|| (1..*m).find(|n| !used.contains(n)).unwrap_or(0)),
    }
}

fn used_ids(effects: &[EffectInstance]) -> BTreeSet<u64> {
    effects.iter().filter(|e| graphic::is_layer(e)).map(layer_uid).collect()
}

/// The id a new layer of a clip with `effects` gets.
pub(crate) fn next_uid(effects: &[EffectInstance]) -> u64 {
    free_uid(&used_ids(effects))
}

/// Whether a layer of `effects` has no id, or one that an earlier layer already has.
fn needs_ids(effects: &[EffectInstance]) -> bool {
    let mut seen = BTreeSet::new();
    effects.iter().filter(|e| graphic::is_layer(e)).any(|e| {
        let id = layer_uid(e);
        id == 0 || !seen.insert(id)
    })
}

/// Give the layers of `effects` that need one a new id, back to front; the first holder of a
/// repeated id keeps it.
fn assign(effects: &mut [EffectInstance]) {
    let mut used = used_ids(effects);
    let mut seen = BTreeSet::new();
    for e in effects.iter_mut().filter(|e| graphic::is_layer(e)) {
        let id = layer_uid(e);
        if id == 0 || !seen.insert(id) {
            let next = free_uid(&used);
            e.layer.get_or_insert_with(Default::default).uid = next;
            used.insert(next);
            seen.insert(next);
        }
    }
}

/// Assign missing and repeated layer ids everywhere in the project. The project is copied only
/// when something has to change.
pub(crate) fn normalize(project: &mut Arc<Project>) {
    let sequences: Vec<_> = project
        .sequences()
        .filter(|q| matches!(&q.kind, ItemKind::Sequence(sq) if sq.video_tracks.iter().any(|tr| tr.items.iter().any(|t| needs_ids(&t.effects)))))
        .map(|q| q.id)
        .collect();
    let sources: Vec<_> = project.source_graphics.iter().filter(|(_, g)| needs_ids(&g.layers)).map(|(id, _)| *id).collect();
    if sequences.is_empty() && sources.is_empty() {
        return;
    }
    let p = Arc::make_mut(project);
    for id in sequences {
        let Some(sq) = p.sequence_mut(id) else { continue };
        for tr in &mut sq.video_tracks {
            if !tr.items.iter().any(|t| needs_ids(&t.effects)) {
                continue;
            }
            for t in tr.items.iter_mut() {
                if needs_ids(&t.effects) {
                    assign(&mut t.effects);
                }
            }
        }
    }
    for id in sources {
        if let Some(g) = p.source_graphics.get_mut(&id) {
            assign(&mut g.layers);
        }
    }
}
