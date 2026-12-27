use super::*;
use proptest::prelude::*;

/// Test-only writer of the documented layout (the crate itself only reads).
pub(crate) struct Build {
    pub version: u8,
    pub hash: u64,
    pub values_type: u8,
    pub activation: u8,
    /// (width, height, weight_count, bias_count, weights, bias) as f32 values
    pub layers: Vec<(u32, u32, u32, u32, Vec<f32>, Vec<f32>)>,
    /// (width, height, mips, shift_x, shift_y, format, sampler, data)
    pub latents: Vec<(u32, u32, u32, u32, u32, u8, u8, Vec<u8>)>,
}

fn f32_to_f16(v: f32) -> u16 {
    // exact for the small values used in the tests
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    if v == 0.0 {
        return sign;
    }
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let man = (b >> 13) & 0x3ff;
    sign | ((exp as u16) << 10) | man as u16
}

impl Build {
    pub fn simple() -> Build {
        Build {
            version: 2,
            hash: 0x1122_3344_5566_7788,
            values_type: 0,
            activation: 1,
            layers: vec![(2, 3, 6, 2, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0], vec![0.5, -0.5])],
            latents: vec![(8, 4, 3, 1, 2, 1, 0, vec![7; 2 * 8 + 8 + 8])],
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        let v2 = self.version >= 2;
        let head = 5 + if v2 { 8 } else { 0 } + 8 + 4 + 8 * self.latents.len();
        let mut net = Vec::new();
        net.extend((self.layers.len() as u32).to_le_bytes());
        net.push(self.values_type);
        net.push(self.activation);
        for (w, h, wc, bc, ws, bs) in &self.layers {
            net.extend(w.to_le_bytes());
            net.extend(h.to_le_bytes());
            if v2 {
                net.extend(wc.to_le_bytes());
                net.extend(bc.to_le_bytes());
            }
            for x in ws.iter().chain(bs.iter()) {
                if self.values_type == 0 {
                    net.extend(x.to_le_bytes());
                } else {
                    net.extend(f32_to_f16(*x).to_le_bytes());
                }
            }
        }
        let mut lat_offsets = Vec::new();
        let mut lats = Vec::new();
        let mut at = (head + net.len()) as u64;
        for (w, h, m, sx, sy, f, s, d) in &self.latents {
            lat_offsets.push(at);
            let mut l = Vec::new();
            for x in [w, h, m, sx, sy] {
                l.extend(x.to_le_bytes());
            }
            l.push(*f);
            l.push(*s);
            l.extend(d);
            at += l.len() as u64;
            lats.extend(l);
        }
        let mut out = b"TSNC".to_vec();
        out.push(self.version);
        if v2 {
            out.extend(self.hash.to_le_bytes());
        }
        out.extend((head as u64).to_le_bytes());
        out.extend((self.latents.len() as u32).to_le_bytes());
        for o in lat_offsets {
            out.extend(o.to_le_bytes());
        }
        out.extend(net);
        out.extend(lats);
        out
    }
}

#[test]
fn reads_a_version_2_bundle() {
    let b = Bundle::parse(&Build::simple().bytes()).unwrap();
    assert_eq!((b.version, b.hash), (2, 0x1122_3344_5566_7788));
    assert_eq!(b.network.values_type, ValueType::Float32);
    assert_eq!(b.network.activation, Activation::Silu);
    let l = &b.network.layers[0];
    assert_eq!((l.width, l.height, l.row_stride()), (2, 3, 2));
    // column-major: index = col * stride + row
    assert_eq!(l.weight(0, 0), Some(1.0));
    assert_eq!(l.weight(1, 0), Some(2.0));
    assert_eq!(l.weight(0, 2), Some(5.0));
    assert_eq!(l.weight(1, 2), Some(6.0));
    assert_eq!(l.weight(2, 0), None);
    assert_eq!(l.weight(0, 3), None);
    assert_eq!(l.bias, vec![0.5, -0.5]);
    let lat = &b.latents[0];
    assert_eq!((lat.width, lat.height, lat.mip_count, lat.shift_x, lat.shift_y), (8, 4, 3, 1, 2));
    // mips: 8x4 -> 2x1 blocks = 16 bytes; 4x2 -> 1 block = 8; 2x1 -> 1 block = 8
    assert_eq!(lat.mip_range(0), Some(0..16));
    assert_eq!(lat.mip_range(1), Some(16..24));
    assert_eq!(lat.mip_range(2), Some(24..32));
    assert_eq!(lat.mip_range(3), None);
    assert_eq!(lat.mip(2).map(<[u8]>::len), Some(8));
}

#[test]
fn reads_half_precision_weights() {
    let mut b = Build::simple();
    b.values_type = 1;
    let got = Bundle::parse(&b.bytes()).unwrap();
    assert_eq!(got.network.values_type, ValueType::Float16);
    assert_eq!(got.network.layers[0].weights, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    assert_eq!(got.network.layers[0].bias, vec![0.5, -0.5]);
}

#[test]
fn reads_a_version_1_bundle_with_derived_counts() {
    let mut b = Build::simple();
    b.version = 1;
    let got = Bundle::parse(&b.bytes()).unwrap();
    assert_eq!((got.version, got.hash), (1, 0));
    assert_eq!((got.network.layers[0].weight_count, got.network.layers[0].bias_count), (6, 2));
}

#[test]
fn reads_a_padded_layer() {
    // 3 outputs padded to 4 rows per column, 2 inputs
    let mut b = Build::simple();
    b.layers = vec![(3, 2, 8, 4, vec![1., 2., 3., 0., 4., 5., 6., 0.], vec![9., 8., 7., 0.])];
    let got = Bundle::parse(&b.bytes()).unwrap();
    let l = &got.network.layers[0];
    assert_eq!(l.row_stride(), 4);
    assert_eq!(l.weight(2, 1), Some(6.0));
    assert_eq!(l.weight(0, 1), Some(4.0));
}

#[test]
fn activations_follow_the_reference_formulas() {
    assert_eq!(Activation::Relu.apply(-1.0), 0.0);
    assert_eq!(Activation::Relu.apply(2.0), 2.0);
    assert!((Activation::Silu.apply(1.0) - 0.731_058_6).abs() < 1e-6);
    assert!((Activation::Gelu.apply(1.0) - 0.5 * (1.0 + 1.0 / 1.544_79_f32.sqrt())).abs() < 1e-6);
}

#[test]
fn max_mip_levels_is_floor_log2_plus_one() {
    assert_eq!(max_mip_levels(1, 1), 1);
    assert_eq!(max_mip_levels(8, 4), 4);
    assert_eq!(max_mip_levels(5, 1), 3);
    assert_eq!(max_mip_levels(16_384, 1), 15);
}

fn err(b: &Build) -> Error {
    Bundle::parse(&b.bytes()).unwrap_err()
}

#[test]
fn refuses_each_malformed_header() {
    assert!(matches!(Bundle::parse(&[]), Err(Error::Truncated { .. })));
    let mut bytes = Build::simple().bytes();
    bytes[0] = b'X';
    assert_eq!(Bundle::parse(&bytes).unwrap_err(), Error::BadMagic);
    for v in [0u8, 3, 255] {
        let mut b = Build::simple();
        b.version = v;
        // the builder writes a version-2 layout for v >= 2; only the version byte matters here
        assert_eq!(err(&b), Error::UnsupportedVersion(v));
    }
    let mut bytes = Build::simple().bytes();
    bytes[13..21].copy_from_slice(&u64::MAX.to_le_bytes()); // network_offset
    assert!(matches!(Bundle::parse(&bytes), Err(Error::OffsetOutOfRange { what: "network", .. })));
    let mut bytes = Build::simple().bytes();
    bytes[21..25].copy_from_slice(&(MAX_LATENTS + 1).to_le_bytes());
    assert!(matches!(Bundle::parse(&bytes), Err(Error::TooMany { what: "latent", .. })));
    let mut bytes = Build::simple().bytes();
    bytes[21..25].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(Bundle::parse(&bytes), Err(Error::TooMany { .. })));
    let mut bytes = Build::simple().bytes();
    bytes[25..33].copy_from_slice(&u64::MAX.to_le_bytes()); // latent offset
    assert!(matches!(Bundle::parse(&bytes), Err(Error::OffsetOutOfRange { what: "latent", .. })));
}

#[test]
fn refuses_each_malformed_network() {
    let mut b = Build::simple();
    b.values_type = 2;
    assert_eq!(err(&b), Error::UnknownEnum { what: "valuesType", value: 2 });
    let mut b = Build::simple();
    b.activation = 3;
    assert_eq!(err(&b), Error::UnknownEnum { what: "activationType", value: 3 });
    let mut b = Build::simple();
    b.layers.clear();
    assert!(matches!(err(&b), Error::BadLayer { reason: "the network has no layers", .. }));
    let mut b = Build::simple();
    b.layers[0].0 = 0;
    assert!(matches!(err(&b), Error::BadLayer { reason: "a dimension is zero", .. }));
    let mut b = Build::simple();
    b.layers[0].2 = 5; // below width * height
    assert!(matches!(err(&b), Error::BadLayer { reason: "weightCount is below width * height", .. }));
    let mut b = Build::simple();
    b.layers[0].2 = 7; // not a whole number of columns
    assert!(matches!(err(&b), Error::BadLayer { reason: "weightCount is not a whole number of columns", .. }));
    let mut b = Build::simple();
    b.layers[0].3 = 3;
    assert!(matches!(err(&b), Error::BadLayer { reason: "biasCount differs from the stored output size", .. }));
    // counts that the file cannot back: refused before any allocation
    let mut b = Build::simple();
    b.layers[0].2 = u32::MAX;
    b.layers[0].3 = b.layers[0].2 / 3;
    assert!(matches!(err(&b), Error::Truncated { .. }));
    let mut b = Build::simple();
    b.layers[0].4[2] = f32::NAN;
    assert!(matches!(err(&b), Error::NonFinite { layer: 0, index: 2 }));
    let mut b = Build::simple();
    b.layers[0].5[0] = f32::INFINITY;
    assert!(matches!(err(&b), Error::NonFinite { layer: 0, index: 0 }));
}

#[test]
fn refuses_each_malformed_latent() {
    let mut b = Build::simple();
    b.latents[0].5 = 0;
    assert!(matches!(err(&b), Error::BadLatent { reason: "uncompressed latents are not supported (BC1 required)", .. }));
    let mut b = Build::simple();
    b.latents[0].5 = 9;
    assert_eq!(err(&b), Error::UnknownEnum { what: "texture format", value: 9 });
    let mut b = Build::simple();
    b.latents[0].0 = 0;
    assert!(matches!(err(&b), Error::BadLatent { reason: "a dimension is zero", .. }));
    let mut b = Build::simple();
    b.latents[0].1 = MAX_LATENT_DIMENSION + 1;
    assert!(matches!(err(&b), Error::BadLatent { reason: "a dimension is above the limit", .. }));
    let mut b = Build::simple();
    b.latents[0].2 = 0;
    assert!(matches!(err(&b), Error::BadLatent { reason: "no mip levels", .. }));
    let mut b = Build::simple();
    b.latents[0].2 = 5; // 8x4 has at most 4
    assert!(matches!(err(&b), Error::BadLatent { reason: "more mip levels than the resolution allows", .. }));
    let mut b = Build::simple();
    b.latents[0].7.pop();
    assert!(matches!(err(&b), Error::Truncated { what: "latent pixel data", .. }));
    // a 16384x16384 latent with no data behind it must not allocate
    let mut b = Build::simple();
    b.latents[0].0 = 16_384;
    b.latents[0].1 = 16_384;
    b.latents[0].2 = 15;
    assert!(matches!(err(&b), Error::Truncated { .. }));
}

#[test]
fn the_sampler_byte_is_ignored_and_trailing_bytes_are_allowed() {
    let mut b = Build::simple();
    b.latents[0].6 = 0xaa;
    let mut bytes = b.bytes();
    bytes.extend([1, 2, 3]);
    assert_eq!(Bundle::parse(&bytes).unwrap().latents[0].sampler, 0xaa);
}

#[test]
fn an_oversized_input_is_refused_up_front() {
    let big = vec![0u8; MAX_BUNDLE_BYTES + 1];
    assert!(matches!(Bundle::parse(&big), Err(Error::TooLarge { .. })));
}

#[test]
fn every_truncation_of_a_valid_bundle_is_an_error_not_a_panic() {
    for v in [1u8, 2] {
        for vt in [0u8, 1] {
            let mut b = Build::simple();
            b.version = v;
            b.values_type = vt;
            let bytes = b.bytes();
            assert!(Bundle::parse(&bytes).is_ok());
            // dropping the last byte always cuts the last latent's data
            for cut in 0..bytes.len() {
                assert!(Bundle::parse(&bytes[..cut]).is_err(), "v{v} type {vt} cut at {cut}");
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = Bundle::parse(&bytes);
    }

    #[test]
    fn random_bytes_behind_a_valid_magic_never_panic(rest in proptest::collection::vec(any::<u8>(), 0..512), v in 0u8..4) {
        let mut bytes = b"TSNC".to_vec();
        bytes.push(v);
        bytes.extend(rest);
        let _ = Bundle::parse(&bytes);
    }

    #[test]
    fn mutated_valid_bundles_never_panic(flips in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..8), v in 1u8..3, vt in 0u8..2) {
        let mut b = Build::simple();
        b.version = v;
        b.values_type = vt;
        let mut bytes = b.bytes();
        for (i, x) in flips {
            let len = bytes.len();
            bytes[i % len] = x;
        }
        // whatever it is, a result is returned; an Ok result must be internally consistent
        if let Ok(got) = Bundle::parse(&bytes) {
            for l in &got.network.layers {
                prop_assert_eq!(l.weights.len(), l.weight_count as usize);
                prop_assert_eq!(l.bias.len(), l.bias_count as usize);
            }
            for l in &got.latents {
                prop_assert_eq!(l.mip_range(l.mip_count - 1).map(|r| r.end), Some(l.data.len()));
            }
        }
    }
}
