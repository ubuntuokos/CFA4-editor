//! The MCA Label Controlled Vocabulary of SMPTE ST 377-42:2021 (CFA4-SMPTE-GAP-002 SZ-E E3): the
//! label values the standard itself registers for audio channels, soundfield groups and groups of
//! soundfield groups, as data (the symbol or symbols, the registered symbol and the 16-byte label).
//!
//! The values of ST 428-12 and ST 2067-8, which the standard takes in by normative reference, are
//! not in this table. Reading only: nothing here writes a label, and `mca.rs`, which reads the
//! labels of a file, is untouched. The table is a plain lookup with a consistency check of one
//! label against the kind of sub-descriptor that carries it.
//!
//! Byte 8 of a label is the registry version (`VVh`, ST 377-42 Table 1) and differs between the
//! rows of the standard, so a lookup ignores it.

use crate::mca::McaKind;

/// One registered label of the vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct McaLabel {
    pub kind: McaKind,
    /// The MCA tag symbol value (a constituent of the tag symbol); some labels have two.
    pub symbols: &'static [&'static str],
    /// The registered symbol, `ST37742...`.
    pub registered: &'static str,
    /// The label, 16 bytes.
    pub ul: [u8; 16],
}

/// What the vocabulary says about a label of a sub-descriptor of a given kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelCheck {
    /// Registered in ST 377-42 for this kind of sub-descriptor.
    Known(&'static McaLabel),
    /// Registered in ST 377-42, but as another kind (a soundfield group label on a channel).
    WrongKind(&'static McaLabel),
    /// Not a value of ST 377-42 (it can still be a value of ST 428-12 or ST 2067-8).
    NotInVocabulary,
}

/// The labels of ST 377-42 Tables 3, 5 and 7.
pub const LABELS: &[McaLabel] = &[
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Lh"],
        registered: "ST37742chLeftHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x01, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rh"],
        registered: "ST37742chRightHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x02, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Ch"],
        registered: "ST37742chCenterHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x03, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Lsh"],
        registered: "ST37742chLeftSurroundHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x04, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rsh"],
        registered: "ST37742chRightSurroundHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x05, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Lssh"],
        registered: "ST37742chLeftSideSurroundHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x06, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rssh"],
        registered: "ST37742chRightSideSurroundHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x07, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Lrsh"],
        registered: "ST37742chLeftRearSurroundHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x08, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rrsh"],
        registered: "ST37742chRightRearSurroundHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x09, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Lts"],
        registered: "ST37742chLeftTopSurround",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x0a, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rts"],
        registered: "ST37742chRightTopSurround",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x0b, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Ts"],
        registered: "ST37742chTopSurround",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x0c, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Lw"],
        registered: "ST37742chLeftWide",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x04, 0x01, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rw"],
        registered: "ST37742chRightWide",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x04, 0x02, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Ltfs", "Lts"],
        registered: "ST37742chLeftTopFront",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x04, 0x03, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rtfs", "Rts"],
        registered: "ST37742chRightTopFront",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x04, 0x04, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Ltms", "TpSiL"],
        registered: "ST37742chTopSideLeft",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x04, 0x05, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rtms", "TpSiR"],
        registered: "ST37742chTopSideRight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x04, 0x06, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Ltrs", "Ltb"],
        registered: "ST37742chLeftTopBack",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x04, 0x07, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rtrs", "Rtb"],
        registered: "ST37742chRightTopBack",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x04, 0x08, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["LFE1"],
        registered: "ST37742chLFE1",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x0d, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["LFE2"],
        registered: "ST37742chLFE2",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x0e, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Crh"],
        registered: "ST37742chCenterRearHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x0f, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Cr"],
        registered: "ST37742chCenterRear",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x10, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Lb"],
        registered: "ST37742chLeftBelow",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x11, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Rb"],
        registered: "ST37742chRightBelow",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x12, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["Cb"],
        registered: "ST37742chCenterBelow",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x01, 0x30, 0x01, 0x13, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::Channel,
        symbols: &["ADSSdc"],
        registered: "AudioDescriptionStudioSignalDataChannel",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x01, 0x0d, 0x01, 0x08, 0x01, 0x01, 0x01, 0x01, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["514"],
        registered: "ST37742sg514",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x05, 0x02, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["714"],
        registered: "ST37742sg714",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x05, 0x04, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["914"],
        registered: "ST37742sg914",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x05, 0x06, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["916"],
        registered: "ST37742sg916",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x05, 0x0e, 0x09, 0x01, 0x01, 0x05, 0x07, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["60HT"],
        registered: "ST37742sg60Height",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x01, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["80HT"],
        registered: "ST37742sg80Height",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x02, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["91OH"],
        registered: "ST37742sg91Overhead",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x03, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["91HT"],
        registered: "ST37742sg91Height",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x04, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["101HT"],
        registered: "ST37742sg101Height",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x05, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["111HT"],
        registered: "ST37742sg111Height",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x06, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["131HT"],
        registered: "ST37742sg131Height",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x07, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["151HT"],
        registered: "ST37742sg151Height",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x08, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["120CH"],
        registered: "ST37742sg120CenterHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x09, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["121CH"],
        registered: "ST37742sg121CenterHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x0a, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["60CH"],
        registered: "ST37742sg60CenterHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x0b, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["61CH"],
        registered: "ST37742sg61CenterHeight",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x0c, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["222"],
        registered: "ST37742sg222UHDTV",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x30, 0x01, 0x0d, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["ADSS"],
        registered: "AudioDescriptionStudioSignal",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x01, 0x0d, 0x01, 0x08, 0x01, 0x01, 0x02, 0x01, 0x00],
    },
    McaLabel {
        kind: McaKind::SoundfieldGroup,
        symbols: &["IAB"],
        registered: "IABSoundfield",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x02, 0x21, 0x00, 0x00, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::GroupOfSoundfieldGroups,
        symbols: &["MESP"],
        registered: "ST37742gsgMusicAndEffectsWithOptional",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x03, 0x30, 0x01, 0x01, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::GroupOfSoundfieldGroups,
        symbols: &["DME"],
        registered: "ST37742gsgDME",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x03, 0x30, 0x01, 0x02, 0x00, 0x00],
    },
    McaLabel {
        kind: McaKind::GroupOfSoundfieldGroups,
        symbols: &["NDME"],
        registered: "ST37742gsgNDME",
        ul: [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x03, 0x02, 0x03, 0x30, 0x01, 0x03, 0x00, 0x00],
    },
];

/// The label equal to `ul`, ignoring the registry version byte.
pub fn lookup(ul: &[u8; 16]) -> Option<&'static McaLabel> {
    LABELS.iter().find(|l| same_label(&l.ul, ul))
}

/// The label with this MCA tag symbol constituent (`Lh`, `514`, `DME`...) or registered symbol.
pub fn by_symbol(symbol: &str) -> Option<&'static McaLabel> {
    LABELS.iter().find(|l| l.registered == symbol || l.symbols.contains(&symbol))
}

/// Checks the label of a sub-descriptor of `kind` against the vocabulary.
pub fn check(kind: McaKind, dictionary_id: &[u8; 16]) -> LabelCheck {
    match lookup(dictionary_id) {
        Some(l) if l.kind == kind => LabelCheck::Known(l),
        Some(l) => LabelCheck::WrongKind(l),
        None => LabelCheck::NotInVocabulary,
    }
}

fn same_label(a: &[u8; 16], b: &[u8; 16]) -> bool {
    a.iter().zip(b).enumerate().all(|(i, (x, y))| i == 7 || x == y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_the_rows_of_the_three_tables() {
        let count = |k| LABELS.iter().filter(|l| l.kind == k).count();
        assert_eq!(count(McaKind::Channel), 28);
        assert_eq!(count(McaKind::SoundfieldGroup), 19);
        assert_eq!(count(McaKind::GroupOfSoundfieldGroups), 3);
    }

    #[test]
    fn every_label_looks_up_to_itself_and_is_a_smpte_label() {
        for l in LABELS {
            assert_eq!(lookup(&l.ul), Some(l), "{}", l.registered);
            assert_eq!(&l.ul[..4], &[0x06, 0x0e, 0x2b, 0x34], "{}", l.registered);
            assert!(!l.symbols.is_empty() && !l.registered.is_empty(), "{}", l.registered);
        }
    }

    #[test]
    fn labels_and_symbols_are_unique() {
        for (i, a) in LABELS.iter().enumerate() {
            for b in &LABELS[i + 1..] {
                assert!(!same_label(&a.ul, &b.ul), "{} / {}", a.registered, b.registered);
                assert_ne!(a.registered, b.registered);
            }
        }
    }

    #[test]
    fn the_version_byte_is_ignored() {
        let mut ul = by_symbol("Lh").map(|l| l.ul).unwrap_or_default();
        ul[7] = 0x7f;
        assert_eq!(lookup(&ul).map(|l| l.registered), Some("ST37742chLeftHeight"));
        // any other byte makes it another label
        ul[13] ^= 1;
        assert_ne!(lookup(&ul).map(|l| l.registered), Some("ST37742chLeftHeight"));
    }

    #[test]
    fn symbols_find_the_row_and_the_alternative_symbols_too() {
        assert_eq!(by_symbol("514").map(|l| l.kind), Some(McaKind::SoundfieldGroup));
        assert_eq!(by_symbol("DME").map(|l| l.kind), Some(McaKind::GroupOfSoundfieldGroups));
        assert_eq!(by_symbol("Ltms").map(|l| l.registered), by_symbol("TpSiL").map(|l| l.registered));
        assert_eq!(by_symbol("ST37742chLFE1").map(|l| l.symbols), Some(&["LFE1"][..]));
        assert_eq!(by_symbol("nope"), None);
        assert_eq!(by_symbol(""), None);
    }

    #[test]
    fn a_label_is_checked_against_the_kind_that_carries_it() {
        let lfe = by_symbol("LFE1").map(|l| l.ul).unwrap_or_default();
        assert!(matches!(check(McaKind::Channel, &lfe), LabelCheck::Known(_)));
        assert!(matches!(check(McaKind::SoundfieldGroup, &lfe), LabelCheck::WrongKind(l) if l.kind == McaKind::Channel));
        assert_eq!(check(McaKind::Channel, &[0u8; 16]), LabelCheck::NotInVocabulary);
        assert_eq!(check(McaKind::GroupOfSoundfieldGroups, &[0xffu8; 16]), LabelCheck::NotInVocabulary);
    }

    #[test]
    fn the_scope_byte_and_the_facet_agree_for_the_standards_own_rows() {
        // Table 1: byte 11 is the essence facet (01 channel, 02 soundfield, 03 group) for the
        // 0d-version rows that carry the 30h scope designator in byte 12
        for l in LABELS.iter().filter(|l| l.ul[11] == 0x30 && l.ul[7] == 0x0d) {
            let facet = match l.kind {
                McaKind::Channel => 0x01,
                McaKind::SoundfieldGroup => 0x02,
                McaKind::GroupOfSoundfieldGroups => 0x03,
            };
            assert_eq!(l.ul[10], facet, "{}", l.registered);
        }
    }
}
