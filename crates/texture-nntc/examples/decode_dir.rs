//! Decodes the payload in a directory with the CPU reference decoder and writes `nntc_decoded_t<N>.ppm` beside it.
//! Usage: `cargo run -p cfa4-texture-nntc --example decode_dir -- DIR`. A development aid for the oracle comparison.
use std::fs;

fn main() -> Result<(), String> {
    let dir = std::env::args().nth(1).ok_or("usage: decode_dir DIR")?;
    let read = |n: &str| fs::read(format!("{dir}/{n}")).map_err(|e| e.to_string());
    let d = cfa4_texture_nntc::decode::decode_mip0(&read("nntc.json")?, &read("nntc_lat0.dds")?, &read("nntc_lat1.dds")?)?;
    for (n, rgb) in d.textures.iter().enumerate() {
        let mut out = format!("P6\n{} {}\n255\n", d.width, d.height).into_bytes();
        out.extend_from_slice(rgb);
        fs::write(format!("{dir}/dec_t{n}.ppm"), out).map_err(|e| e.to_string())?;
    }
    Ok(())
}
