//! DSDIFF files (Philips "Direct Stream Digital Interchange File Format", version 1.5).
//!
//! An IFF-style file with big-endian 64-bit chunk sizes: `FRM8` (form type `DSD `) holds
//! `FVER`, a `PROP` chunk of type `SND ` with the local chunks `FS  ` (sample rate), `CHNL`
//! (channel count and channel ids), `CMPR` (compression type: `DSD ` uncompressed or `DST `),
//! and the sound data: `DSD ` (bytes interleaved channel by channel, most significant bit first)
//! or `DST ` (compressed frames). Chunks are padded to an even size.

use crate::{Container, Dsd, Error, MAX_CHANNELS, Result, check_rate};

fn chunks(b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> + '_ {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let head = b.get(at..at + 12)?;
        let id = [head[0], head[1], head[2], head[3]];
        let size = u64::from_be_bytes([head[4], head[5], head[6], head[7], head[8], head[9], head[10], head[11]]);
        let start = at + 12;
        // A size past the end is cut to what is there (truncated downloads still play).
        let end = usize::try_from(size).ok().and_then(|s| start.checked_add(s)).map_or(b.len(), |e| e.min(b.len()));
        at = end + (end - start) % 2;
        Some((id, &b[start..end]))
    })
}

/// DSDIFF channel ids in CFA4's WAV order (the multichannel left and right, `MLFT` / `MRGT`,
/// are read as `SLFT` / `SRGT`).
const ORDER: [&[u8; 4]; 6] = [b"SLFT", b"SRGT", b"C   ", b"LFE ", b"LS  ", b"RS  "];

/// The stereo id for the multichannel left and right ids; every other id as it is.
fn normalise(id: [u8; 4]) -> [u8; 4] {
    match &id {
        b"MLFT" => *b"SLFT",
        b"MRGT" => *b"SRGT",
        _ => id,
    }
}

/// The channel ids the writer gives `n` channels in CFA4's WAV order (the DSF layouts).
fn ids_for(n: usize) -> &'static [&'static [u8; 4]] {
    match n {
        1 => &[b"C   "],
        2 => &[b"SLFT", b"SRGT"],
        3 => &[b"MLFT", b"MRGT", b"C   "],
        4 => &[b"MLFT", b"MRGT", b"LS  ", b"RS  "],
        5 => &[b"MLFT", b"MRGT", b"C   ", b"LS  ", b"RS  "],
        _ => &[b"MLFT", b"MRGT", b"C   ", b"LFE ", b"LS  ", b"RS  "],
    }
}

/// Reads a DSDIFF file.
pub fn read(b: &[u8]) -> Result<Dsd> {
    if b.get(..4) != Some(b"FRM8") || b.get(12..16) != Some(b"DSD ") {
        return Err(Error::NotDsd);
    }
    let body = b.get(16..).ok_or(Error::Invalid("truncated FRM8"))?;
    let mut rate = 0u32;
    let mut ids: Vec<[u8; 4]> = Vec::new();
    let mut data: Option<&[u8]> = None;
    for (id, payload) in chunks(body) {
        match &id {
            b"PROP" => {
                if payload.get(..4) != Some(b"SND ") {
                    continue;
                }
                for (sub, p) in chunks(&payload[4..]) {
                    match &sub {
                        b"FS  " => {
                            let s = p.get(..4).ok_or(Error::Invalid("FS chunk"))?;
                            rate = u32::from_be_bytes([s[0], s[1], s[2], s[3]]);
                        }
                        b"CHNL" => {
                            let n = p.get(..2).map(|s| usize::from(u16::from_be_bytes([s[0], s[1]]))).ok_or(Error::Invalid("CHNL chunk"))?;
                            if n == 0 || n > MAX_CHANNELS {
                                return Err(Error::Unsupported("channel count"));
                            }
                            ids = (0..n)
                                .map(|i| p.get(2 + 4 * i..6 + 4 * i).map(|s| normalise([s[0], s[1], s[2], s[3]])).ok_or(Error::Invalid("CHNL chunk")))
                                .collect::<Result<_>>()?;
                        }
                        b"CMPR" => match p.get(..4) {
                            Some(b"DSD ") => {}
                            Some(b"DST ") => return Err(Error::Dst),
                            _ => return Err(Error::Unsupported("compression type")),
                        },
                        _ => {}
                    }
                }
            }
            b"DSD " => data = Some(payload),
            b"DST " => return Err(Error::Dst),
            _ => {}
        }
    }
    check_rate(rate)?;
    let n = ids.len();
    if n == 0 {
        return Err(Error::Invalid("no CHNL chunk"));
    }
    let data = data.ok_or(Error::Empty)?;
    let per_channel = data.len() / n;
    if per_channel == 0 {
        return Err(Error::Empty);
    }
    let mut planes = vec![Vec::with_capacity(per_channel); n];
    for frame in data.chunks_exact(n) {
        for (plane, &v) in planes.iter_mut().zip(frame) {
            plane.push(v);
        }
    }
    // Known ids go to the WAV order; anything else keeps the file's order.
    if ids.iter().all(|id| ORDER.contains(&id)) {
        let mut pairs: Vec<([u8; 4], Vec<u8>)> = ids.into_iter().zip(planes).collect();
        pairs.sort_by_key(|(id, _)| ORDER.iter().position(|o| *o == id));
        planes = pairs.into_iter().map(|(_, p)| p).collect();
    }
    Ok(Dsd { rate, samples: per_channel as u64 * 8, channels: planes, container: Container::Dsdiff })
}

/// Writes a minimal DSDIFF file (tests: the FFmpeg `iff` demuxer reads it back).
pub fn write(dsd: &Dsd) -> Result<Vec<u8>> {
    let n = dsd.channels.len();
    if n == 0 || n > MAX_CHANNELS {
        return Err(Error::Unsupported("channel count"));
    }
    check_rate(dsd.rate)?;
    let bytes = usize::try_from(dsd.samples / 8).map_err(|_| Error::Invalid("sample count"))?;
    if dsd.channels.iter().any(|c| c.len() < bytes) {
        return Err(Error::Invalid("a channel is shorter than the sample count"));
    }
    let ids = ids_for(n);
    let chunk = |id: &[u8; 4], body: &[u8], out: &mut Vec<u8>| {
        out.extend_from_slice(id);
        out.extend_from_slice(&(body.len() as u64).to_be_bytes());
        out.extend_from_slice(body);
        if body.len() % 2 == 1 {
            out.push(0);
        }
    };
    let mut prop = b"SND ".to_vec();
    chunk(b"FS  ", &dsd.rate.to_be_bytes(), &mut prop);
    let mut chnl = (n as u16).to_be_bytes().to_vec();
    for id in ids {
        chnl.extend_from_slice(*id);
    }
    chunk(b"CHNL", &chnl, &mut prop);
    let mut cmpr = b"DSD ".to_vec();
    cmpr.extend_from_slice(&[14]);
    cmpr.extend_from_slice(b"not compressed");
    chunk(b"CMPR", &cmpr, &mut prop);
    let mut body = b"DSD ".to_vec();
    chunk(b"FVER", &0x0105_0000u32.to_be_bytes(), &mut body);
    chunk(b"PROP", &prop, &mut body);
    let mut sound = Vec::with_capacity(bytes * n);
    for i in 0..bytes {
        for c in &dsd.channels {
            sound.push(c[i]);
        }
    }
    chunk(b"DSD ", &sound, &mut body);
    let mut out = b"FRM8".to_vec();
    out.extend_from_slice(&(body.len() as u64).to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}
