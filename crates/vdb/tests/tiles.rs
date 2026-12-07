//! X2: the real worker's `read-tiles` / `write-tiles` against the Rust exchange format and the volume runner.
//! Skipped (and said so) when `CFA4_VDB_WORKER` names no worker: OpenVDB is optional and never part of CI.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use cfa4_cfx::{Context, Schema, Ty, compile};
use cfa4_vdb::volume::{DEFAULT_MAX_BYTES, RunOptions, decode_grids, encode_grids, run_volume};
use cfa4_vdb::{Error, Worker};

fn worker() -> Option<Worker> {
    let w = Worker::discover().ok();
    if w.is_none() {
        eprintln!("skipped: no cfa4-vdb-worker (set CFA4_VDB_WORKER)");
    }
    w
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-vdb-tiles-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn read_tiles_matches_the_synthetic_file() {
    let Some(w) = worker() else { return };
    let d = dir("read");
    let (vdb, tiles) = (d.join("a.vdb"), d.join("a.tiles"));
    w.write_selftest(&vdb).unwrap();
    let info = w.read_tiles(&vdb, &tiles, DEFAULT_MAX_BYTES).unwrap();
    assert_eq!(info.grids, 2);
    let grids = decode_grids(&fs::read(&tiles).unwrap(), DEFAULT_MAX_BYTES).unwrap();
    let density = grids.iter().find(|g| g.name == "density").unwrap();
    assert_eq!(density.ty, Ty::Float);
    // 20³ voxels from (0,0,0): blocks 0..=2 in every axis; voxel (i, j, k) holds i + j + k.
    assert_eq!(density.blocks.len(), 27);
    let b = &density.blocks[&[0, 0, 0]];
    assert_eq!(b[3 * 64 + 2 * 8 + 1], 6.0); // x = 1, y = 2, z = 3
    let vel = grids.iter().find(|g| g.name == "vel").unwrap();
    assert_eq!(vel.ty, Ty::Vec3);
    assert_eq!(vel.blocks[&[0, 0, 0]].len(), 512 * 3);
}

#[test]
fn run_then_write_back_and_read_again() {
    let Some(w) = worker() else { return };
    let d = dir("roundtrip");
    let (vdb, t_in, t_out, out) = (d.join("a.vdb"), d.join("in.tiles"), d.join("out.tiles"), d.join("b.vdb"));
    w.write_selftest(&vdb).unwrap();
    w.read_tiles(&vdb, &t_in, DEFAULT_MAX_BYTES).unwrap();
    let grids = decode_grids(&fs::read(&t_in).unwrap(), DEFAULT_MAX_BYTES).unwrap();
    let schema = Schema { context: Context::Volume, attrs: vec![("density".into(), Ty::Float), ("mask".into(), Ty::Float)] };
    let prog = compile("reads @density; writes @mask; @mask = @density * 2.0;", &schema).unwrap();
    let res = run_volume(&prog, &schema, &grids, &RunOptions { voxel_size: 0.5, ..RunOptions::default() }, &AtomicBool::new(false)).unwrap();
    fs::write(&t_out, encode_grids(&res.outputs)).unwrap();
    w.write_tiles(&t_out, &out, Some(&vdb)).unwrap();
    // The result file keeps the base grids and adds the new one, with the base transform.
    let info = w.inspect(&out).unwrap();
    assert_eq!(info.grids.len(), 3);
    assert!(info.grids.iter().find(|g| g.name == "mask").is_some_and(|g| g.voxel_size == [0.5, 0.5, 0.5]));
    let t_back = d.join("back.tiles");
    w.read_tiles(&out, &t_back, DEFAULT_MAX_BYTES).unwrap();
    let back = decode_grids(&fs::read(&t_back).unwrap(), DEFAULT_MAX_BYTES).unwrap();
    let mask = back.iter().find(|g| g.name == "mask").unwrap();
    assert_eq!(mask.blocks[&[0, 0, 0]][3 * 64 + 2 * 8 + 1], 12.0);
}

#[test]
fn write_then_read_is_value_identical_without_a_base() {
    let Some(w) = worker() else { return };
    let d = dir("ident");
    let (vdb, t1, t2) = (d.join("a.vdb"), d.join("1.tiles"), d.join("2.tiles"));
    w.write_selftest(&vdb).unwrap();
    w.read_tiles(&vdb, &t1, DEFAULT_MAX_BYTES).unwrap();
    let out = d.join("c.vdb");
    w.write_tiles(&t1, &out, None).unwrap();
    w.read_tiles(&out, &t2, DEFAULT_MAX_BYTES).unwrap();
    let a = decode_grids(&fs::read(&t1).unwrap(), DEFAULT_MAX_BYTES).unwrap();
    let b = decode_grids(&fs::read(&t2).unwrap(), DEFAULT_MAX_BYTES).unwrap();
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert!(x.same_bits(y), "grid {} changed", x.name);
    }
}

#[test]
fn limits_and_hostile_tile_files_are_errors() {
    let Some(w) = worker() else { return };
    let d = dir("hostile");
    let (vdb, tiles) = (d.join("a.vdb"), d.join("a.tiles"));
    w.write_selftest(&vdb).unwrap();
    // 27 blocks need more than 1 KiB.
    assert!(matches!(w.read_tiles(&vdb, &tiles, 1024), Err(Error::Reported(_))));
    w.read_tiles(&vdb, &tiles, DEFAULT_MAX_BYTES).unwrap();
    let good = fs::read(&tiles).unwrap();
    let out = d.join("o.vdb");
    let bad = d.join("bad.tiles");
    // Every truncation, and a few corruptions, must be an error value and never crash the worker.
    for cut in [0, 5, 8, 11, 20, 100, good.len() / 2, good.len() - 1] {
        fs::write(&bad, &good[..cut]).unwrap();
        assert!(w.write_tiles(&bad, &out, None).is_err(), "cut {cut}");
    }
    let mut huge = good.clone();
    huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes()); // grid count
    fs::write(&bad, &huge).unwrap();
    assert!(w.write_tiles(&bad, &out, None).is_err());
    let mut trailing = good;
    trailing.push(0);
    fs::write(&bad, &trailing).unwrap();
    assert!(w.write_tiles(&bad, &out, None).is_err());
}
