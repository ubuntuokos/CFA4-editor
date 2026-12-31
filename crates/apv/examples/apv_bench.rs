//! CPU baseline of the APV encoder for the Vulkan comparison (CFA4-FFMPEG-9.1-001 F2a, X1).
//!
//! `cargo run --release -p cfa4-apv --example apv_bench -- PROFILE WIDTH HEIGHT FRAMES QP RAW OUT.apv`
//! reads FRAMES planar little-endian 16-bit frames (Y, Cb, Cr, then alpha when the profile has it) from
//! RAW, encodes each with the built-in encoder at the fixed QP, writes the raw `.apv` stream (what FFmpeg's
//! `-f apv` reads) to OUT.apv and prints one line: `frames=N secs=S bytes=B`. Only the encoding is timed.
//! `scripts/dev/measure-apv-vulkan.sh` runs it next to FFmpeg's `apv_vulkan` on the same source.

use std::io::Read;
use std::time::Instant;

use cfa4_apv::{ChromaFormat, Encoder, EncoderConfig, Frame, Profile};

fn fail(message: &str) -> std::process::ExitCode {
    eprintln!("apv_bench: {message}");
    std::process::ExitCode::FAILURE
}

fn read_plane(input: &mut impl Read, plane: &mut [u16]) -> std::io::Result<()> {
    let mut bytes = vec![0u8; plane.len() * 2];
    input.read_exact(&mut bytes)?;
    for (sample, pair) in plane.iter_mut().zip(bytes.chunks_exact(2)) {
        *sample = u16::from_le_bytes([pair[0], pair[1]]);
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [profile, width, height, frames, qp, raw, out] = args.as_slice() else {
        return fail("usage: apv_bench PROFILE WIDTH HEIGHT FRAMES QP RAW OUT.apv");
    };
    let Some(profile) = Profile::ALL.into_iter().find(|p| p.short_name() == profile) else {
        return fail(&format!("unknown profile {profile}"));
    };
    let (Ok(width), Ok(height), Ok(frames), Ok(qp)) = (width.parse::<u32>(), height.parse::<u32>(), frames.parse::<u32>(), qp.parse::<u8>()) else {
        return fail("WIDTH, HEIGHT, FRAMES and QP must be numbers");
    };
    if width == 0 || height == 0 || width > 16_384 || height > 16_384 || frames == 0 {
        return fail("size or frame count out of range");
    }
    let mut config = EncoderConfig::new(profile, width, height);
    config.qp = Some(qp);
    let chroma = config.chroma;
    let depth = config.bit_depth;
    let mut encoder = match Encoder::with_config(config) {
        Ok(encoder) => encoder,
        Err(e) => return fail(&format!("encoder: {e}")),
    };
    let mut input = match std::fs::File::open(raw) {
        Ok(file) => std::io::BufReader::new(file),
        Err(e) => return fail(&format!("{raw}: {e}")),
    };
    let mut stream = Vec::new();
    let mut spent = 0.0f64;
    for index in 0..frames {
        let mut frame = Frame::new(width, height, chroma, depth, chroma == ChromaFormat::Yuv4444);
        let read = read_plane(&mut input, &mut frame.y)
            .and_then(|()| read_plane(&mut input, &mut frame.cb))
            .and_then(|()| read_plane(&mut input, &mut frame.cr))
            .and_then(|()| frame.alpha.as_mut().map_or(Ok(()), |a| read_plane(&mut input, a)));
        if let Err(e) = read {
            return fail(&format!("{raw}: frame {index}: {e}"));
        }
        let start = Instant::now();
        let encoded = encoder.encode_raw_au(&frame);
        spent += start.elapsed().as_secs_f64();
        match encoded {
            Ok(au) => stream.extend_from_slice(&au),
            Err(e) => return fail(&format!("frame {index}: {e}")),
        }
    }
    if let Err(e) = std::fs::write(out, &stream) {
        return fail(&format!("{out}: {e}"));
    }
    println!("frames={frames} secs={spent:.3} bytes={}", stream.len());
    std::process::ExitCode::SUCCESS
}
