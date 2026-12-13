use super::*;

/// The cheapest cost the format allows: the tests are about the format, not the KDF.
const FAST: Params = Params { m_cost_kib: 8, t_cost: 1, p_cost: 1 };

fn data(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 31 + i / 251) as u8).collect()
}

fn seal_bytes(plain: &[u8], pw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encrypt(plain, &mut out, pw, FAST).expect("encrypt");
    out
}

fn open_bytes(file: &[u8], pw: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    decrypt(file, &mut out, pw)?;
    Ok(out)
}

#[test]
fn files_of_every_size_around_a_chunk_round_trip() {
    for n in [0, 1, 15, 16, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK, 3 * CHUNK + 5] {
        let plain = data(n);
        let file = seal_bytes(&plain, b"correct horse");
        let chunks = if n == 0 { 1 } else { n.div_ceil(CHUNK) };
        assert_eq!(file.len(), HEADER + n + chunks * TAG, "size of a {n}-byte file");
        assert_eq!(open_bytes(&file, b"correct horse").unwrap(), plain, "{n} bytes");
    }
}

#[test]
fn the_same_file_encrypts_differently_every_time() {
    let a = seal_bytes(b"hello", b"pw");
    let b = seal_bytes(b"hello", b"pw");
    assert_ne!(a, b);
    assert!(is_encrypted(&a) && !is_encrypted(b"RIFF...."));
}

#[test]
fn a_wrong_or_empty_password_does_not_open_it() {
    let file = seal_bytes(&data(1000), b"right");
    assert!(matches!(open_bytes(&file, b"wrong"), Err(Error::WrongPasswordOrDamaged)));
    assert!(matches!(open_bytes(&file, b""), Err(Error::EmptyPassword)));
    assert!(matches!(encrypt(&b"x"[..], Vec::new(), b"", FAST), Err(Error::EmptyPassword)));
}

#[test]
fn any_changed_byte_is_noticed() {
    let plain = data(CHUNK + 100);
    let file = seal_bytes(&plain, b"pw");
    // every header byte (except those the parser already rejects or that name a different cost),
    // and bytes across both chunks
    for at in (0..file.len()).step_by(97).chain(0..HEADER) {
        let mut bad = file.clone();
        bad[at] ^= 0x01;
        assert!(open_bytes(&bad, b"pw").is_err(), "a change at byte {at} was not noticed");
    }
}

#[test]
fn a_cut_off_or_extended_file_is_noticed() {
    let plain = data(2 * CHUNK + 10);
    let file = seal_bytes(&plain, b"pw");
    // cut at a chunk boundary: the end looks like a clean end but the last chunk is not flagged last
    let cut = HEADER + CHUNK + TAG;
    assert!(open_bytes(&file[..cut], b"pw").is_err(), "cut between chunks");
    assert!(open_bytes(&file[..cut + HEADER], b"pw").is_err(), "cut inside a chunk");
    assert!(open_bytes(&file[..file.len() - 1], b"pw").is_err(), "one byte short");
    assert!(open_bytes(&file[..HEADER], b"pw").is_err(), "header only");
    let mut longer = file.clone();
    longer.extend_from_slice(&[0u8; 20]);
    assert!(open_bytes(&longer, b"pw").is_err(), "extra bytes");
    // swapped chunks
    let mut swapped = file[..HEADER].to_vec();
    let sealed = CHUNK + TAG;
    swapped.extend_from_slice(&file[HEADER + sealed..HEADER + 2 * sealed]);
    swapped.extend_from_slice(&file[HEADER..HEADER + sealed]);
    swapped.extend_from_slice(&file[HEADER + 2 * sealed..]);
    assert!(open_bytes(&swapped, b"pw").is_err(), "swapped chunks");
}

#[test]
fn a_header_asking_for_too_much_is_refused_before_any_work() {
    let file = seal_bytes(b"x", b"pw");
    let mut bad = file.clone();
    bad[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(Decryptor::new(&bad[..], b"pw"), Err(Error::Unsupported(_))));
    let mut bad = file.clone();
    bad[16..20].copy_from_slice(&0u32.to_le_bytes());
    assert!(matches!(Decryptor::new(&bad[..], b"pw"), Err(Error::Unsupported(_))));
    let mut bad = file.clone();
    bad[8] = 2;
    assert!(matches!(Decryptor::new(&bad[..], b"pw"), Err(Error::Unsupported(_))));
    assert!(matches!(Decryptor::new(&b"not encrypted at all, just text, long enough to have a header"[..], b"pw"), Err(Error::NotEncrypted)));
    assert!(matches!(Decryptor::new(&b"short"[..], b"pw"), Err(Error::NotEncrypted)));
    assert!(matches!(encrypt(&b"x"[..], Vec::new(), b"pw", Params { m_cost_kib: u32::MAX, ..FAST }), Err(Error::Unsupported(_))));
}

#[test]
fn reading_in_small_pieces_gives_the_same_plaintext() {
    let plain = data(CHUNK + 777);
    let file = seal_bytes(&plain, b"pw");
    let mut d = Decryptor::new(&file[..], b"pw").unwrap();
    let mut got = Vec::new();
    let mut piece = [0u8; 7];
    loop {
        let n = d.read(&mut piece).unwrap();
        if n == 0 {
            break;
        }
        got.extend_from_slice(&piece[..n]);
    }
    assert_eq!(got, plain);
}

/// A chunk sealed by an independent AES-GCM (Python `cryptography` 50) for a fixed key, nonce prefix
/// and header, so that a change of the layout (nonce, associated data) shows up here.
#[test]
fn a_chunk_matches_an_independent_aes_gcm() {
    let header = Header { params: FAST, salt: [7; 16], prefix: [1, 2, 3, 4, 5, 6, 7] };
    let key = [9u8; 32];
    let aead = cipher(&key).unwrap();
    let aad = header.to_bytes();
    let sealed = aead.encrypt(&nonce(&header.prefix, 0, true), Payload { msg: b"CFA4 test vector", aad: &aad }).unwrap();
    assert_eq!(hex(&aad), "43464134454e433101011000080000000100000001000000070707070707070707070707070707070102030405060700");
    assert_eq!(hex(&sealed), "c62a5d424c2a57e30180b8f4264fc20f970ff0116607b4d0b67e154455179e3e");
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
