//! A reader never sees torn data while the recorder writes (plan IN-2): whatever the reader
//! takes from the file up to the published boundary is byte-identical to the closed file.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_ingest::SharedExtent;
use cfa4_time::Tick;

#[test]
fn the_durable_part_read_during_writing_equals_the_closed_file() {
    // Synthetic: one tick stands for one byte, so the boundary is a byte offset.
    let data: Vec<u8> = (0..3_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    let dir = std::env::temp_dir().join(format!("cfa4-growing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("take.bin");
    let extent = SharedExtent::new();
    let done = Arc::new(AtomicBool::new(false));

    let writer = {
        let (extent, done, path, data) = (extent.clone(), done.clone(), path.clone(), data.clone());
        std::thread::spawn(move || {
            let mut f = std::fs::File::create(&path).unwrap();
            let mut written = 0usize;
            for chunk in data.chunks(37_000) {
                f.write_all(chunk).unwrap();
                f.sync_data().unwrap();
                written += chunk.len();
                // Only after the data is on disk does the boundary move.
                extent.publish(Tick(written as i64), written as u64 / 1000);
            }
            done.store(true, Ordering::Release);
        })
    };

    let mut checks = 0;
    loop {
        let finished = done.load(Ordering::Acquire);
        let upto = extent.view().available().0 as usize;
        if upto > 0 {
            let read = std::fs::read(&path).unwrap();
            assert!(read.len() >= upto, "the boundary never runs ahead of the file");
            assert_eq!(&read[..upto], &data[..upto], "durable bytes are identical to the closed file");
            checks += 1;
        }
        if finished {
            break;
        }
        std::thread::yield_now();
    }
    writer.join().unwrap();
    assert!(checks > 0);
    assert_eq!(std::fs::read(&path).unwrap(), data, "the closed file is complete");
    assert_eq!(extent.view().available(), Tick(data.len() as i64));
    let _ = std::fs::remove_dir_all(&dir);
}
