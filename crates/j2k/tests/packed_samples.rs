//! ST 428-24 Annex A sample packed images, as local oracles. SMPTE's copyright covers the
//! files, so they are never in the repository: set `CFA4_ST428_24_DIR` to the folder with
//! `sample_kdu.0000001.pdc.j2c` and `sample_ojph.0000001.pdc.j2c` (the `elements` folder of the
//! standard's package). Without it the test does nothing.

use cfa4_j2k::packed::{decode_packed, encode_packed, inspect};

#[test]
fn the_annex_a_samples_decode_alike_and_re_encode_exactly() {
    let Some(dir) = std::env::var_os("CFA4_ST428_24_DIR") else { return };
    let dir = std::path::Path::new(&dir);
    let kdu = std::fs::read(dir.join("sample_kdu.0000001.pdc.j2c")).unwrap();
    let ojph = std::fs::read(dir.join("sample_ojph.0000001.pdc.j2c")).unwrap();
    for (name, data) in [("kdu", &kdu), ("ojph", &ojph)] {
        let errors: Vec<_> = inspect(data).unwrap().into_iter().filter(|i| i.error).collect();
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
    // both encode the same TIFF losslessly
    let a = decode_packed(&kdu).unwrap();
    let b = decode_packed(&ojph).unwrap();
    assert_eq!(a, b);
    assert_eq!((a.width, a.height), (2048, 1080));
    // the sample's pixels hold every code value of 0..=4095
    let mut seen = vec![false; 4096];
    for p in &a.planes {
        for &v in p {
            seen[usize::from(v)] = true;
        }
    }
    assert!(seen.iter().all(|&s| s), "not every code value occurs");
    // our own packed image of it is conformant and decodes to the same samples
    let ours = encode_packed(a.width, a.height, [&a.planes[0], &a.planes[1], &a.planes[2]]).unwrap();
    assert!(inspect(&ours).unwrap().is_empty());
    assert_eq!(decode_packed(&ours).unwrap(), a);
}
