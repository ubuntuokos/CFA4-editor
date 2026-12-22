//! M5 Sound Design: deterministic procedural render, multi-layer mix, catalogue search, offline AI.

use cfa4_sfx::{
    AiFoleyProvider, AiFoleyRequest, CatalogQuery, ClothParams, DEFAULT_SAMPLE_RATE, EngineParams, FoleyLayer, FootstepParams, HumParams, ImpactParams,
    OfflineAiFoley, ProceduralKind, RainParams, SfxCatalogEntry, SfxCategory, SoundDesignScene, Tick, WaterParams, WindParams, default_ai_foley_provider,
    render_ai_or_procedural, render_mono, search_catalog,
};

fn kinds() -> Vec<ProceduralKind> {
    vec![
        ProceduralKind::Impact(ImpactParams::default()),
        ProceduralKind::Footstep(FootstepParams::default()),
        ProceduralKind::ClothRustle(ClothParams::default()),
        ProceduralKind::Wind(WindParams::default()),
        ProceduralKind::Rain(RainParams::default()),
        ProceduralKind::Water(WaterParams::default()),
        ProceduralKind::EngineRpm(EngineParams::default()),
        ProceduralKind::MechanicalHum(HumParams::default()),
    ]
}

fn tenth_second(sample_rate: u32) -> Tick {
    Tick::from_units(i64::from(sample_rate / 10), i64::from(sample_rate))
}

#[test]
fn every_generator_is_deterministic_at_441_48_and_96_khz() {
    for &sr in &[44_100u32, 48_000, 96_000] {
        let frames = (sr / 20) as usize;
        for kind in kinds() {
            let a = render_mono(&kind, sr, frames, 11).unwrap();
            let b = render_mono(&kind, sr, frames, 11).unwrap();
            assert_eq!(a, b, "{kind:?} at {sr}");
            assert!(a.iter().all(|s| s.is_finite()));
            assert!(a.iter().any(|s| s.abs() > 0.0001), "{kind:?} at {sr} silent");
        }
    }
}

#[test]
fn multilayer_mix_respects_tick_offsets_at_three_rates() {
    for &sr in &[44_100u32, 48_000, 96_000] {
        let half = tenth_second(sr);
        let full = Tick::from_units(i64::from(sr / 5), i64::from(sr));
        let mut scene = SoundDesignScene::new(sr, 2, full).unwrap();
        let mut a = FoleyLayer::new("step", ProceduralKind::Footstep(FootstepParams::default()), Tick::ZERO, half, 1);
        a.pan = -0.4;
        a.fade_in = Tick::from_units(i64::from(sr / 100), i64::from(sr));
        scene.push(a).unwrap();
        let mut b = FoleyLayer::new("rain", ProceduralKind::Rain(RainParams::default()), half, half, 2);
        b.gain = 0.7;
        b.pan = 0.5;
        scene.push(b).unwrap();
        let mixed = scene.render().unwrap();
        let again = scene.render().unwrap();
        assert_eq!(mixed, again);
        assert_eq!(mixed.sample_rate, sr);
        assert_eq!(mixed.channels(), 2);
        assert_eq!(mixed.frames(), (sr / 5) as usize);
        assert!(mixed.planes.iter().flatten().all(|s| s.is_finite()));

        let n = mixed.frames() / 2;
        let first_half_energy: f32 = mixed.planes[0][..n].iter().map(|s| s.abs()).sum();
        let second_half_energy: f32 = mixed.planes[0][n..].iter().map(|s| s.abs()).sum();
        assert!(first_half_energy > 0.01, "first layer missing at {sr}");
        assert!(second_half_energy > 0.01, "second layer missing at {sr}");
    }
}

#[test]
fn default_rate_is_48k_and_unsupported_rate_is_rejected() {
    assert_eq!(DEFAULT_SAMPLE_RATE, 48_000);
    assert!(SoundDesignScene::new(48_000, 2, Tick::from_units(4_800, 48_000)).is_ok());
    assert!(SoundDesignScene::new(32_000, 2, Tick::from_units(3_200, 32_000)).is_err());
}

#[test]
fn catalogue_search_and_procedural_descriptor() {
    let sr = 48_000;
    let dur = Tick::from_units(4_800, 48_000);
    let mut scene = SoundDesignScene::new(sr, 1, dur).unwrap();
    scene.push(FoleyLayer::new("w", ProceduralKind::Wind(WindParams::default()), Tick::ZERO, dur, 4)).unwrap();
    let audio = scene.render().unwrap();
    let row = SfxCatalogEntry::from_procedural("wind-proc", "Procedural wind", &ProceduralKind::Wind(WindParams::default()), &audio);
    let other = SfxCatalogEntry::from_procedural("hit-proc", "Procedural hit", &ProceduralKind::Impact(ImpactParams::default()), &audio);
    let rows = [row.clone(), other];
    let hits = search_catalog(&rows, &CatalogQuery { category: Some(SfxCategory::Nature), text: Some("wind".into()), limit: 10, ..CatalogQuery::default() });
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "wind-proc");
    assert_eq!(row.descriptor.duration, audio.duration());
    assert!(row.descriptor.features.peak > 0.0);
}

#[test]
fn ai_foley_stays_offline_and_procedural_fallback_works() {
    assert!(default_ai_foley_provider().is_none());
    let req = AiFoleyRequest { prompt: "distant thunder".into(), duration: Tick::from_units(2_400, 48_000), sample_rate: 48_000, seed: 99 };
    assert!(OfflineAiFoley.synthesize(&req).is_err());
    let audio = render_ai_or_procedural(&req, None, &ProceduralKind::Impact(ImpactParams::default())).unwrap();
    assert!(audio.peak() > 0.0);
    assert!(audio.planes.iter().flatten().all(|s| s.is_finite()));
}
