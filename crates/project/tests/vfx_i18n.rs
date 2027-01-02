//! CFA4-VFX-001 E2 (VFX-I18N-1): the list of VFX interface strings that the Python gate checks
//! (`python/tests/test_vfx_i18n.py`) is the list the effect registry really holds.

use std::collections::BTreeSet;

use cfa4_project::effect::{ParamKind, find_effect};

/// The effects the VFX project added (VFX-5, E5, E9); a new VFX effect gets its id here.
const VFX_EFFECTS: &[&str] = &[
    "spill_suppress",
    "difference_matte",
    "inner_outer_matte",
    "translucent_key",
    "matte_refine",
    "hsl_qualifier",
    "channel_matte",
    "displacement_map",
    "radial_zoom_blur",
    "box_blur",
    "fractal_noise",
    "glow_bloom",
    "polar_coordinates",
    "motion_tile",
    "time_displacement",
    "ripple",
    "fill",
    "minimax",
    "bilateral_blur",
    "particles",
];

const LISTED: &str = include_str!("../../../i18n/required/CFA4-VFX-001.strings");

#[test]
fn the_string_list_matches_the_registry() {
    let mut registry = BTreeSet::new();
    for id in VFX_EFFECTS {
        let def = find_effect(id).unwrap_or_else(|| panic!("no effect {id}"));
        registry.insert(def.name);
        for p in &def.params {
            registry.insert(p.label);
            registry.extend(p.group);
            if let ParamKind::Choice(choices) = p.kind {
                registry.extend(choices.iter().copied());
            }
        }
    }
    let listed: BTreeSet<&str> = LISTED.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let missing: Vec<_> = registry.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&registry).collect();
    assert!(missing.is_empty() && stale.is_empty(), "i18n/required/CFA4-VFX-001.strings: add {missing:?}, remove {stale:?}");
}
