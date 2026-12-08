use crate::volume::*;
use cfa4_cfx::{Context, Schema, Ty, Value, compile};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn schema() -> Schema {
    Schema { context: Context::Volume, attrs: vec![("density".into(), Ty::Float), ("mask".into(), Ty::Float), ("color".into(), Ty::Vec3)] }
}

/// `n` blocks along x, density = a hash of the index so every block differs.
fn density(n: i32) -> Grid {
    let mut g = Grid::new("density", Ty::Float);
    for b in 0..n {
        let v: Vec<f32> = (0..BLOCK_VOXELS).map(|i| ((i as i32 * 31 + b * 17) % 100) as f32 / 100.0).collect();
        g.blocks.insert([b, 0, 0], v);
    }
    g
}

fn cancel() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn threshold_expression_writes_the_mask_on_active_blocks_only() {
    let s = schema();
    let p = compile("reads @density; writes @mask; @mask = @density > 0.5 ? 1.0 : 0.0;", &s).unwrap();
    let d = density(2);
    let r = run_volume(&p, &s, std::slice::from_ref(&d), &RunOptions::default(), &cancel()).unwrap();
    assert_eq!((r.blocks, r.voxels), (2, 1024));
    let m = &r.outputs[0];
    assert_eq!(m.name, "mask");
    assert_eq!(m.blocks.len(), 2);
    for (k, v) in &m.blocks {
        for (i, x) in v.iter().enumerate() {
            let want = if d.blocks[k][i] > 0.5 { 1.0 } else { 0.0 };
            assert_eq!(*x, want);
        }
    }
}

#[test]
fn background_blocks_are_skipped_and_positions_follow_the_index() {
    let s = schema();
    let p = compile("reads @density; writes @mask; @mask = P.x;", &s).unwrap();
    let mut d = Grid::new("density", Ty::Float);
    d.blocks.insert([3, 0, 0], vec![1.0; BLOCK_VOXELS]);
    let opts = RunOptions { voxel_size: 0.5, ..RunOptions::default() };
    let r = run_volume(&p, &s, &[d], &opts, &cancel()).unwrap();
    assert_eq!(r.outputs[0].blocks.keys().copied().collect::<Vec<_>>(), [[3, 0, 0]]);
    // voxel x = 0 of block 3 is index 24 → 12.0; x = 7 is index 31 → 15.5
    assert_eq!(r.outputs[0].blocks[&[3, 0, 0]][0], 12.0);
    assert_eq!(r.outputs[0].blocks[&[3, 0, 0]][7], 15.5);
}

#[test]
fn one_thread_and_many_threads_are_bit_identical() {
    let s = schema();
    let p =
        compile("reads @density; writes @mask, @color; @mask = noise(P * 0.37) * @density; @color = vec3(@density, sin(@density * 9.0), float(ijk.x));", &s)
            .unwrap();
    let d = density(40);
    let one = run_volume(&p, &s, std::slice::from_ref(&d), &RunOptions { threads: 1, ..RunOptions::default() }, &cancel()).unwrap();
    for t in [2, 5, 16] {
        let many = run_volume(&p, &s, std::slice::from_ref(&d), &RunOptions { threads: t, ..RunOptions::default() }, &cancel()).unwrap();
        assert_eq!(one.outputs.len(), 2);
        assert!(one.outputs.iter().zip(&many.outputs).all(|(a, b)| a.same_bits(b)), "{t} threads");
        assert_eq!((one.fuel_used, one.voxels), (many.fuel_used, many.voxels));
    }
}

#[test]
fn the_first_error_is_the_same_whatever_the_thread_count() {
    let s = schema();
    // a division by zero in some blocks only: density is 0.0 for voxel 0 of block 7 and later
    let p = compile("reads @density; writes @mask; int d = int(ijk.x) - 88; @mask = float(1 / d);", &s).unwrap();
    let d = density(30);
    let e1 = run_volume(&p, &s, std::slice::from_ref(&d), &RunOptions { threads: 1, ..RunOptions::default() }, &cancel()).unwrap_err();
    let e8 = run_volume(&p, &s, &[d], &RunOptions { threads: 8, ..RunOptions::default() }, &cancel()).unwrap_err();
    assert!(matches!(e1, VolumeError::Expression { block: [11, 0, 0], .. }), "{e1:?}");
    assert_eq!(e1, e8);
}

#[test]
fn fuel_cancel_deadline_and_memory_limits() {
    let s = schema();
    let p = compile("reads @density; writes @mask; @mask = @density * 2.0;", &s).unwrap();
    let d = density(4);
    let tiny = RunOptions { fuel: 1, ..RunOptions::default() };
    assert!(matches!(run_volume(&p, &s, std::slice::from_ref(&d), &tiny, &cancel()), Err(VolumeError::Expression { .. })));
    let flag = AtomicBool::new(true);
    assert_eq!(run_volume(&p, &s, std::slice::from_ref(&d), &RunOptions::default(), &flag), Err(VolumeError::Cancelled));
    flag.store(false, Ordering::Relaxed);
    let late = RunOptions { deadline: Some(Duration::ZERO), threads: 3, ..RunOptions::default() };
    assert!(matches!(run_volume(&p, &s, std::slice::from_ref(&d), &late, &cancel()), Err(VolumeError::Deadline(_))));
    let small = RunOptions { max_bytes: 1000, ..RunOptions::default() };
    assert!(matches!(run_volume(&p, &s, &[d], &small, &cancel()), Err(VolumeError::TooLarge { .. })));
}

#[test]
fn bad_inputs_are_errors() {
    let s = schema();
    let p = compile("reads @density; writes @mask; @mask = @density;", &s).unwrap();
    assert_eq!(run_volume(&p, &s, &[], &RunOptions::default(), &cancel()), Err(VolumeError::MissingGrid("density".into())));
    let wrong = Grid::new("density", Ty::Vec3);
    assert!(matches!(run_volume(&p, &s, &[wrong], &RunOptions::default(), &cancel()), Err(VolumeError::TypeMismatch { .. })));
    assert_eq!(run_volume(&p, &s, &[Grid::new("density", Ty::Float)], &RunOptions::default(), &cancel()), Err(VolumeError::NothingToRun));
    let ints = Schema { context: Context::Volume, attrs: vec![("n".into(), Ty::Int)] };
    let q = compile("reads @n; writes @n; @n = 1;", &ints).unwrap();
    assert!(matches!(run_volume(&q, &ints, &[], &RunOptions::default(), &cancel()), Err(VolumeError::Unsupported(..))));
    let _ = Value::Float(0.0);
}

#[test]
fn exchange_format_round_trips_and_rejects_hostile_data() {
    let mut v = Grid::new("color", Ty::Vec3);
    v.background = [0.1, 0.2, 0.3];
    v.blocks.insert([-1, 2, 3], (0..BLOCK_VOXELS * 3).map(|i| i as f32).collect());
    let grids = vec![density(2), v];
    let bytes = encode_grids(&grids);
    let back = decode_grids(&bytes, DEFAULT_MAX_BYTES).unwrap();
    assert!(grids.iter().zip(&back).all(|(a, b)| a.same_bits(b)));
    // truncation and mutation never panic
    for cut in 0..bytes.len().min(400) {
        let _ = decode_grids(&bytes[..cut], DEFAULT_MAX_BYTES);
    }
    for at in (0..bytes.len().min(300)).step_by(7) {
        let mut m = bytes.clone();
        m[at] ^= 0xA5;
        let _ = decode_grids(&m, DEFAULT_MAX_BYTES);
    }
    assert!(decode_grids(&bytes, 10).is_err());
    let mut huge = b"CFXTILE1".to_vec();
    huge.extend(1u32.to_le_bytes());
    huge.extend(1u16.to_le_bytes());
    huge.push(b'a');
    huge.push(1);
    huge.extend([0u8; 12]);
    huge.extend(u32::MAX.to_le_bytes());
    assert!(decode_grids(&huge, DEFAULT_MAX_BYTES).is_err(), "a block count the data cannot hold");
    let _: BTreeMap<u8, u8> = BTreeMap::new();
}

/// X2 measurement (plan Q-X2): voxels per second of a simple and a heavier expression. Run with
/// `cargo test -p cfa4-vdb --release volume_throughput -- --ignored --nocapture`.
#[test]
#[ignore = "measurement, not a check"]
fn volume_throughput() {
    let s = schema();
    let blocks = 2048; // about 1 M voxels
    let mut d = Grid::new("density", Ty::Float);
    for b in 0..blocks {
        d.blocks.insert([b % 64, (b / 64) % 64, b / 4096], (0..BLOCK_VOXELS).map(|i| (i % 97) as f32 / 97.0).collect());
    }
    let simple = compile("reads @density; writes @mask; @mask = @density > 0.5 ? 1.0 : 0.0;", &s).unwrap();
    let heavy =
        compile("reads @density; writes @mask; float a = @density; for i in 0..16 { a = a + noise(P * 0.1 + vec3(float(i))) * 0.01; } @mask = a;", &s).unwrap();
    for (name, p) in [("simple", &simple), ("heavy (16 noise calls)", &heavy)] {
        for threads in [1usize, std::thread::available_parallelism().map_or(2, |n| n.get())] {
            let t = std::time::Instant::now();
            let r = run_volume(p, &s, std::slice::from_ref(&d), &RunOptions { threads, ..RunOptions::default() }, &cancel()).unwrap();
            let secs = t.elapsed().as_secs_f64();
            println!("{name}: {threads} thread(s): {} voxels in {secs:.2} s = {:.1} Mvoxel/s", r.voxels, r.voxels as f64 / secs / 1e6);
        }
    }
}
