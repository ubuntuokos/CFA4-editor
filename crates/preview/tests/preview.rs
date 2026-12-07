//! Tests of quality tiers, adaptive choice, estimates, cache keys, compare plans and isolation.

use cfa4_preview::adaptive::{DOWN_AFTER, UP_AFTER};
use cfa4_preview::{AdaptiveState, ComparePlan, DeviceClass, PreviewKey, Quality, choose, estimate_render_time, run_isolated};
use cfa4_time::{TICKS_PER_SECOND, Tick};

const SEC: i64 = TICKS_PER_SECOND;
const H1: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const H2: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn ms(v: i64) -> Tick {
    Tick(SEC * v / 1000)
}

#[test]
fn qualities_are_ordered_and_cost_less_going_down() {
    assert!(Quality::Draft < Quality::Standard && Quality::Standard < Quality::Hq && Quality::Hq < Quality::Frame);
    let full = 80.0;
    let costs: Vec<f64> = Quality::INTERACTIVE.iter().map(|q| q.frame_cost_ms(full)).collect();
    assert!(costs[0] < costs[1] && costs[1] < costs[2]);
    assert_eq!(Quality::Hq.frame_cost_ms(full), full);
    assert_eq!(Quality::Draft.scale(), 0.25);
    assert!(Quality::Frame.is_still() && !Quality::Hq.is_still());
    // Unknown or nonsense cost is never "cheap".
    for bad in [f64::NAN, f64::INFINITY, -1.0] {
        assert_eq!(Quality::Draft.frame_cost_ms(bad), f64::INFINITY);
    }
}

#[test]
fn choose_picks_the_best_quality_that_fits_the_budget() {
    let budget = 1000.0 / 24.0;
    // Cheap frame: top of what the device offers.
    assert_eq!(choose(10.0, budget, DeviceClass::Gpu, Quality::Hq), Quality::Hq);
    assert_eq!(choose(10.0, budget, DeviceClass::Cpu, Quality::Hq), Quality::Standard);
    // Heavier frame: steps down.
    assert_eq!(choose(100.0, budget, DeviceClass::Gpu, Quality::Hq), Quality::Standard);
    assert_eq!(choose(300.0, budget, DeviceClass::Gpu, Quality::Hq), Quality::Draft);
    // The caller's wish caps the choice.
    assert_eq!(choose(10.0, budget, DeviceClass::Gpu, Quality::Standard), Quality::Standard);
    assert_eq!(choose(10.0, budget, DeviceClass::Gpu, Quality::Draft), Quality::Draft);
    // A request for Frame plays at Hq.
    assert_eq!(choose(10.0, budget, DeviceClass::Gpu, Quality::Frame), Quality::Hq);
}

#[test]
fn draft_is_reachable_on_every_device_whatever_the_cost() {
    for device in [DeviceClass::Cpu, DeviceClass::WeakGpu, DeviceClass::Gpu] {
        for cost in [0.0, 5.0, 1e9, f64::NAN, f64::INFINITY, -3.0] {
            for budget in [0.0, 1.0, 41.6, f64::NAN] {
                let q = choose(cost, budget, device, Quality::Hq);
                assert!(q <= device.ceiling());
                if cost.is_nan() || cost == f64::INFINITY || cost < 0.0 || budget.is_nan() {
                    assert_eq!(q, Quality::Draft, "{device:?} {cost} {budget}");
                }
            }
        }
        assert_eq!(choose(1e9, 41.6, device, Quality::Hq), Quality::Draft);
    }
}

#[test]
fn adaptive_steps_down_fast_and_up_slowly() {
    let budget = ms(40);
    let mut s = AdaptiveState::new(Quality::Hq);
    // A frame far over budget drops at once.
    assert_eq!(s.observe(ms(100), budget, Quality::Hq), Quality::Standard);
    // Slightly over budget needs DOWN_AFTER in a row.
    for _ in 0..DOWN_AFTER - 1 {
        assert_eq!(s.observe(ms(45), budget, Quality::Hq), Quality::Standard);
    }
    assert_eq!(s.observe(ms(45), budget, Quality::Hq), Quality::Draft);
    // An in-budget frame in between resets the count.
    let mut t = AdaptiveState::new(Quality::Hq);
    t.observe(ms(45), budget, Quality::Hq);
    t.observe(ms(45), budget, Quality::Hq);
    t.observe(ms(39), budget, Quality::Hq);
    t.observe(ms(45), budget, Quality::Hq);
    assert_eq!(t.current(), Quality::Hq);
    // Comfortable frames step up after UP_AFTER, one tier at a time.
    for _ in 0..UP_AFTER - 1 {
        assert_eq!(s.observe(ms(10), budget, Quality::Hq), Quality::Draft);
    }
    assert_eq!(s.observe(ms(10), budget, Quality::Hq), Quality::Standard);
    // Never above the cap.
    let mut c = AdaptiveState::new(Quality::Draft);
    for _ in 0..UP_AFTER * 5 {
        c.observe(ms(1), budget, Quality::Standard);
    }
    assert_eq!(c.current(), Quality::Standard);
    // A lowered cap pulls the current quality down; a zero budget changes nothing.
    assert_eq!(c.observe(ms(10), budget, Quality::Draft), Quality::Draft);
    assert_eq!(c.observe(ms(10), Tick(0), Quality::Hq), Quality::Draft);
    // Frame start clamps to a playback quality.
    assert_eq!(AdaptiveState::new(Quality::Frame).current(), Quality::Hq);
}

#[test]
fn render_time_estimates_are_exact_and_safe() {
    // 100 frames of 80 ms (Hq) = 8 s.
    assert_eq!(estimate_render_time(100, 80.0, Quality::Hq), Tick(8 * SEC));
    // Lower quality is faster; a still costs one frame whatever the range.
    assert!(estimate_render_time(100, 80.0, Quality::Draft) < estimate_render_time(100, 80.0, Quality::Standard));
    assert_eq!(estimate_render_time(100, 80.0, Quality::Frame), estimate_render_time(1, 80.0, Quality::Hq));
    assert_eq!(estimate_render_time(0, 80.0, Quality::Hq), Tick::ZERO);
    assert_eq!(estimate_render_time(-5, 80.0, Quality::Hq), Tick::ZERO);
    assert_eq!(estimate_render_time(10, f64::NAN, Quality::Hq), Tick::MAX);
    assert_eq!(estimate_render_time(i64::MAX, 1e300, Quality::Hq), Tick::MAX);
}

#[test]
fn cache_keys_are_deterministic_and_change_with_every_input() {
    let a = PreviewKey::new(H1, Quality::Hq).expect("key");
    assert_eq!(a.id(), PreviewKey::new(H1, Quality::Hq).expect("key").id());
    assert_eq!(a.id().len(), 64);
    let ids = [
        a.id(),
        PreviewKey::new(H2, Quality::Hq).expect("key").id(),
        PreviewKey::new(H1, Quality::Draft).expect("key").id(),
        PreviewKey::with_contract(H1, Quality::Hq, 2).expect("key").id(),
    ];
    for i in 0..ids.len() {
        for j in i + 1..ids.len() {
            assert_ne!(ids[i], ids[j], "{i} vs {j}");
        }
    }
    for bad in ["", "abc", &H1.to_uppercase(), &format!("{}g", &H1[..63])] {
        assert_eq!(PreviewKey::new(bad, Quality::Hq).expect_err("hash").code, "PREVIEW_KEY_HASH");
    }
}

#[test]
fn a_cached_preview_serves_only_what_it_may() {
    let k = |h: &str, q| PreviewKey::new(h, q).expect("key");
    // Higher or equal playback quality serves lower; never the other way round.
    assert!(k(H1, Quality::Hq).serves(&k(H1, Quality::Draft)));
    assert!(k(H1, Quality::Standard).serves(&k(H1, Quality::Standard)));
    assert!(!k(H1, Quality::Draft).serves(&k(H1, Quality::Hq)));
    // A still serves only a still, and playback never serves a still.
    assert!(k(H1, Quality::Frame).serves(&k(H1, Quality::Frame)));
    assert!(!k(H1, Quality::Frame).serves(&k(H1, Quality::Draft)));
    assert!(!k(H1, Quality::Hq).serves(&k(H1, Quality::Frame)));
    // Changed content or render contract never serves.
    assert!(!k(H1, Quality::Hq).serves(&k(H2, Quality::Hq)));
    let old = PreviewKey::with_contract(H1, Quality::Hq, 1).expect("key");
    let new = PreviewKey::with_contract(H1, Quality::Hq, 2).expect("key");
    assert!(!old.serves(&new) && !new.serves(&old));
}

#[test]
fn compare_plans_use_one_quality_and_one_range() {
    let p = ComparePlan::new(H1, H2, Quality::Standard, Tick(SEC), Tick(2 * SEC)).expect("plan");
    assert_eq!(p.a.quality(), Quality::Standard);
    assert_eq!(p.b.quality(), Quality::Standard);
    assert_ne!(p.a.id(), p.b.id());
    assert_eq!(p.offset(Tick(SEC)), Some(Tick(0)));
    assert_eq!(p.offset(Tick(2 * SEC)), Some(Tick(SEC)));
    assert_eq!(p.offset(Tick(SEC - 1)), None);
    assert_eq!(p.offset(Tick(3 * SEC)), None);
    assert_eq!(ComparePlan::new(H1, H1, Quality::Hq, Tick(0), Tick(SEC)).expect_err("same").code, "PREVIEW_COMPARE_SAME");
    assert_eq!(ComparePlan::new(H1, H2, Quality::Hq, Tick(0), Tick(0)).expect_err("range").code, "PREVIEW_COMPARE_RANGE");
    assert_eq!(ComparePlan::new("x", H2, Quality::Hq, Tick(0), Tick(SEC)).expect_err("hash").code, "PREVIEW_KEY_HASH");
}

#[test]
fn a_preview_panic_becomes_a_value_and_the_caller_keeps_running() {
    assert_eq!(run_isolated(|| 21 * 2), Ok(42));
    let failed = run_isolated(|| -> u32 { panic!("decoder blew up") });
    assert_eq!(failed.expect_err("panic").message, "decoder blew up");
    let owned = run_isolated(|| -> u32 { panic!("{}", "formatted failure") });
    assert_eq!(owned.expect_err("panic").message, "formatted failure");
    let long = run_isolated(|| -> u32 { panic!("{}", "x".repeat(5000)) });
    assert_eq!(long.expect_err("panic").message.chars().count(), 200);
    // The caller can run another preview afterwards.
    assert_eq!(run_isolated(|| "still alive"), Ok("still alive"));
}
