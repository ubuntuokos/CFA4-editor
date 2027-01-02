//! The rule catalogue. Ids are stable: a rule's meaning never changes under the same id; a changed
//! rule gets a new id and the profiles move to it in a new profile version.

use serde::Serialize;

/// One rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rule {
    pub id: &'static str,
    pub title: &'static str,
    /// The work package of the plan that implements it natively (`DCP-05`, …).
    pub task: &'static str,
}

const fn r(id: &'static str, title: &'static str, task: &'static str) -> Rule {
    Rule { id, title, task }
}

pub const AM_PRESENT: &str = "DCP.AM.001";
pub const AM_DOCUMENT: &str = "DCP.AM.002";
pub const AM_UNIQUE_IDS: &str = "DCP.AM.003";
pub const AM_PATH_SAFE: &str = "DCP.AM.004";
pub const AM_FILE_EXISTS: &str = "DCP.AM.005";
pub const AM_HAS_PKL: &str = "DCP.AM.006";
pub const AM_UNLISTED: &str = "DCP.AM.007";
pub const PKL_DOCUMENT: &str = "DCP.PKL.001";
pub const PKL_IN_ASSETMAP: &str = "DCP.PKL.002";
pub const PKL_SIZE: &str = "DCP.PKL.003";
pub const PKL_HASH: &str = "DCP.PKL.004";
pub const CPL_DOCUMENT: &str = "DCP.CPL.001";
pub const CPL_IN_PKL: &str = "DCP.CPL.002";
pub const CPL_ASSETS_IN_PKL: &str = "DCP.CPL.003";
pub const CPL_DURATIONS: &str = "DCP.CPL.004";
pub const CPL_REEL_SYNC: &str = "DCP.CPL.005";
pub const STD_CONSISTENT: &str = "DCP.STD.001";
pub const MXF_TRACK_FILES: &str = "DCP.MXF.001";
pub const J2K_CODESTREAM: &str = "DCP.J2K.001";
pub const PIC_FORMAT: &str = "DCP.PIC.001";
pub const AUD_PCM: &str = "DCP.AUD.001";
pub const AUD_LOUDNESS: &str = "DCP.AUD.002";
pub const IAB_TRACK: &str = "DCP.IAB.001";
pub const AUX_DATA: &str = "DCP.AUX.001";
pub const SUB_DOCUMENTS: &str = "DCP.SUB.001";
pub const NAME_ISDCF: &str = "DCP.NAME.001";
pub const LANG_SYNTAX: &str = "DCP.LANG.001";
pub const SIG_SIGNATURE: &str = "DCP.SIG.001";
pub const SIG_CERTIFICATES: &str = "DCP.SIG.002";
pub const MARK_MARKERS: &str = "DCP.MARK.001";
/// SMPTE RDD 52:2020 (the Bv2.1 DCP profile) rules, in the `rdd52-bv2.1` profile only.
pub const RDD52_PICTURE: &str = "DCP.RDD52.001";
pub const RDD52_TLM: &str = "DCP.RDD52.002";
pub const RDD52_SOUND: &str = "DCP.RDD52.003";
pub const RDD52_COMPOSITION: &str = "DCP.RDD52.004";
pub const RDD52_PACKING_LIST: &str = "DCP.RDD52.005";
pub const RDD52_ENCRYPTION: &str = "DCP.RDD52.006";
pub const RDD52_METADATA: &str = "DCP.RDD52.007";
pub const RDD52_MIC: &str = "DCP.RDD52.008";
pub const RDD52_TRACKS: &str = "DCP.RDD52.009";
pub const RDD52_TIMED_TEXT: &str = "DCP.RDD52.010";
pub const RDD52_MCA: &str = "DCP.RDD52.011";
pub const DELIVERY_INTEROP_SUBTITLES: &str = "DCP.DELIV.001";
pub const RDD52_METADATA_FIELDS: &str = "DCP.RDD52.012";
pub const PLAY_DECODE: &str = "DCP.PLAY.001";
pub const SLV_CARRIAGE: &str = "DCP.SLV.001";
pub const HDR_SIGNAL: &str = "DCP.HDR.001";
pub const HDR_LIMITS: &str = "DCP.HDR.002";
pub const HDR_PHFR: &str = "DCP.HDR.003";
pub const RDD52_AREAS: &str = "DCP.RDD52.013";
pub const KDM_DOCUMENT: &str = "DCP.KDM.001";
pub const KDM_SIGNATURE: &str = "DCP.KDM.002";
pub const KDM_WINDOW: &str = "DCP.KDM.003";
pub const KDM_COMPOSITION: &str = "DCP.KDM.004";
pub const KDM_KEYS: &str = "DCP.KDM.005";
pub const KDM_RECIPIENT: &str = "DCP.KDM.006";
pub const KDM_UNUSED_KEYS: &str = "DCP.KDM.007";
/// A message of a reference engine (dcp_inspect) that no catalogue rule covers. It is in no
/// profile; a backend that reports it as `Fail` fails the package.
pub const REF_ENGINE: &str = "DCP.REF.001";

pub const RULES: &[Rule] = &[
    r(AM_PRESENT, "The package has one readable asset map (ASSETMAP.xml or ASSETMAP)", "DCP-03"),
    r(AM_DOCUMENT, "The asset map is well-formed and complete", "DCP-03"),
    r(AM_UNIQUE_IDS, "Asset map ids are unique", "DCP-05"),
    r(AM_PATH_SAFE, "Every chunk path is relative and stays inside the package", "DCP-03"),
    r(AM_FILE_EXISTS, "Every chunk file exists and is a regular file", "DCP-03"),
    r(AM_HAS_PKL, "The asset map declares at least one packing list", "DCP-05"),
    r(AM_UNLISTED, "Every packing list and composition playlist in the package folder is in the asset map", "DCP-22b"),
    r(PKL_DOCUMENT, "Every packing list is well-formed and complete", "DCP-03"),
    r(PKL_IN_ASSETMAP, "Every packing list asset is in the asset map", "DCP-05"),
    r(PKL_SIZE, "Every file has the size its packing list declares", "DCP-05"),
    r(PKL_HASH, "Every file has the SHA-1 its packing list declares", "DCP-05"),
    r(CPL_DOCUMENT, "Every composition playlist is well-formed and complete", "DCP-03"),
    r(CPL_IN_PKL, "Every composition playlist is in a packing list", "DCP-05"),
    r(CPL_ASSETS_IN_PKL, "Every reel asset is in a packing list (or the package is a VF)", "DCP-05"),
    r(CPL_DURATIONS, "EntryPoint + Duration fit in IntrinsicDuration", "DCP-05"),
    r(CPL_REEL_SYNC, "The assets of a reel have the same duration and edit rate", "DCP-05"),
    r(STD_CONSISTENT, "Every document is of the profile's standard (SMPTE or Interop)", "DCP-03"),
    r(MXF_TRACK_FILES, "Track files are valid MXF of the declared kind", "DCP-06"),
    r(J2K_CODESTREAM, "Picture codestreams follow the DCI JPEG 2000 profiles", "DCP-06"),
    r(PIC_FORMAT, "Picture size, aspect ratio and frame rate are of a cinema format", "DCP-06"),
    r(AUD_PCM, "Sound track files are 24-bit 48/96 kHz PCM with a valid channel layout", "DCP-07"),
    r(AUD_LOUDNESS, "Loudness and peaks are measured and within the profile", "DCP-07"),
    r(IAB_TRACK, "Immersive audio track files are valid IAB", "DCP-07"),
    r(
        AUX_DATA,
        "Auxiliary data track files (ST 429-14) are MXF files of the reel asset's rate and length; unknown data types are reported, not failed",
        "DCP-07",
    ),
    r(SUB_DOCUMENTS, "Subtitle and caption documents and their fonts are valid", "DCP-08"),
    r(NAME_ISDCF, "The content title follows the ISDCF naming convention", "DCP-09"),
    r(LANG_SYNTAX, "Every Language value is a well-formed language tag (RFC 5646)", "DCP-29"),
    r(SIG_SIGNATURE, "Signatures of CPL and PKL verify", "DCP-10"),
    r(SIG_CERTIFICATES, "The signer certificate chain is valid", "DCP-10"),
    r(MARK_MARKERS, "Composition markers are present and in range", "DCP-05"),
    r(RDD52_PICTURE, "Picture size, frame rate and 2D/3D are one of the RDD 52 Table 1 formats (no Full container)", "ISDCF-01"),
    r(RDD52_TLM, "Every picture frame has a TLM marker (RDD 52 section 10.2)", "ISDCF-01"),
    r(RDD52_SOUND, "Sound track files are sampled at 48 kHz (RDD 52 section 10.3)", "ISDCF-01"),
    r(
        RDD52_COMPOSITION,
        "The composition follows RDD 52 sections 8.1 to 8.5 and 8.7 (annotation, timed text entry point, hashes, markers, signature)",
        "ISDCF-01",
    ),
    r(RDD52_PACKING_LIST, "The packing list follows RDD 52 section 9 (annotation, signature)", "ISDCF-01"),
    r(RDD52_ENCRYPTION, "When any track file of a composition is encrypted, all are (RDD 52 section 10.1)", "ISDCF-01"),
    r(RDD52_METADATA, "The composition has a CompositionMetadataAsset (RDD 52 section 8.6.1)", "ISDCF-01"),
    r(RDD52_MIC, "Encrypted track files carry the HMAC-SHA1 message integrity code (RDD 52 section 10.1)", "ISDCF-01"),
    r(
        RDD52_TRACKS,
        "The composition has no MainCaption or ClosedSubtitle; subtitle and closed caption tracks are on every reel alike (RDD 52 section 8.3)",
        "ISDCF-02",
    ),
    r(
        RDD52_TIMED_TEXT,
        "Timed text follows RDD 52 sections 7.2 and 10.4 and, for closed captions, ISDCF Doc 9 (language, start time, spot lengths, no images, fades or overlaps)",
        "ISDCF-03",
    ),
    r(
        RDD52_METADATA_FIELDS,
        "The CompositionMetadataAsset names the DCP Constraints Profile SMPTE-RDD-52:2020-Bv2.1 and gives a valid MainSoundConfiguration (RDD 52 section 8.6, ST 429-16)",
        "ISDCF-04",
    ),
    r(
        PLAY_DECODE,
        "Every frame of every unencrypted picture track file decodes completely, to the size of the picture descriptor and three 12-bit components (playout check, ISDCF-12)",
        "ISDCF-12",
    ),
    r(
        SLV_CARRIAGE,
        "Sign language video is on channel 15 with the SLVS label, a valid block header and the Sign Language Video metadata of the composition (RDD 52 section 10.3.3 and Annex A, ISDCF Doc 13)",
        "ISDCF-10",
    ),
    r(HDR_SIGNAL, "An HDR picture track file and its composition signal HDR the same way (DCI HDR Addendum 1.2.2 section 7.2)", "ISDCF-11"),
    r(HDR_LIMITS, "An HDR picture keeps the edit rates, size and codestream sizes of the DCI HDR Addendum 1.2.2 (tables 2, 3 and 5)", "ISDCF-11"),
    r(HDR_PHFR, "A P-HFR picture track file (ISDCF 2012) is recognised and its rates are checked; it is not written", "ISDCF-11"),
    r(
        RDD52_AREAS,
        "The CompositionMetadataAsset gives the stored and active picture area of the picture track file, and exactly one MCASubDescriptors element (RDD 52 section 8.6, ST 429-16)",
        "ISDCF-04",
    ),
    r(
        DELIVERY_INTEROP_SUBTITLES,
        "An encrypted Interop composition has its subtitles in the clear, because Interop subtitles cannot be encrypted (ISDCF Doc 14)",
        "ISDCF-07",
    ),
    r(
        RDD52_MCA,
        "Sound track files have Channel Configuration 4, MCA labels without group-of-soundfield-groups, no label on channels 9, 10 and 16, and the same layout in every reel (RDD 52 section 10.3)",
        "ISDCF-05",
    ),
    r(KDM_DOCUMENT, "The KDM is well-formed and names a composition, a validity window and keys (ST 430-1 section 6.3)", "DCP-32"),
    r(KDM_SIGNATURE, "The KDM signature verifies and covers both authenticated parts (ST 430-1 section 8, ST 430-3)", "DCP-32"),
    r(KDM_WINDOW, "The KDM validity window contains the time of the check (ST 430-1 sections 6.3.7 and 6.3.8)", "DCP-32"),
    r(KDM_COMPOSITION, "The KDM is for a composition of the package (ST 430-1 section 6.3.3)", "DCP-32"),
    r(KDM_KEYS, "The KDM has a key for every encrypted track file of its composition (ST 430-1 section 6.3.9)", "DCP-32"),
    r(KDM_RECIPIENT, "The KDM recipient is the given target certificate (ST 430-1 section 6.3.2)", "DCP-32"),
    r(KDM_UNUSED_KEYS, "The KDM has no key its composition does not use (ST 430-1 section 6.3.9)", "DCP-32"),
    r(REF_ENGINE, "Reference engine messages outside the catalogue rules", "DCP-04"),
];

pub fn find(id: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.id == id)
}
