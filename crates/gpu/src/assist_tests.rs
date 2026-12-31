use cfa4_color::{Lut, Lut1d, Lut3d};
use cfa4_render::assist::{Assist, apply_rgba8};

use super::*;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}

/// Ramps, saturated colours and the exact codes around the default thresholds; varied alpha.
fn picture(w: usize, h: usize) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| {
            let v = (i % 256) as u8;
            match (i / 256) % 3 {
                0 => [v, v, v, 255],
                1 => [v, (i * 7 % 251) as u8, (i * 13 % 241) as u8, (i % 200) as u8],
                _ => [255 - v, v, 128, 255],
            }
        })
        .collect()
}

fn luts() -> Vec<(&'static str, Option<Lut>)> {
    let curve = |c: [f32; 3]| [c[2] * c[2], c[0].sqrt(), 1.0 - c[1]];
    let cube = Lut::from_cube(Lut3d::from_fn(17, curve));
    let mut shaper = Lut1d::identity(64);
    shaper.data.iter_mut().for_each(|p| *p = p.map(|v| v.sqrt()));
    vec![
        ("none", None),
        ("cube", Some(cube.clone())),
        ("shaper", Some(Lut { title: String::new(), shaper: Some(shaper.clone()), cube: None })),
        ("shaper and cube", Some(Lut { shaper: Some(shaper), ..cube })),
    ]
}

#[test]
fn gpu_assist_matches_the_cpu_pass() {
    let Some((dev, q)) = device() else {
        eprintln!("SKIPPED: no GPU adapter");
        return;
    };
    let gpu = GpuAssist::new(&dev, &q);
    // wider than tall and not a multiple of the workgroup size
    let (w, h) = (331, 67);
    for (lut_name, lut) in luts() {
        for (false_color, zebra) in [(false, false), (true, false), (false, true), (true, true)] {
            let assist = Assist { false_color, zebra, lut: if lut.is_some() { "x".into() } else { String::new() }, ..Assist::default() };
            if !assist.is_active() {
                continue;
            }
            let mut cpu = picture(w, h);
            let mut got = cpu.clone();
            apply_rgba8(&assist, lut.as_ref(), w, &mut cpu);
            assert!(gpu.apply_rgba8(&assist, lut.as_ref(), w, &mut got), "{lut_name}");
            // one code of rounding, and a level within rounding of a threshold may fall on either side
            let differing = cpu.chunks_exact(4).zip(got.chunks_exact(4)).filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 1)).count();
            assert!(differing * 1000 <= w * h, "{lut_name}, false colour {false_color}, zebra {zebra}: {differing} of {} pixels differ", w * h);
        }
    }
}

#[test]
fn gpu_assist_refuses_what_it_cannot_draw() {
    let Some((dev, q)) = device() else {
        eprintln!("SKIPPED: no GPU adapter");
        return;
    };
    let gpu = GpuAssist::new(&dev, &q);
    let assist = Assist { zebra: true, ..Assist::default() };
    let mut px = vec![7u8; 16];
    assert!(!gpu.apply_rgba8(&assist, None, 0, &mut px));
    assert!(!gpu.apply_rgba8(&assist, None, 2, &mut px[..15]));
    let broken = Lut { title: String::new(), shaper: None, cube: Some(Lut3d { size: 4, ..Lut3d::identity(2) }) };
    assert!(!gpu.apply_rgba8(&assist, Some(&broken), 2, &mut px));
    assert_eq!(px, vec![7u8; 16]);
}
