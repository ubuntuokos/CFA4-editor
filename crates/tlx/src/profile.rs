//! The profiles of RP 2120-3, checked on a label (rules from the informative
//! `tlx-smpte-profiles` schema of `SMPTE/smpte-32nf-tlx`).

use crate::Tlx;

/// An RP 2120-3 profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Profile {
    /// Digital birth certificate: source id, media count and PTP time stamp.
    Dbc,
    /// PTP time stamp sequence: time stamp and source id.
    PtpSeq,
    /// Count sequence: media count and source id.
    CountSeq,
    /// ST 12-1 time code (24, 25, 30, 48, 50, 60 modulus, no sub-frame).
    St12_1,
    /// ST 12-3 time code (72 to 120 moduli, with sub-frame, no flags).
    St12_3,
    /// A source name of printable US-ASCII only.
    UsAscii,
    /// A time stamp and nothing else.
    TimeOnly,
    /// A time stamp with a local offset.
    TimeLoc,
    /// A media count with its rate.
    TimeLike,
    /// Only the six items of TLX version 1 and their known attributes.
    TlxV1,
}

impl Profile {
    pub const ALL: [Profile; 10] = [
        Profile::Dbc,
        Profile::PtpSeq,
        Profile::CountSeq,
        Profile::St12_1,
        Profile::St12_3,
        Profile::UsAscii,
        Profile::TimeOnly,
        Profile::TimeLoc,
        Profile::TimeLike,
        Profile::TlxV1,
    ];

    /// The name used by RP 2120-3.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Dbc => "DBC",
            Profile::PtpSeq => "ptpSEQ",
            Profile::CountSeq => "countSEQ",
            Profile::St12_1 => "ST12-1",
            Profile::St12_3 => "ST12-3",
            Profile::UsAscii => "US-ASCII",
            Profile::TimeOnly => "TimeOnly",
            Profile::TimeLoc => "TimeLoc",
            Profile::TimeLike => "TimeLike",
            Profile::TlxV1 => "TLXv1",
        }
    }

    /// Why `tlx` does not conform to this profile; empty when it does.
    pub fn check(self, tlx: &Tlx) -> Vec<String> {
        let mut v = Vec::new();
        let mut need = |ok: bool, what: &str| {
            if !ok {
                v.push(format!("{}: {what}", self.name()));
            }
        };
        match self {
            Profile::Dbc => {
                need(tlx.unique_source_id.is_some(), "TLXuniqueSourceID is required");
                need(tlx.media_count.is_some(), "TLXmediaCount is required");
                need(tlx.ptp_timestamp.is_some(), "TLXptpTimestamp is required");
            }
            Profile::PtpSeq => {
                need(tlx.ptp_timestamp.is_some(), "TLXptpTimestamp is required");
                need(tlx.unique_source_id.is_some(), "TLXuniqueSourceID is required");
            }
            Profile::CountSeq => {
                need(tlx.media_count.is_some(), "TLXmediaCount is required");
                need(tlx.unique_source_id.is_some(), "TLXuniqueSourceID is required");
            }
            Profile::St12_1 => match &tlx.st12 {
                None => need(false, "TLXst12 is required"),
                Some(s) => {
                    need(s.sub_frame.is_none(), "subFrame is not allowed");
                    need(s.modulus.as_deref().is_none_or(|m| ["24", "25", "30", "48", "50", "60"].contains(&m)), "modulus must be 24, 25, 30, 48, 50 or 60");
                }
            },
            Profile::St12_3 => match &tlx.st12 {
                None => need(false, "TLXst12 is required"),
                Some(s) => {
                    need(
                        s.sub_frame.as_deref().is_some_and(|f| ["00", "04", "08", "0c", "10", "18"].contains(&f)),
                        "subFrame is required: 00, 04, 08, 0c, 10 or 18",
                    );
                    need(
                        s.modulus.as_deref().is_none_or(|m| ["72", "96", "100", "120 (30x4)", "120 (24x5)"].contains(&m)),
                        "modulus must be 72, 96, 100, 120 (30x4) or 120 (24x5)",
                    );
                    need(s.bg_flags.is_none(), "bgFlags is not allowed");
                    need(s.color_frame.is_none(), "colorFrame is not allowed");
                    need(s.field_mark.is_none(), "fieldMark is not allowed");
                }
            },
            Profile::UsAscii => match &tlx.source_name {
                None => need(false, "TLXsourceName is required"),
                Some(n) => need(n.name.bytes().all(|b| (b' '..=b'~').contains(&b)), "name must be printable US-ASCII"),
            },
            Profile::TimeOnly => {
                need(tlx.ptp_timestamp.is_some(), "TLXptpTimestamp is required");
                need(
                    tlx.media_count.is_none()
                        && tlx.media_unit_interval.is_none()
                        && tlx.unique_source_id.is_none()
                        && tlx.source_name.is_none()
                        && tlx.st12.is_none()
                        && tlx.extra.is_empty(),
                    "no other item is allowed",
                );
                need(tlx.ptp_timestamp.as_ref().is_none_or(|p| p.extra.is_empty()), "no other attribute is allowed");
            }
            Profile::TimeLoc => match &tlx.ptp_timestamp {
                None => need(false, "TLXptpTimestamp is required"),
                Some(p) => need(p.local_offset.is_some(), "localOffset is required"),
            },
            Profile::TimeLike => match &tlx.media_count {
                None => need(false, "TLXmediaCount is required"),
                Some(c) => need(c.rate.is_some(), "rate is required"),
            },
            Profile::TlxV1 => {
                need(!tlx.is_empty(), "at least one item is required");
                need(tlx.extra.is_empty(), "no item beyond the six of version 1");
                need(tlx.ptp_timestamp.as_ref().is_none_or(|x| x.extra.is_empty()), "TLXptpTimestamp has an unknown attribute");
                need(tlx.media_count.as_ref().is_none_or(|x| x.extra.is_empty()), "TLXmediaCount has an unknown attribute");
                need(tlx.media_unit_interval.as_ref().is_none_or(|x| x.extra.is_empty()), "TLXmediaUnitInterval has an unknown attribute");
                need(tlx.unique_source_id.as_ref().is_none_or(|x| x.extra.is_empty()), "TLXuniqueSourceID has an unknown attribute");
                need(tlx.source_name.as_ref().is_none_or(|x| x.extra.is_empty()), "TLXsourceName has an unknown attribute");
                need(tlx.st12.as_ref().is_none_or(|x| x.extra.is_empty()), "TLXst12 has an unknown attribute");
            }
        }
        v
    }
}

impl Tlx {
    /// The profiles this label conforms to.
    pub fn conforming_profiles(&self) -> Vec<Profile> {
        Profile::ALL.into_iter().filter(|p| p.check(self).is_empty()).collect()
    }
}
