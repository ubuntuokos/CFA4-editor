//! DSDIFF files (Philips "Direct Stream Digital Interchange File Format", version 1.5).
//!
//! An IFF-style file with big-endian 64-bit chunk sizes: `FRM8` (form type `DSD `) holds
//! `FVER`, a `PROP` chunk of type `SND ` with the local chunks `FS  ` (sample rate), `CHNL`
//! (channel count and channel ids), `CMPR` (compression type: `DSD ` uncompressed or `DST `),
//! and the sound data: `DSD ` (bytes interleaved channel by channel, most significant bit first)
//! or `DST ` (compressed frames). Chunks are padded to an even size.

use crate::{C, Container, Dsd, Error, L, LFE, LS, MAX_CHANNELS, R, RS, Result, check_pcm_size, check_rate, known_layout_channels, to_known_layout};

/// The chunks in `b`, with whether each was cut short by the end of `b`.
fn chunks(b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8], bool)> + '_ {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let head = b.get(at..at.checked_add(12)?)?;
        let id = [head[0], head[1], head[2], head[3]];
        let size = u64::from_be_bytes([head[4], head[5], head[6], head[7], head[8], head[9], head[10], head[11]]);
        let start = at + 12;
        // A size past the end is cut to what is there (truncated downloads still play) and
        // reported, so the reader can mark the stream truncated.
        let declared = usize::try_from(size).ok().and_then(|s| start.checked_add(s));
        let end = declared.map_or(b.len(), |e| e.min(b.len()));
        let cut = declared.is_none_or(|e| e > b.len());
        at = end + (end - start) % 2;
        Some((id, &b[start..end], cut))
    })
}

/// DSDIFF channel ids in CFA4's WAV order (the multichannel left and right, `MLFT` / `MRGT`,
/// are read as `SLFT` / `SRGT`).
const ORDER: [&[u8; 4]; 6] = [b"SLFT", b"SRGT", b"C   ", b"LFE ", b"LS  ", b"RS  "];
const _: () = assert!(L == 0 && R == 1 && C == 2 && LFE == 3 && LS == 4 && RS == 5);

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
    read_within(b, u64::MAX)
}

/// [`read`] with a limit on the decimated PCM ([`crate::read_within`]).
pub fn read_within(b: &[u8], max_pcm_samples: u64) -> Result<Dsd> {
    if b.get(..4) != Some(b"FRM8") || b.get(12..16) != Some(b"DSD ") {
        return Err(Error::NotDsd);
    }
    // Only what the FRM8 size covers is the form's content; anything after it is not ours
    let form = u64::from_be_bytes([b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11]]);
    let declared_end = usize::try_from(form).ok().and_then(|s| s.checked_add(12));
    let mut truncated = declared_end.is_none_or(|e| e > b.len());
    let end = declared_end.map_or(b.len(), |e| e.min(b.len()));
    let body = b.get(16..end).ok_or(Error::Invalid("truncated FRM8"))?;
    let mut rate = 0u32;
    let mut ids: Vec<[u8; 4]> = Vec::new();
    let mut data: Option<&[u8]> = None;
    for (id, payload, cut) in chunks(body) {
        match &id {
            b"PROP" => {
                if payload.get(..4) != Some(b"SND ") {
                    continue;
                }
                for (sub, p, _) in chunks(&payload[4..]) {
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
            b"DSD " if data.is_none() => {
                data = Some(payload);
                truncated |= cut;
            }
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
    // a partial last frame: the file was cut inside it
    truncated |= !data.len().is_multiple_of(n);
    let mut planes = vec![Vec::with_capacity(per_channel); n];
    for frame in data.chunks_exact(n) {
        for (plane, &v) in planes.iter_mut().zip(frame) {
            plane.push(v);
        }
    }
    // Known ids go to the WAV order, as the layout their count stands for or else as 5.1 with
    // the missing speakers silent; anything else keeps the file's order.
    let positions: Option<Vec<usize>> = ids.iter().map(|id| ORDER.iter().position(|o| *o == id)).collect();
    let mut unique = positions.clone().unwrap_or_default();
    unique.sort_unstable();
    unique.dedup();
    if let Some(positions) = positions.filter(|p| unique.len() == p.len()) {
        let mut pairs: Vec<(usize, Vec<u8>)> = positions.into_iter().zip(planes).collect();
        pairs.sort_by_key(|(at, _)| *at);
        let (positions, sorted): (Vec<usize>, Vec<Vec<u8>>) = pairs.into_iter().unzip();
        check_pcm_size(known_layout_channels(sorted.len(), &positions), per_channel as u64 * 8, rate, max_pcm_samples)?;
        planes = to_known_layout(sorted, &positions);
    } else {
        check_pcm_size(planes.len(), per_channel as u64 * 8, rate, max_pcm_samples)?;
    }
    Ok(Dsd { rate, samples: per_channel as u64 * 8, channels: planes, container: Container::Dsdiff, truncated })
}

/// Writes a minimal DSDIFF file (tests: the FFmpeg `iff` demuxer reads it back).
pub fn write(dsd: &Dsd) -> Result<Vec<u8>> {
    let n = dsd.channels.len();
    if n == 0 || n > MAX_CHANNELS {
        return Err(Error::Unsupported("channel count"));
    }
    check_rate(dsd.rate)?;
    // DSDIFF stores whole bytes per channel: a partial last byte cannot be kept exactly
    if !dsd.samples.is_multiple_of(8) {
        return Err(Error::Unsupported("DSDIFF holds whole bytes per channel: the sample count must be a multiple of 8"));
    }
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
