//! A stand-in worker for the tests of the process side (never shipped): it speaks the real
//! handshake and slice protocol with [`cfa4_render_slices::serve`] and renders nothing; the "slice
//! file" is a small text file with the range. The mode on the command line makes it misbehave.
//!
//! `ok` | `die-once <marker>` (exits during the first slice, the next start is fine) | `hang` |
//! `garbage` | `reject-version` is done by the test with a wrong hello, so not a mode here.

use std::io::{BufReader, stdin, stdout};

use cfa4_render_slices::serve;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("ok").to_string();
    let marker = args.get(1).cloned();
    let mut render = |job: &cfa4_render_slices::SliceRun| -> Result<u64, (String, bool)> {
        match mode.as_str() {
            "die-once" => {
                if let Some(m) = &marker
                    && !std::path::Path::new(m).exists()
                {
                    let _ = std::fs::write(m, b"died");
                    std::process::exit(3);
                }
            }
            "hang" => loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            },
            "garbage" => {
                println!("this is not json");
                return Ok(0);
            }
            "fatal" => return Err(("codec refused".into(), false)),
            "panic" => {
                if let Some(m) = &marker
                    && !std::path::Path::new(m).exists()
                {
                    let _ = std::fs::write(m, b"panicked");
                    #[allow(clippy::panic)]
                    {
                        panic!("renderer died");
                    }
                }
            }
            _ => {}
        }
        let frames = u64::try_from(job.end.0.saturating_sub(job.start.0)).unwrap_or(0) / 1_000;
        std::fs::write(&job.output, format!("{}..{}:{frames}", job.start.0, job.end.0)).map_err(|e| (e.to_string(), true))?;
        Ok(frames)
    };
    let code = match serve(BufReader::new(stdin().lock()), stdout().lock(), &mut render) {
        Ok(()) => 0,
        Err(_) => 2,
    };
    std::process::exit(code);
}
