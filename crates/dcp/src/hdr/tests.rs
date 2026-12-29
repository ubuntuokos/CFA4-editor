use super::*;

fn prop(metadata: &str, name: &str, value: &str) -> ExtensionProperty {
    ExtensionProperty { metadata: metadata.into(), name: name.into(), value: value.into() }
}

fn r(num: i64, den: i64) -> Rational {
    Rational { num, den }
}

#[test]
fn the_labels_are_the_registered_ones() {
    let hex = |l: &[u8; 16]| l.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(".");
    assert_eq!(hex(&TRANSFER_ST2084), "06.0E.2B.34.04.01.01.0D.04.01.01.01.01.0A.00.00");
    assert_eq!(hex(&PHFR_2K), "06.0E.2B.34.04.01.01.0D.0E.16.02.02.03.01.01.03");
    assert_eq!(hex(&PHFR_4K), "06.0E.2B.34.04.01.01.0D.0E.16.02.02.03.01.01.04");
}

#[test]
fn the_composition_flag_follows_table_4() {
    assert_eq!(cpl_flag(&[]), CplFlag::Absent);
    assert_eq!(cpl_flag(&[prop("DCP Constraints Profile", "EOTF", "ST 2084")]), CplFlag::Absent, "another ExtensionMetadata");
    assert_eq!(cpl_flag(&[prop(METADATA_NAME, "EOTF", " ST 2084 ")]), CplFlag::St2084);
    assert_eq!(cpl_flag(&[prop(METADATA_NAME, "EOTF", "ST 428-1")]), CplFlag::Other(Some("ST 428-1".into())));
    assert_eq!(cpl_flag(&[prop(METADATA_NAME, "Other", "x")]), CplFlag::Other(None));
}

#[test]
fn the_edit_rates_follow_table_2() {
    assert_eq!(edit_rates(false, false), [24, 48, 60, 96, 120]);
    assert_eq!(edit_rates(true, false), [24, 48, 60]);
    assert_eq!(edit_rates(false, true), [24, 48, 60]);
    assert!(edit_rates(true, true).is_empty(), "3D 4K HDR is not in the table");
}

#[test]
fn the_codestream_limits_follow_table_5_exactly() {
    let l = codestream_limits(r(24, 1), false).unwrap();
    assert_eq!((l.total, l.component_1, l.components_2_3), (2_343_750, 2_343_750, 1_171_875));
    let l = codestream_limits(r(60, 1), false).unwrap();
    assert_eq!((l.total, l.components_2_3), (937_500, 468_750));
    let l = codestream_limits(r(24, 1), true).unwrap();
    assert_eq!((l.total, l.components_2_3), (1_171_875, 585_937), "floor(14 062 500 / 24)");
    // a rate that does not divide: floor, not round (R = 120000/1001)
    let l = codestream_limits(r(120_000, 1001), false).unwrap();
    assert_eq!(l.total, 56_250_000 * 1001 / 120_000);
    assert_eq!(codestream_limits(r(0, 1), false), None);
    assert_eq!(codestream_limits(r(24, 0), false), None);
}

#[test]
fn a_phfr_picture_is_recognised_by_its_label() {
    assert_eq!(phfr_label(&PHFR_2K), Some(Phfr::K2));
    assert_eq!(phfr_label(&PHFR_4K), Some(Phfr::K4));
    assert_eq!(phfr_label(&TRANSFER_ST2084), None);
    assert!(phfr_rate_problems(r(48, 1), r(96, 1)).is_empty());
    assert!(phfr_rate_problems(r(50, 1), r(100, 1)).is_empty());
    assert!(phfr_rate_problems(r(60, 1), r(120, 1)).is_empty());
    assert_eq!(phfr_rate_problems(r(24, 1), r(48, 1)).len(), 1, "24 is not a P-HFR edit rate");
    assert_eq!(phfr_rate_problems(r(48, 1), r(48, 1)).len(), 1, "SampleRate must be doubled");
}
