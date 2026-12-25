//! OSC 1.0 packets: a small parser and writer (CFA4-CONTROL-SURFACE-001 F-OSC, plan 1.1 D-5).
//!
//! Pure functions, no I/O and no clock; the L5 crate owns the UDP socket. The argument types are
//! the ones a control surface needs: `i` (32-bit integer), `f` (32-bit float), `s` (string),
//! `b` (blob), `T` and `F` (booleans); an `N` (nil) is read as a nil argument. Any other type tag
//! (a 64-bit integer, a time tag argument, an array...) is refused with [`OscError::UnknownType`]
//! so a packet never decodes to something half understood.
//!
//! The input is hostile (R2.4). Every length is checked against the bytes that are really there and
//! against a fixed limit before anything is allocated, a bundle nests at most [`MAX_DEPTH`] deep, and
//! no function indexes a slice without `get`.

use std::fmt;

/// The largest packet read or written, in bytes (a UDP datagram of a control message is far smaller).
pub const MAX_PACKET: usize = 8192;
/// The most arguments in one message.
pub const MAX_ARGS: usize = 64;
/// The deepest bundle nesting.
pub const MAX_DEPTH: usize = 4;
/// The most elements in one bundle.
pub const MAX_BUNDLE_ITEMS: usize = 64;
/// The longest address pattern, in bytes.
pub const MAX_ADDRESS: usize = 256;

/// One OSC argument.
#[derive(Clone, Debug, PartialEq)]
pub enum OscArg {
    Int(i32),
    Float(f32),
    Str(String),
    Blob(Vec<u8>),
    Bool(bool),
    Nil,
}

impl OscArg {
    /// The argument as a number, when it is one (`i`, `f`, `T` as 1, `F` as 0).
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            OscArg::Int(i) => Some(f64::from(*i)),
            OscArg::Float(f) if f.is_finite() => Some(f64::from(*f)),
            OscArg::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }
}

/// One OSC message: an address and its arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct OscMessage {
    pub address: String,
    pub args: Vec<OscArg>,
}

/// An OSC packet: one message, or a bundle with a time tag.
#[derive(Clone, Debug, PartialEq)]
pub enum OscPacket {
    Message(OscMessage),
    Bundle { time_tag: u64, items: Vec<OscPacket> },
}

impl OscPacket {
    /// Every message of the packet, bundles flattened in order; the time tag is not used (a control
    /// message acts when it arrives).
    #[must_use]
    pub fn messages(&self) -> Vec<&OscMessage> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect<'a>(&'a self, out: &mut Vec<&'a OscMessage>) {
        match self {
            OscPacket::Message(m) => out.push(m),
            OscPacket::Bundle { items, .. } => items.iter().for_each(|i| i.collect(out)),
        }
    }
}

/// Why a packet was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OscError {
    TooLarge,
    Truncated,
    BadAddress,
    BadTypeTags,
    UnknownType(char),
    BadString,
    BadSize,
    TooManyArgs,
    TooManyItems,
    TooDeep,
    NotAMessageOrBundle,
}

impl fmt::Display for OscError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OscError::TooLarge => f.write_str("OSC packet too large"),
            OscError::Truncated => f.write_str("OSC packet cut short"),
            OscError::BadAddress => f.write_str("OSC address does not start with / or is too long"),
            OscError::BadTypeTags => f.write_str("OSC type tag string missing or malformed"),
            OscError::UnknownType(c) => write!(f, "OSC argument type '{c}' is not supported"),
            OscError::BadString => f.write_str("OSC string is not terminated or not UTF-8"),
            OscError::BadSize => f.write_str("OSC size field is out of range"),
            OscError::TooManyArgs => f.write_str("OSC message has too many arguments"),
            OscError::TooManyItems => f.write_str("OSC bundle has too many elements"),
            OscError::TooDeep => f.write_str("OSC bundles nest too deep"),
            OscError::NotAMessageOrBundle => f.write_str("OSC packet is neither a message nor a bundle"),
        }
    }
}

impl std::error::Error for OscError {}

/// Reads the packet in `bytes`.
///
/// # Errors
/// An [`OscError`] when the bytes are not a well-formed packet within the limits above.
pub fn decode(bytes: &[u8]) -> Result<OscPacket, OscError> {
    if bytes.len() > MAX_PACKET {
        return Err(OscError::TooLarge);
    }
    packet(bytes, 0)
}

fn packet(bytes: &[u8], depth: usize) -> Result<OscPacket, OscError> {
    match bytes.first() {
        Some(b'/') => message(bytes).map(OscPacket::Message),
        Some(b'#') => bundle(bytes, depth),
        _ => Err(OscError::NotAMessageOrBundle),
    }
}

/// A cursor over the packet's bytes; every read is checked.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], OscError> {
        let end = self.at.checked_add(n).ok_or(OscError::Truncated)?;
        let got = self.bytes.get(self.at..end).ok_or(OscError::Truncated)?;
        self.at = end;
        Ok(got)
    }

    fn be4(&mut self) -> Result<[u8; 4], OscError> {
        let b = self.take(4)?;
        Ok([
            *b.first().ok_or(OscError::Truncated)?,
            *b.get(1).ok_or(OscError::Truncated)?,
            *b.get(2).ok_or(OscError::Truncated)?,
            *b.get(3).ok_or(OscError::Truncated)?,
        ])
    }

    /// A NUL-terminated string padded to a multiple of four bytes.
    fn string(&mut self, limit: usize) -> Result<String, OscError> {
        let rest = self.bytes.get(self.at..).ok_or(OscError::Truncated)?;
        let len = rest.iter().position(|b| *b == 0).ok_or(OscError::BadString)?;
        if len > limit {
            return Err(OscError::BadString);
        }
        let text = std::str::from_utf8(rest.get(..len).ok_or(OscError::BadString)?).map_err(|_| OscError::BadString)?.to_owned();
        let padded = (len + 4) & !3; // the terminator and the padding up to the next multiple of four
        self.take(padded)?;
        Ok(text)
    }

    fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }
}

fn message(bytes: &[u8]) -> Result<OscMessage, OscError> {
    let mut r = Reader { bytes, at: 0 };
    let address = r.string(MAX_ADDRESS).map_err(|_| OscError::BadAddress)?;
    if !address.starts_with('/') {
        return Err(OscError::BadAddress);
    }
    if r.done() {
        // OSC 1.0 allows a message with no type tag string; it carries no arguments
        return Ok(OscMessage { address, args: Vec::new() });
    }
    let tags = r.string(MAX_ARGS + 1).map_err(|_| OscError::BadTypeTags)?;
    let mut tags = tags.chars();
    if tags.next() != Some(',') {
        return Err(OscError::BadTypeTags);
    }
    let mut args = Vec::new();
    for tag in tags {
        if args.len() >= MAX_ARGS {
            return Err(OscError::TooManyArgs);
        }
        args.push(match tag {
            'i' => OscArg::Int(i32::from_be_bytes(r.be4()?)),
            'f' => OscArg::Float(f32::from_be_bytes(r.be4()?)),
            's' => OscArg::Str(r.string(MAX_PACKET)?),
            'b' => {
                let n = usize::try_from(u32::from_be_bytes(r.be4()?)).map_err(|_| OscError::BadSize)?;
                if n > MAX_PACKET {
                    return Err(OscError::BadSize);
                }
                let data = r.take(n)?.to_vec();
                r.take((4 - n % 4) % 4)?;
                OscArg::Blob(data)
            }
            'T' => OscArg::Bool(true),
            'F' => OscArg::Bool(false),
            'N' => OscArg::Nil,
            other => return Err(OscError::UnknownType(other)),
        });
    }
    Ok(OscMessage { address, args })
}

fn bundle(bytes: &[u8], depth: usize) -> Result<OscPacket, OscError> {
    if depth >= MAX_DEPTH {
        return Err(OscError::TooDeep);
    }
    let mut r = Reader { bytes, at: 0 };
    if r.string(8)? != "#bundle" {
        return Err(OscError::NotAMessageOrBundle);
    }
    let hi = u64::from(u32::from_be_bytes(r.be4()?));
    let lo = u64::from(u32::from_be_bytes(r.be4()?));
    let mut items = Vec::new();
    while !r.done() {
        if items.len() >= MAX_BUNDLE_ITEMS {
            return Err(OscError::TooManyItems);
        }
        let n = usize::try_from(u32::from_be_bytes(r.be4()?)).map_err(|_| OscError::BadSize)?;
        if n == 0 || n % 4 != 0 {
            return Err(OscError::BadSize);
        }
        items.push(packet(r.take(n)?, depth + 1)?);
    }
    Ok(OscPacket::Bundle { time_tag: (hi << 32) | lo, items })
}

/// Writes one message (used for the feedback to a client).
///
/// # Errors
/// [`OscError::BadAddress`] for an address that does not start with `/` or is too long,
/// [`OscError::TooManyArgs`], and [`OscError::TooLarge`] when the packet would pass [`MAX_PACKET`].
pub fn encode(m: &OscMessage) -> Result<Vec<u8>, OscError> {
    if !m.address.starts_with('/') || m.address.len() > MAX_ADDRESS || m.address.contains('\0') {
        return Err(OscError::BadAddress);
    }
    if m.args.len() > MAX_ARGS {
        return Err(OscError::TooManyArgs);
    }
    let mut out = Vec::new();
    put_string(&mut out, &m.address)?;
    let mut tags = String::from(",");
    for a in &m.args {
        tags.push(match a {
            OscArg::Int(_) => 'i',
            OscArg::Float(_) => 'f',
            OscArg::Str(_) => 's',
            OscArg::Blob(_) => 'b',
            OscArg::Bool(true) => 'T',
            OscArg::Bool(false) => 'F',
            OscArg::Nil => 'N',
        });
    }
    put_string(&mut out, &tags)?;
    for a in &m.args {
        match a {
            OscArg::Int(i) => out.extend_from_slice(&i.to_be_bytes()),
            OscArg::Float(f) => out.extend_from_slice(&f.to_be_bytes()),
            OscArg::Str(s) => put_string(&mut out, s)?,
            OscArg::Blob(b) => {
                let n = u32::try_from(b.len()).map_err(|_| OscError::TooLarge)?;
                out.extend_from_slice(&n.to_be_bytes());
                out.extend_from_slice(b);
                out.resize(out.len() + (4 - b.len() % 4) % 4, 0);
            }
            OscArg::Bool(_) | OscArg::Nil => {}
        }
        if out.len() > MAX_PACKET {
            return Err(OscError::TooLarge);
        }
    }
    Ok(out)
}

fn put_string(out: &mut Vec<u8>, s: &str) -> Result<(), OscError> {
    if s.contains('\0') {
        return Err(OscError::BadString);
    }
    out.extend_from_slice(s.as_bytes());
    out.resize(out.len() + 4 - s.len() % 4, 0); // the terminator and the padding
    if out.len() > MAX_PACKET {
        return Err(OscError::TooLarge);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(address: &str, args: Vec<OscArg>) -> OscMessage {
        OscMessage { address: address.into(), args }
    }

    #[test]
    fn a_message_round_trips_with_every_supported_type() {
        let m = msg(
            "/cfa4/mixer/strip/A1/volume",
            vec![
                OscArg::Int(-7),
                OscArg::Float(0.5),
                OscArg::Str("héj".into()),
                OscArg::Blob(vec![1, 2, 3, 4, 5]),
                OscArg::Bool(true),
                OscArg::Bool(false),
                OscArg::Nil,
            ],
        );
        let bytes = encode(&m).unwrap();
        assert_eq!(bytes.len() % 4, 0);
        assert_eq!(decode(&bytes).unwrap(), OscPacket::Message(m));
    }

    #[test]
    fn the_standard_example_decodes() {
        // "/oscillator/4/frequency" ",f" 440.0 from the OSC 1.0 specification's examples
        let mut b = b"/oscillator/4/frequency\0".to_vec();
        b.extend_from_slice(b",f\0\0");
        b.extend_from_slice(&440.0f32.to_be_bytes());
        let OscPacket::Message(m) = decode(&b).unwrap() else { panic!("not a message") };
        assert_eq!(m.address, "/oscillator/4/frequency");
        assert_eq!(m.args, vec![OscArg::Float(440.0)]);
    }

    #[test]
    fn a_message_without_type_tags_has_no_arguments() {
        let m = decode(b"/ping\0\0\0").unwrap();
        assert_eq!(m, OscPacket::Message(msg("/ping", vec![])));
    }

    #[test]
    fn a_bundle_flattens_in_order_and_keeps_the_time_tag() {
        let a = encode(&msg("/a", vec![OscArg::Int(1)])).unwrap();
        let b = encode(&msg("/b", vec![OscArg::Int(2)])).unwrap();
        let mut bytes = b"#bundle\0".to_vec();
        bytes.extend_from_slice(&1u64.to_be_bytes());
        for part in [&a, &b] {
            bytes.extend_from_slice(&u32::try_from(part.len()).unwrap().to_be_bytes());
            bytes.extend_from_slice(part);
        }
        let p = decode(&bytes).unwrap();
        assert!(matches!(&p, OscPacket::Bundle { time_tag: 1, .. }));
        let names: Vec<&str> = p.messages().iter().map(|m| m.address.as_str()).collect();
        assert_eq!(names, ["/a", "/b"]);
    }

    #[test]
    fn hostile_input_is_refused_never_a_panic() {
        assert_eq!(decode(b""), Err(OscError::NotAMessageOrBundle));
        assert_eq!(decode(b"hello"), Err(OscError::NotAMessageOrBundle));
        assert_eq!(decode(&vec![b'/'; MAX_PACKET + 1]), Err(OscError::TooLarge));
        assert!(decode(b"/a\0\0,i\0\0\x00\x00").is_err(), "an integer cut short");
        assert!(decode(b"/a\0\0,q\0\0").is_err(), "an unknown tag");
        assert!(decode(b"/a\0\0i\0\0\0").is_err(), "no comma");
        assert!(decode(b"/a").is_err(), "no terminator");
        // a blob that claims 4 GiB
        let mut b = b"/a\0\0,b\0\0".to_vec();
        b.extend_from_slice(&u32::MAX.to_be_bytes());
        assert!(decode(&b).is_err());
        // a bundle element that claims more than there is, and one with a size that is not a multiple of four
        let mut bytes = b"#bundle\0".to_vec();
        bytes.extend_from_slice(&[0; 8]);
        bytes.extend_from_slice(&1000u32.to_be_bytes());
        assert!(decode(&bytes).is_err());
        let mut odd = b"#bundle\0".to_vec();
        odd.extend_from_slice(&[0; 8]);
        odd.extend_from_slice(&3u32.to_be_bytes());
        odd.extend_from_slice(b"/a\0");
        assert_eq!(decode(&odd), Err(OscError::BadSize));
    }

    #[test]
    fn nesting_and_counts_are_bounded() {
        let mut inner = encode(&msg("/x", vec![])).unwrap();
        for _ in 0..=MAX_DEPTH {
            let mut outer = b"#bundle\0".to_vec();
            outer.extend_from_slice(&[0; 8]);
            outer.extend_from_slice(&u32::try_from(inner.len()).unwrap().to_be_bytes());
            outer.extend_from_slice(&inner);
            inner = outer;
        }
        assert_eq!(decode(&inner), Err(OscError::TooDeep));
        let mut many = b"/a\0\0,".to_vec();
        many.extend(std::iter::repeat_n(b'T', MAX_ARGS + 1));
        many.resize(many.len().div_ceil(4) * 4 + 4, 0);
        assert!(decode(&many).is_err());
    }

    #[test]
    fn every_truncation_of_a_valid_packet_is_handled() {
        let bytes = encode(&msg("/cfa4/x", vec![OscArg::Int(1), OscArg::Str("ab".into()), OscArg::Blob(vec![9; 6])])).unwrap();
        for n in 0..bytes.len() {
            let _ = decode(bytes.get(..n).unwrap());
        }
    }

    #[test]
    fn the_writer_refuses_what_the_reader_would_refuse() {
        assert_eq!(encode(&msg("no-slash", vec![])), Err(OscError::BadAddress));
        assert_eq!(encode(&msg("/a\0b", vec![])), Err(OscError::BadAddress));
        assert_eq!(encode(&msg("/a", vec![OscArg::Str("x\0y".into())])), Err(OscError::BadString));
        assert_eq!(encode(&msg("/a", vec![OscArg::Nil; MAX_ARGS + 1])), Err(OscError::TooManyArgs));
        assert_eq!(encode(&msg("/a", vec![OscArg::Blob(vec![0; MAX_PACKET])])), Err(OscError::TooLarge));
    }

    #[test]
    fn numbers_read_as_numbers_only_when_they_are() {
        assert_eq!(OscArg::Int(3).as_f64(), Some(3.0));
        assert_eq!(OscArg::Float(0.25).as_f64(), Some(0.25));
        assert_eq!(OscArg::Bool(true).as_f64(), Some(1.0));
        assert_eq!(OscArg::Float(f32::NAN).as_f64(), None);
        assert_eq!(OscArg::Str("1".into()).as_f64(), None);
    }
}
