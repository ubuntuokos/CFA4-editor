//! Compose the n-th subtitle over black as raw RGB24 (oracle comparison helper).
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (Some(path), Some(n), Some(out)) = (a.get(1), a.get(2).and_then(|n| n.parse::<usize>().ok()), a.get(3)) else { return };
    let Ok(data) = std::fs::read(path) else { return };
    let ev = cfa4_pgs::Decoder::new().feed_sup(&data);
    let shows: Vec<_> = ev.iter().filter_map(|e| if let cfa4_pgs::Event::Show(s) = e { Some(s) } else { None }).collect();
    let Some(s) = shows.get(n) else { return };
    let (w, h) = (usize::from(s.screen_width), usize::from(s.screen_height));
    let mut fb = vec![0u8; w * h * 3];
    for b in &s.bitmaps {
        for y in 0..usize::from(b.height) {
            for x in 0..usize::from(b.width) {
                let p = (y * usize::from(b.width) + x) * 4;
                let a = u32::from(b.rgba[p + 3]);
                let q = ((usize::from(b.y) + y) * w + usize::from(b.x) + x) * 3;
                for c in 0..3 {
                    fb[q + c] = ((u32::from(b.rgba[p + c]) * a + u32::from(fb[q + c]) * (255 - a) + 127) / 255) as u8;
                }
            }
        }
    }
    if let Ok(mut f) = std::fs::File::create(out) {
        let _ = f.write_all(&fb);
    }
    println!("{} {}", s.pts_90khz, shows.len());
}
