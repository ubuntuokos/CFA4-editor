//! Hand-built files exercising features FFmpeg does not write: unknown-size Segment/Clusters,
//! header stripping, BlockGroups, Colour + mastering metadata, Chapters, Tags, Attachments, CRC-32.

use crate::codec::Codec;
use crate::demux::MAX_TRACKS;
use crate::ebml::{self, write_id, write_unknown_size};
use crate::ids::*;
use crate::mux::{el, el_float, el_str, el_uint};
use crate::track::ContentEncoding;
use crate::{ByteSource, Demuxer, Error, OpenOptions, Packet, open_with};

fn block(track: u8, rel: i16, flags: u8, data: &[u8]) -> Vec<u8> {
    let mut b = vec![0x80 | track];
    b.extend_from_slice(&rel.to_be_bytes());
    b.push(flags);
    b.extend_from_slice(data);
    b
}

fn synthetic() -> Vec<u8> {
    let mut f = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el_uint(&mut h, DOC_TYPE_VERSION, 4);
    el(&mut f, EBML, &h);
    write_id(&mut f, SEGMENT);
    write_unknown_size(&mut f, 8);
    // Info with a correct CRC-32 and a Void
    let mut info = Vec::new();
    el_uint(&mut info, TIMESTAMP_SCALE, 1_000_000);
    el_str(&mut info, TITLE, "Synthetic");
    el(&mut info, VOID, &[0; 3]);
    let mut crc_info = Vec::new();
    el(&mut crc_info, CRC32, &ebml::crc32(&info).to_le_bytes());
    crc_info.extend_from_slice(&info);
    el(&mut f, INFO, &crc_info);
    // Tracks
    let mut v = Vec::new();
    el_uint(&mut v, TRACK_NUMBER, 1);
    el_uint(&mut v, TRACK_UID, 11);
    el_uint(&mut v, TRACK_TYPE, 1);
    el_str(&mut v, CODEC_ID, "V_MPEG4/ISO/AVC");
    el(&mut v, CODEC_PRIVATE, &[1, 0x64, 0, 0x1F]);
    el_uint(&mut v, DEFAULT_DURATION, 40_000_000);
    let mut mm = Vec::new();
    for (id, val) in [(PRIMARY_R_X, 0.708), (PRIMARY_R_Y, 0.292), (PRIMARY_G_X, 0.17), (PRIMARY_G_Y, 0.797), (PRIMARY_B_X, 0.131), (PRIMARY_B_Y, 0.046)] {
        el_float(&mut mm, id, val);
    }
    el_float(&mut mm, WHITE_POINT_X, 0.3127);
    el_float(&mut mm, WHITE_POINT_Y, 0.329);
    el_float(&mut mm, LUMINANCE_MAX, 1000.0);
    el_float(&mut mm, LUMINANCE_MIN, 0.0001);
    let mut col = Vec::new();
    el_uint(&mut col, MATRIX_COEFFICIENTS, 9);
    el_uint(&mut col, RANGE, 2);
    el_uint(&mut col, TRANSFER_CHARACTERISTICS, 16);
    el_uint(&mut col, PRIMARIES, 9);
    el_uint(&mut col, MAX_CLL, 1000);
    el_uint(&mut col, MAX_FALL, 400);
    el(&mut col, MASTERING_METADATA, &mm);
    let mut vid = Vec::new();
    el_uint(&mut vid, PIXEL_WIDTH, 1440);
    el_uint(&mut vid, PIXEL_HEIGHT, 1080);
    el_uint(&mut vid, DISPLAY_WIDTH, 1920);
    el_uint(&mut vid, DISPLAY_HEIGHT, 1080);
    el(&mut vid, COLOUR, &col);
    // rectangular, a quarter turn clockwise (portrait phone video)
    let mut proj = Vec::new();
    el_uint(&mut proj, PROJECTION_TYPE, 0);
    el_float(&mut proj, PROJECTION_POSE_ROLL, -90.0);
    el(&mut vid, PROJECTION, &proj);
    el(&mut v, VIDEO, &vid);
    // header stripping: every frame starts with 00 00 00 01
    let mut comp = Vec::new();
    el_uint(&mut comp, CONTENT_COMP_ALGO, 3);
    el(&mut comp, CONTENT_COMP_SETTINGS, &[0, 0, 0, 1]);
    let mut enc = Vec::new();
    el(&mut enc, CONTENT_COMPRESSION, &comp);
    let mut encs = Vec::new();
    el(&mut encs, CONTENT_ENCODING, &enc);
    el(&mut v, CONTENT_ENCODINGS, &encs);
    let mut a = Vec::new();
    el_uint(&mut a, TRACK_NUMBER, 2);
    el_uint(&mut a, TRACK_TYPE, 2);
    el_str(&mut a, CODEC_ID, "A_AAC/MPEG4/LC/SBR");
    el_str(&mut a, LANGUAGE, "ger");
    let mut au = Vec::new();
    el_float(&mut au, SAMPLING_FREQUENCY, 24000.0);
    el_float(&mut au, OUTPUT_SAMPLING_FREQUENCY, 48000.0);
    el_uint(&mut au, CHANNELS, 2);
    el(&mut a, AUDIO, &au);
    let mut tr = Vec::new();
    el(&mut tr, TRACK_ENTRY, &v);
    el(&mut tr, TRACK_ENTRY, &a);
    el(&mut f, TRACKS, &tr);
    // Chapters
    let mut disp = Vec::new();
    el_str(&mut disp, CHAP_STRING, "Intro");
    let mut atom = Vec::new();
    el_uint(&mut atom, CHAPTER_UID, 5);
    el_uint(&mut atom, CHAPTER_TIME_START, 0);
    el_uint(&mut atom, CHAPTER_TIME_END, 40_000_000);
    el(&mut atom, CHAPTER_DISPLAY, &disp);
    let mut ed = Vec::new();
    el(&mut ed, CHAPTER_ATOM, &atom);
    let mut ch = Vec::new();
    el(&mut ch, EDITION_ENTRY, &ed);
    el(&mut f, CHAPTERS, &ch);
    // Attachments
    let mut af = Vec::new();
    el_str(&mut af, FILE_NAME, "font.ttf");
    el_str(&mut af, FILE_MEDIA_TYPE, "font/ttf");
    el_uint(&mut af, FILE_UID, 77);
    el(&mut af, FILE_DATA, &[9; 100]);
    let mut att = Vec::new();
    el(&mut att, ATTACHED_FILE, &af);
    el(&mut f, ATTACHMENTS, &att);
    // Cluster 1 (unknown size): keyframe SimpleBlock, BlockGroup with ReferenceBlock + duration
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 1);
    el_uint(&mut f, TIMESTAMP, 1000);
    el(&mut f, SIMPLE_BLOCK, &block(1, 0, 0x80, &[0x65, 1, 2]));
    el(&mut f, SIMPLE_BLOCK, &block(2, 5, 0x80, &[0xAA; 10]));
    let mut g = Vec::new();
    el(&mut g, BLOCK, &block(1, 40, 0, &[0x41, 3]));
    el(&mut g, REFERENCE_BLOCK, &[0xD8]);
    el_uint(&mut g, BLOCK_DURATION, 80);
    el(&mut f, BLOCK_GROUP, &g);
    el(&mut f, SIMPLE_BLOCK, &block(9, 0, 0x80, &[1])); // unknown track: ignored
    // Cluster 2 (unknown size), ended by Tags
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 8);
    el_uint(&mut f, TIMESTAMP, 1120);
    el(&mut f, SIMPLE_BLOCK, &block(1, 0, 0x80, &[0x65, 4]));
    let mut st = Vec::new();
    el_str(&mut st, TAG_NAME, "ARTIST");
    el_str(&mut st, TAG_STRING, "Nobody");
    let mut tg = Vec::new();
    let mut tgt = Vec::new();
    el_uint(&mut tgt, TAG_TRACK_UID, 11);
    el(&mut tg, TARGETS, &tgt);
    el(&mut tg, SIMPLE_TAG, &st);
    let mut tags = Vec::new();
    el(&mut tags, TAG, &tg);
    el(&mut f, TAGS, &tags);
    f
}

#[test]
fn synthetic_file() {
    let bytes = synthetic();
    let f = open_with(&bytes[..], &OpenOptions { index: true, verify_crc: true }).unwrap();
    assert!(f.live);
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    assert_eq!((f.crc_checked, f.crc_errors.len()), (1, 0));
    assert_eq!(f.info.title.as_deref(), Some("Synthetic"));
    let v = &f.tracks[0];
    assert!(matches!(&v.codec, Codec::Avc { avcc } if avcc[1] == 0x64));
    let vi = v.video.as_ref().unwrap();
    assert_eq!(vi.pixel_aspect(), (4, 3));
    assert_eq!(vi.projection.as_ref().map(|p| p.roll), Some(-90.0));
    assert_eq!(vi.display_rotation(), Some(1));
    let c = vi.colour.as_ref().unwrap();
    assert!(c.full_range());
    assert_eq!((c.matrix_coefficients, c.transfer_characteristics, c.primaries, c.max_cll, c.max_fall), (Some(9), Some(16), Some(9), Some(1000), Some(400)));
    let m = c.mastering.as_ref().unwrap();
    assert_eq!(m.primaries[1], (0.17, 0.797));
    assert_eq!(m.white_point, (0.3127, 0.329));
    assert_eq!((m.luminance_max, m.luminance_min), (1000.0, 0.0001));
    assert_eq!(v.encodings, vec![ContentEncoding::HeaderStripping { bytes: vec![0, 0, 0, 1], scope: 1 }]);
    // legacy AAC ID: ASC synthesised with explicit SBR signalling (LC, 24 kHz, stereo → 48 kHz)
    assert_eq!(f.tracks[1].codec, Codec::Aac { asc: vec![0x13, 0x10, 0x56, 0xE5, 0x98] });
    assert_eq!(f.tracks[1].language, "ger");
    assert_eq!(f.chapters[0].chapters[0].title(), Some("Intro"));
    assert_eq!(f.chapters[0].chapters[0].end_ns, Some(40_000_000));
    assert_eq!(f.attachments.len(), 1);
    let at = &f.attachments[0];
    assert_eq!((at.name.as_str(), at.media_type.as_str(), at.uid), ("font.ttf", "font/ttf", 77));
    assert_eq!(&bytes[at.data_offset as usize..][..100], &[9; 100]);
    assert_eq!(f.tags[0].targets.track_uids, vec![11]);
    assert_eq!(f.tags[0].simple[0].string.as_deref(), Some("Nobody"));
    assert_eq!(f.clusters.len(), 2);
    assert_eq!(v.samples.len(), 3);
    assert_eq!(v.keyframes(), &[0, 2]);

    let d = Demuxer::from_slice(&bytes).unwrap();
    let p: Vec<Packet> = d.map(|p| p.unwrap()).collect();
    assert_eq!(p.len(), 4);
    assert_eq!((p[0].track, p[0].pts, p[0].keyframe, p[0].duration), (0, 1000, true, 40));
    assert_eq!(p[0].data, [0, 0, 0, 1, 0x65, 1, 2]);
    assert_eq!((p[1].track, p[1].pts, p[1].data.len()), (1, 1005, 10));
    assert_eq!((p[2].pts, p[2].keyframe, p[2].duration), (1040, false, 80));
    assert_eq!(p[2].data, [0, 0, 0, 1, 0x41, 3]);
    assert_eq!((p[3].pts, p[3].pts_ns), (1120, 1_120_000_000));
    assert_eq!(f.read_sample(&bytes[..], 0, 1).unwrap(), p[2].data);

    // CRC mismatch is reported, not fatal
    let mut bad = bytes.clone();
    let title = bad.windows(9).position(|w| w == b"Synthetic").unwrap();
    bad[title] = b's';
    let f = open_with(&bad[..], &OpenOptions { index: true, verify_crc: true }).unwrap();
    assert_eq!(f.crc_errors.len(), 1);

    // seeking without index or cues builds the index
    let mut d = Demuxer::with_options(&bytes[..], OpenOptions { index: false, verify_crc: false }).unwrap();
    assert_eq!(d.file().tracks.len(), 2);
    assert_eq!(d.seek(0, 1_100_000_000).unwrap().pts, 1000);
    assert_eq!(d.seek(0, 1_130_000_000).unwrap().pts, 1120);
    assert_eq!(d.next_packet().unwrap().unwrap().pts, 1120);
    assert!(d.file().indexed);
}

/// A byte source that remembers the largest single read it was asked for.
struct Spy<'a> {
    data: &'a [u8],
    largest: std::rc::Rc<std::cell::Cell<usize>>,
}

impl crate::ByteSource for Spy<'_> {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        self.largest.set(self.largest.get().max(buf.len()));
        crate::ByteSource::read_at(self.data, offset, buf)
    }
}

/// Indexing reads only the lace header of a laced block, so a big laced block (a skipped track's,
/// for example) is not held in memory while the file is opened (it was read whole before).
#[test]
fn opening_a_file_does_not_read_a_laced_block_whole() {
    const LACED: usize = 8 << 20;
    let mut f = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el_uint(&mut h, DOC_TYPE_VERSION, 4);
    el(&mut f, EBML, &h);
    write_id(&mut f, SEGMENT);
    write_unknown_size(&mut f, 8);
    let mut a = Vec::new();
    el_uint(&mut a, TRACK_NUMBER, 1);
    el_uint(&mut a, TRACK_UID, 1);
    el_uint(&mut a, TRACK_TYPE, 2);
    el_str(&mut a, CODEC_ID, "A_PCM/INT/LIT");
    let mut au = Vec::new();
    el_float(&mut au, SAMPLING_FREQUENCY, 48000.0);
    el_uint(&mut au, CHANNELS, 1);
    el(&mut a, AUDIO, &au);
    let mut tr = Vec::new();
    el(&mut tr, TRACK_ENTRY, &a);
    el(&mut f, TRACKS, &tr);
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 8);
    el_uint(&mut f, TIMESTAMP, 0);
    // fixed-size lacing (flag bits 0x04), 2 frames: the count byte is 1, then 2 * 4 MiB
    let mut body = vec![1u8];
    body.resize(1 + LACED, 0);
    el(&mut f, SIMPLE_BLOCK, &block(1, 0, 0x84, &body));
    let largest = std::rc::Rc::new(std::cell::Cell::new(0));
    let file = crate::open(Spy { data: &f, largest: largest.clone() }).unwrap();
    // the 1 MiB lace-header cap plus the read windows; the whole 8 MiB block would be far past it
    assert!(largest.get() <= 2 << 20, "one read of {} bytes", largest.get());
    let t = &file.tracks[0];
    assert_eq!(t.samples.len(), 2, "both laced frames are indexed");
    assert_eq!(t.samples[0].size as usize, LACED / 2);
    assert_eq!(t.samples[1].size as usize, LACED / 2);
}

/// A block of a known track whose lacing cannot be read is reported as a parser warning, not
/// dropped without a trace (a strict copy refuses a file with warnings).
#[test]
fn a_block_with_damaged_lacing_is_reported_not_silently_dropped() {
    let mut f = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el_uint(&mut h, DOC_TYPE_VERSION, 4);
    el(&mut f, EBML, &h);
    write_id(&mut f, SEGMENT);
    write_unknown_size(&mut f, 8);
    let mut a = Vec::new();
    el_uint(&mut a, TRACK_NUMBER, 1);
    el_uint(&mut a, TRACK_UID, 1);
    el_uint(&mut a, TRACK_TYPE, 2);
    el_str(&mut a, CODEC_ID, "A_PCM/INT/LIT");
    let mut au = Vec::new();
    el_float(&mut au, SAMPLING_FREQUENCY, 48000.0);
    el_uint(&mut au, CHANNELS, 1);
    el(&mut a, AUDIO, &au);
    let mut tr = Vec::new();
    el(&mut tr, TRACK_ENTRY, &a);
    el(&mut f, TRACKS, &tr);
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 8);
    el_uint(&mut f, TIMESTAMP, 0);
    el(&mut f, SIMPLE_BLOCK, &block(1, 0, 0x80, &[1, 2, 3])); // a good block
    // Xiph lacing (flag bits 0x02), 3 frames; the first two sizes claim 200 + 200 bytes of a 5-byte block
    el(&mut f, SIMPLE_BLOCK, &block(1, 10, 0x82, &[2, 200, 200, 7, 7]));
    let file = crate::open(f).unwrap();
    assert_eq!(file.tracks[0].samples.len(), 1, "only the good block is indexed");
    assert!(file.warnings.iter().any(|w| w.contains("damaged lacing")), "{:?}", file.warnings);
}

/// A file of this size is mostly zeros: only the first bytes are real.
struct Sparse {
    head: Vec<u8>,
    total: u64,
}

impl crate::ByteSource for Sparse {
    fn len(&self) -> u64 {
        self.total
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        for (i, b) in buf.iter_mut().enumerate() {
            *b = self.head.get((offset as usize).saturating_add(i)).copied().unwrap_or(0);
        }
        Ok(())
    }
}

/// A frame over 4 GiB cannot be indexed (sizes are `u32`): it is reported, not stored truncated
/// (it used to wrap to 3 bytes and pass the size cap).
#[test]
fn a_frame_over_4_gib_is_reported_not_truncated() {
    let mut f = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el_uint(&mut h, DOC_TYPE_VERSION, 4);
    el(&mut f, EBML, &h);
    write_id(&mut f, SEGMENT);
    write_unknown_size(&mut f, 8);
    let mut a = Vec::new();
    el_uint(&mut a, TRACK_NUMBER, 1);
    el_uint(&mut a, TRACK_UID, 1);
    el_uint(&mut a, TRACK_TYPE, 2);
    el_str(&mut a, CODEC_ID, "A_PCM/INT/LIT");
    let mut au = Vec::new();
    el_float(&mut au, SAMPLING_FREQUENCY, 48000.0);
    el_uint(&mut au, CHANNELS, 1);
    el(&mut a, AUDIO, &au);
    let mut tr = Vec::new();
    el(&mut tr, TRACK_ENTRY, &a);
    el(&mut f, TRACKS, &tr);
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 8);
    el_uint(&mut f, TIMESTAMP, 0);
    let frame = (1u64 << 32) + 3;
    write_id(&mut f, SIMPLE_BLOCK);
    crate::ebml::write_size(&mut f, 4 + frame, 8);
    f.extend_from_slice(&block(1, 0, 0x80, &[]));
    let total = f.len() as u64 + frame;
    let file = crate::open(Sparse { head: f, total }).unwrap();
    assert!(file.tracks[0].samples.is_empty(), "no truncated frame is indexed");
    assert!(file.warnings.iter().any(|w| w.contains("4 GiB")), "{:?}", file.warnings);
}

/// The writer carries a video track's `Colour` (range, primaries, HDR light levels and mastering
/// display) so a copy of a real encoder's file keeps it; it reads back equal.
#[test]
fn a_written_colour_element_reads_back_equal() {
    use crate::{Colour, MasteringMetadata, MkvWriter, MuxOptions, TrackKind, TrackSpec};
    let colour = Colour {
        matrix_coefficients: Some(9),
        bits_per_channel: Some(10),
        chroma_subsampling_horz: Some(1),
        chroma_subsampling_vert: Some(1),
        range: Some(1),
        transfer_characteristics: Some(16),
        primaries: Some(9),
        max_cll: Some(1000),
        max_fall: Some(400),
        mastering: Some(MasteringMetadata {
            primaries: [(0.708, 0.292), (0.17, 0.797), (0.131, 0.046)],
            white_point: (0.3127, 0.329),
            luminance_max: 1000.0,
            luminance_min: 0.005,
        }),
        ..Default::default()
    };
    let mut spec = TrackSpec::new(TrackKind::Video, "V_AV1");
    spec.video_size = Some((64, 48));
    spec.colour = Some(colour.clone());
    let mut w = MkvWriter::new(std::io::Cursor::new(Vec::new()), vec![spec], MuxOptions::default()).unwrap();
    w.write_frame(0, 0, true, &[1, 2, 3], None).unwrap();
    let out = w.finish().unwrap().into_inner();
    let file = crate::open(&out[..]).unwrap();
    assert_eq!(file.tracks[0].video.as_ref().and_then(|v| v.colour.clone()), Some(colour));
}

/// A `Colour` the parser could only read in part is flagged, so a lossless copy can refuse it
/// instead of writing the readable part as if it were all of it.
#[test]
fn a_colour_element_that_is_read_in_part_is_flagged() {
    use crate::element_ids::{
        LUMINANCE_MAX, LUMINANCE_MIN, MASTERING_METADATA, PRIMARY_B_X, PRIMARY_B_Y, PRIMARY_G_X, PRIMARY_G_Y, PRIMARY_R_X, PRIMARY_R_Y, RANGE, WHITE_POINT_X,
        WHITE_POINT_Y,
    };
    // a damaged child header after a good Range
    let c = crate::meta::parse_colour(&[0x55, 0xB9, 0x81, 0x01, 0x00]);
    assert_eq!(c.range, Some(1));
    assert!(c.lossy, "the damaged tail is reported");
    // a whole, readable Colour is not flagged
    let mut ok = Vec::new();
    el_uint(&mut ok, RANGE, 1);
    assert!(!crate::meta::parse_colour(&ok).lossy);
    // mastering metadata with one field only: the other nine would read as 0.0
    let mut m = Vec::new();
    el_float(&mut m, LUMINANCE_MAX, 1000.0);
    let mut partial = Vec::new();
    el(&mut partial, MASTERING_METADATA, &m);
    assert!(crate::meta::parse_colour(&partial).lossy);
    // ten children, but one field ten times: still nine missing, so not exact
    let mut rep = Vec::new();
    for _ in 0..10 {
        el_float(&mut rep, LUMINANCE_MAX, 1000.0);
    }
    let mut repeated = Vec::new();
    el(&mut repeated, MASTERING_METADATA, &rep);
    assert!(crate::meta::parse_colour(&repeated).lossy);
    // a Range that promises two bytes and holds one was cut short
    assert!(crate::meta::parse_colour(&[0x55, 0xB9, 0x82, 0x01]).lossy);
    // all ten mastering fields present, but each a one byte "float": every value would read 0.0
    let mut bad = Vec::new();
    for id in [PRIMARY_R_X, PRIMARY_R_Y, PRIMARY_G_X, PRIMARY_G_Y, PRIMARY_B_X, PRIMARY_B_Y, WHITE_POINT_X, WHITE_POINT_Y, LUMINANCE_MAX, LUMINANCE_MIN] {
        el(&mut bad, id, &[1]);
    }
    let mut odd = Vec::new();
    el(&mut odd, MASTERING_METADATA, &bad);
    assert!(crate::meta::parse_colour(&odd).lossy);
    // a field given twice: the second would silently replace the first
    let mut two = Vec::new();
    el_uint(&mut two, RANGE, 1);
    el_uint(&mut two, RANGE, 2);
    assert!(crate::meta::parse_colour(&two).lossy);
    // two whole mastering blocks
    let mut ten = Vec::new();
    for id in [PRIMARY_R_X, PRIMARY_R_Y, PRIMARY_G_X, PRIMARY_G_Y, PRIMARY_B_X, PRIMARY_B_Y, WHITE_POINT_X, WHITE_POINT_Y, LUMINANCE_MAX, LUMINANCE_MIN] {
        el_float(&mut ten, id, 1.0);
    }
    let mut one = Vec::new();
    el(&mut one, MASTERING_METADATA, &ten);
    assert!(!crate::meta::parse_colour(&one).lossy, "one whole block is exact");
    let mut twice = one.clone();
    twice.extend_from_slice(&one);
    assert!(crate::meta::parse_colour(&twice).lossy);
    // inside a whole mastering block: a one byte Void is not a float, so it is not flagged ...
    let mut with_void = ten.clone();
    with_void.extend_from_slice(&[0xEC, 0x81, 0x00]);
    let mut vb = Vec::new();
    el(&mut vb, MASTERING_METADATA, &with_void);
    assert!(!crate::meta::parse_colour(&vb).lossy, "Void inside mastering metadata is not data");
    // ... but an unknown child would be dropped by the writer
    let mut with_unknown = ten.clone();
    with_unknown.extend_from_slice(&[0x55, 0xFF, 0x84, 1, 2, 3, 4]);
    let mut ub = Vec::new();
    el(&mut ub, MASTERING_METADATA, &with_unknown);
    assert!(crate::meta::parse_colour(&ub).lossy);
    // a uint of nine bytes is cut to eight by the reader
    assert!(crate::meta::parse_colour(&[0x55, 0xB9, 0x89, 0, 0, 0, 0, 0, 0, 0, 1, 2]).lossy);
    // an unknown child is not carried by the writer; Void and CRC-32 are not colour data
    assert!(crate::meta::parse_colour(&[0x55, 0xFF, 0x81, 0x07]).lossy);
    assert!(!crate::meta::parse_colour(&[0xEC, 0x81, 0x00]).lossy);
    // an unknown size swallows the next element: MatrixCoefficients would read five bytes
    assert!(crate::meta::parse_colour(&[0x55, 0xB1, 0xFF, 0x02, 0x55, 0xB9, 0x81, 0x01]).lossy);
    // an unknown-size mastering child after nine whole ones swallows the next element
    let mut nine = Vec::new();
    for id in [PRIMARY_R_X, PRIMARY_R_Y, PRIMARY_G_X, PRIMARY_G_Y, PRIMARY_B_X, PRIMARY_B_Y, WHITE_POINT_X, WHITE_POINT_Y, LUMINANCE_MAX] {
        el_float(&mut nine, id, 1.0);
    }
    nine.extend_from_slice(&[0x55, 0xDA, 0xFF, 0x55, 0xD1, 0x81, 0x00]); // LuminanceMin, unknown size
    let mut unk = Vec::new();
    el(&mut unk, MASTERING_METADATA, &nine);
    assert!(crate::meta::parse_colour(&unk).lossy);
    // an empty MatrixCoefficients means its schema default 2; an explicit zero stays zero
    assert_eq!(crate::meta::parse_colour(&[0x55, 0xB1, 0x80]).matrix_coefficients, Some(2));
    let mut zero = Vec::new();
    el_uint(&mut zero, crate::element_ids::MATRIX_COEFFICIENTS, 0);
    assert_eq!(crate::meta::parse_colour(&zero).matrix_coefficients, Some(0));
}

/// A `Colour` that is cut short, or given twice in one `Video`, is flagged: the second would replace
/// the first, and the writer keeps only one.
#[test]
fn a_colour_element_cut_short_or_repeated_in_a_video_is_flagged() {
    use crate::element_ids::{COLOUR, RANGE};
    let mut one = Vec::new();
    el_uint(&mut one, RANGE, 1);
    let mut whole = Vec::new();
    el(&mut whole, COLOUR, &one);
    let v = crate::meta::parse_video(&whole);
    assert!(!v.colour.as_ref().is_some_and(|c| c.lossy), "one whole Colour is exact");
    // the same element, with its size claiming one byte more than the Video holds
    let mut cut = whole.clone();
    cut[2] += 1; // [id, id, size, ..]
    assert!(crate::meta::parse_video(&cut).colour.is_some_and(|c| c.lossy));
    // a Colour of unknown size runs to the end of the Video: the reader cannot tell where it stops
    assert!(crate::meta::parse_video(&[0x55, 0xB0, 0xFF, 0x55, 0xB9, 0x81, 0x01]).colour.is_some_and(|c| c.lossy));
    // a bad Colour first and a good one after must not hide the first
    let mut bad = Vec::new();
    el(&mut bad, COLOUR, &[0x55, 0xB9, 0x82, 0x01]);
    let mut twice = bad.clone();
    twice.extend_from_slice(&whole);
    assert!(crate::meta::parse_video(&twice).colour.is_some_and(|c| c.lossy));
    let mut two_good = whole.clone();
    two_good.extend_from_slice(&whole);
    assert!(crate::meta::parse_video(&two_good).colour.is_some_and(|c| c.lossy));
}

/// Read without an index, a block that cannot be indexed is still reported (it ends the stream
/// as a plain end of file otherwise).
#[test]
fn an_oversized_block_is_reported_when_reading_without_an_index() {
    let mut f = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el_uint(&mut h, DOC_TYPE_VERSION, 4);
    el(&mut f, EBML, &h);
    write_id(&mut f, SEGMENT);
    write_unknown_size(&mut f, 8);
    let mut a = Vec::new();
    el_uint(&mut a, TRACK_NUMBER, 1);
    el_uint(&mut a, TRACK_UID, 1);
    el_uint(&mut a, TRACK_TYPE, 2);
    el_str(&mut a, CODEC_ID, "A_PCM/INT/LIT");
    let mut au = Vec::new();
    el_float(&mut au, SAMPLING_FREQUENCY, 48000.0);
    el_uint(&mut au, CHANNELS, 1);
    el(&mut a, AUDIO, &au);
    let mut tr = Vec::new();
    el(&mut tr, TRACK_ENTRY, &a);
    el(&mut f, TRACKS, &tr);
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 8);
    el_uint(&mut f, TIMESTAMP, 0);
    let frame = (1u64 << 32) + 3;
    write_id(&mut f, SIMPLE_BLOCK);
    crate::ebml::write_size(&mut f, 4 + frame, 8);
    f.extend_from_slice(&block(1, 0, 0x80, &[]));
    let total = f.len() as u64 + frame;
    let opts = crate::OpenOptions { index: false, ..Default::default() };
    let mut d = crate::Demuxer::with_options(Sparse { head: f, total }, opts).unwrap();
    assert!(d.next_packet().unwrap().is_none());
    assert!(d.file().warnings.iter().any(|w| w.contains("4 GiB")), "{:?}", d.file().warnings);
}

fn one_cluster(ts: u64, content: &[u8]) -> Vec<u8> {
    let mut f = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el(&mut f, EBML, &h);
    write_id(&mut f, SEGMENT);
    write_unknown_size(&mut f, 8);
    let mut info = Vec::new();
    el_uint(&mut info, TIMESTAMP_SCALE, 1_000_000);
    el(&mut f, INFO, &info);
    let mut v = Vec::new();
    el_uint(&mut v, TRACK_NUMBER, 1);
    el_uint(&mut v, TRACK_UID, 1);
    el_uint(&mut v, TRACK_TYPE, 1);
    el_str(&mut v, CODEC_ID, "V_VP9");
    let mut tr = Vec::new();
    el(&mut tr, TRACK_ENTRY, &v);
    el(&mut f, TRACKS, &tr);
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 8);
    el_uint(&mut f, TIMESTAMP, ts);
    f.extend_from_slice(content);
    f
}

#[test]
fn empty_laced_frames_exhaust_the_frame_budget() {
    // Each 7-byte SimpleBlock is a fixed-size lace of 256 empty frames.
    let mut c = Vec::new();
    for _ in 0..100 {
        el(&mut c, SIMPLE_BLOCK, &block(1, 0, 0x04, &[0xFF]));
    }
    let r = open_with(&one_cluster(0, &c)[..], &OpenOptions::default());
    assert!(matches!(r, Err(Error::TooLarge(_))), "{r:?}");
    // Laces of one-byte frames are paid for by their bytes.
    let mut c = Vec::new();
    for _ in 0..4 {
        let mut data = vec![0xFF];
        data.extend_from_slice(&[0; 256]);
        el(&mut c, SIMPLE_BLOCK, &block(1, 0, 0x04, &data));
    }
    let f = open_with(&one_cluster(0, &c)[..], &OpenOptions::default()).unwrap();
    assert_eq!(f.tracks[0].samples.len(), 1024);
}

#[test]
fn track_entries_past_the_cap_are_rejected() {
    let file = |entries: usize| {
        let mut f = Vec::new();
        let mut h = Vec::new();
        el_str(&mut h, DOC_TYPE, "matroska");
        el(&mut f, EBML, &h);
        write_id(&mut f, SEGMENT);
        write_unknown_size(&mut f, 8);
        let mut tr = Vec::new();
        for _ in 0..entries {
            el(&mut tr, TRACK_ENTRY, &[0xD7, 0x81, 0x02]);
        }
        el(&mut f, TRACKS, &tr);
        f
    };
    assert_eq!(open_with(&file(3)[..], &OpenOptions::default()).unwrap().tracks.len(), 3);
    let r = open_with(&file(MAX_TRACKS + 1)[..], &OpenOptions::default());
    assert!(matches!(r, Err(Error::TooLarge(_))), "{r:?}");
}

/// Counts the bytes read from `data`.
struct Counting<'a>(&'a [u8], std::cell::Cell<u64>);

impl ByteSource for Counting<'_> {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        self.1.set(self.1.get() + buf.len() as u64);
        self.0.read_at(offset, buf)
    }
}

#[test]
fn overlapping_seek_head_targets_are_read_once() {
    // SeekHead entries point at nested Tags headers, each running to the end of the file.
    let (n, pad) = (64u64, 128usize << 10);
    let entry = |pos: u64| {
        let mut s = Vec::new();
        el(&mut s, SEEK_ID, &TAGS.to_be_bytes());
        el(&mut s, SEEK_POSITION, &pos.to_be_bytes());
        let mut o = Vec::new();
        el(&mut o, SEEK, &s);
        o
    };
    let seek_head = |first: u64| {
        let entries: Vec<u8> = (0..n).flat_map(|i| entry(first + i * 12)).collect();
        let mut o = Vec::new();
        el(&mut o, SEEK_HEAD, &entries);
        o
    };
    let mut f = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el(&mut f, EBML, &h);
    write_id(&mut f, SEGMENT);
    write_unknown_size(&mut f, 8);
    let first = seek_head(0).len() as u64;
    f.extend_from_slice(&seek_head(first));
    let total = n * 12 + pad as u64;
    for i in 0..n {
        write_id(&mut f, TAGS);
        ebml::write_size(&mut f, total - (i + 1) * 12, 8);
    }
    f.resize(f.len() + pad, 0xEC);
    let src = Counting(&f, std::cell::Cell::new(0));
    let file = open_with(&src, &OpenOptions { index: false, verify_crc: false }).unwrap();
    assert_eq!(file.seek_head.len(), n as usize);
    assert!(src.1.get() <= 4 * f.len() as u64, "read {} bytes of a {}-byte file", src.1.get(), f.len());
}

/// Fake Cluster candidates every 16 bytes: a Cluster of 512 KiB whose first child is a 64 KiB Void, so
/// `plausible` has to look 64 KiB away from each candidate and then finds a Cluster ID, not a Timestamp.
fn dense_fake_clusters(total: usize) -> Vec<u8> {
    let mut unit = Vec::new();
    write_id(&mut unit, CLUSTER);
    ebml::write_size(&mut unit, 512 << 10, 8);
    write_id(&mut unit, VOID);
    ebml::write_size(&mut unit, 64 << 10, 3);
    assert_eq!(unit.len(), 16);
    let mut f = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el(&mut f, EBML, &h);
    write_id(&mut f, SEGMENT);
    write_unknown_size(&mut f, 8);
    // an undecodable first Segment child forces a resync into the fake candidates
    f.push(0x00);
    while f.len() < total {
        f.extend_from_slice(&unit);
    }
    f
}

#[test]
fn resync_over_dense_fake_clusters_is_bounded_by_the_recovery_budget() {
    let f = dense_fake_clusters(1 << 20);
    let src = Counting(&f, std::cell::Cell::new(0));
    let _ = open_with(&src, &OpenOptions::default());
    let read = src.1.get();
    // 64 MiB of recovery work plus the one candidate that overdraws it; unbounded this is gigabytes
    assert!(read <= (64 << 20) + (1 << 20), "read {read} bytes of a {}-byte file", f.len());
}

#[test]
fn ebml_header_as_large_as_the_file_is_rejected_without_reading_it() {
    let mut f = Vec::new();
    write_id(&mut f, EBML);
    ebml::write_size(&mut f, (8 << 20) - 12, 8);
    f.resize(8 << 20, 0);
    let src = Counting(&f, std::cell::Cell::new(0));
    let r = open_with(&src, &OpenOptions::default());
    assert!(matches!(r, Err(Error::NotMatroska(_))), "{r:?}");
    assert!(src.1.get() <= 256 << 10, "read {} bytes", src.1.get());
}

#[test]
fn warnings_of_a_hostile_file_are_capped() {
    // 3000 SeekHead entries, each pointing at a Void instead of the Tags it claims
    let mut sh2 = Vec::new();
    for i in 0..3000u32 {
        let mut s = Vec::new();
        el(&mut s, SEEK_ID, &TAGS.to_be_bytes());
        el(&mut s, SEEK_POSITION, &(1000 + i).to_be_bytes());
        el(&mut sh2, SEEK, &s);
    }
    let mut g = Vec::new();
    let mut h = Vec::new();
    el_str(&mut h, DOC_TYPE, "matroska");
    el(&mut g, EBML, &h);
    write_id(&mut g, SEGMENT);
    write_unknown_size(&mut g, 8);
    el(&mut g, SEEK_HEAD, &sh2);
    el(&mut g, VOID, &vec![0xEC; 100_000]);
    let file = open_with(&g[..], &OpenOptions::default()).unwrap();
    assert_eq!(file.warnings.len(), 257, "256 kept and the note");
    assert_eq!(file.warnings.last().map(String::as_str), Some("further warnings omitted"));
}

#[test]
fn a_block_larger_than_u32_is_not_indexed_with_a_truncated_size() {
    let frame = (1u64 << 32) + 100;
    let mut hdr = Vec::new();
    write_id(&mut hdr, SIMPLE_BLOCK);
    ebml::write_size(&mut hdr, 4 + frame, 8);
    hdr.extend_from_slice(&[0x81, 0, 0, 0x80]);
    let prefix = one_cluster(0, &hdr);
    let len = prefix.len() as u64 + frame;
    let f = open_with(Sparse { head: prefix, total: len }, &OpenOptions::default()).unwrap();
    assert!(f.tracks[0].samples.is_empty(), "{:?}", f.tracks[0].samples);
}

#[test]
fn a_laced_block_larger_than_the_cap_is_skipped_without_reading_its_body() {
    // flags 0x02 / 0x06 / 0x04: Xiph, EBML and fixed-size lacing
    for flags in [0x82u8, 0x86, 0x84] {
        let frame = (1u64 << 32) + 100;
        let mut hdr = Vec::new();
        write_id(&mut hdr, SIMPLE_BLOCK);
        ebml::write_size(&mut hdr, 4 + frame, 8);
        hdr.extend_from_slice(&[0x81, 0, 0, flags]);
        let prefix = one_cluster(0, &hdr);
        let len = prefix.len() as u64 + frame;
        let f = open_with(Sparse { head: prefix, total: len }, &OpenOptions::default());
        let f = f.unwrap_or_else(|e| panic!("flags {flags:#x}: {e:?}"));
        assert!(f.tracks[0].samples.is_empty(), "flags {flags:#x}: {:?}", f.tracks[0].samples);
    }
}

/// One fake Cluster candidate: it costs the resync two window refills, about 128 KiB.
fn fake_cluster_unit() -> Vec<u8> {
    let mut unit = Vec::new();
    write_id(&mut unit, CLUSTER);
    ebml::write_size(&mut unit, 512 << 10, 8);
    write_id(&mut unit, VOID);
    ebml::write_size(&mut unit, 64 << 10, 3);
    unit
}

/// Fake Cluster candidates, then a real Cluster.
fn damaged_before_a_cluster() -> Vec<u8> {
    let unit = fake_cluster_unit();
    let mut f = one_cluster(0, &[]);
    // cut the real cluster off: keep EBML, Segment, Info and Tracks
    let cluster_at = f.windows(4).position(|w| w == CLUSTER.to_be_bytes()).unwrap();
    f.truncate(cluster_at);
    f.push(0x00);
    // about 50 MiB of recovery reads: under the 64 MiB budget once, over it twice
    for _ in 0..400 {
        f.extend_from_slice(&unit);
    }
    f.resize(f.len() + (700 << 10), 0);
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 8);
    el_uint(&mut f, TIMESTAMP, 0);
    el(&mut f, SIMPLE_BLOCK, &block(1, 0, 0x80, &[1, 2, 3]));
    f
}

#[test]
fn building_the_index_gets_its_own_recovery_budget() {
    let f = damaged_before_a_cluster();
    let opts = OpenOptions { index: false, verify_crc: false };
    let one = open_with(&f[..], &OpenOptions::default()).unwrap();
    assert_eq!(one.tracks[0].samples.len(), 1, "one pass finds the cluster: {:?}", one.warnings);
    let mut d = Demuxer::with_options(&f[..], opts).unwrap();
    d.build_index().unwrap();
    assert_eq!(d.file().tracks[0].samples.len(), 1, "the second pass found the cluster too: {:?}", d.file().warnings);
}

#[test]
fn packet_reading_keeps_its_recovery_budget_after_the_index_is_built() {
    // a Cluster, about 40 MiB of recovery reads of damage, then a second Cluster
    let mut f = one_cluster(0, &{
        let mut b = Vec::new();
        el(&mut b, SIMPLE_BLOCK, &block(1, 0, 0x80, &[1]));
        b
    });
    f.push(0x00);
    for _ in 0..320 {
        f.extend_from_slice(&fake_cluster_unit());
    }
    f.resize(f.len() + (700 << 10), 0);
    write_id(&mut f, CLUSTER);
    write_unknown_size(&mut f, 8);
    el_uint(&mut f, TIMESTAMP, 10);
    el(&mut f, SIMPLE_BLOCK, &block(1, 0, 0x80, &[2]));
    let mut d = Demuxer::with_options(&f[..], OpenOptions { index: false, verify_crc: false }).unwrap();
    d.build_index().unwrap();
    assert_eq!(d.file().tracks[0].samples.len(), 2, "the index found both clusters: {:?}", d.file().warnings);
    let mut n = 0;
    while d.next_packet().unwrap().is_some() {
        n += 1;
    }
    assert_eq!(n, 2, "reading ended at the damage: {:?}", d.file().warnings);
}

/// A long header-stripping prefix would be copied in front of every frame, and a long chain
/// of encodings walked for every frame: both are treated as unsupported compression.
#[test]
fn hostile_content_encodings_are_not_applied_to_frames() {
    let entry = |encodings: &[Vec<u8>]| {
        let mut encs = Vec::new();
        for e in encodings {
            el(&mut encs, CONTENT_ENCODING, e);
        }
        let mut t = Vec::new();
        el_uint(&mut t, TRACK_NUMBER, 1);
        el_uint(&mut t, TRACK_TYPE, 1);
        el_str(&mut t, CODEC_ID, "V_VP9");
        el(&mut t, CONTENT_ENCODINGS, &encs);
        let mut tr = Vec::new();
        el(&mut tr, TRACK_ENTRY, &t);
        crate::meta::parse_tracks(&tr, 1_000_000).remove(0)
    };
    let strip = |n: usize| {
        let mut comp = Vec::new();
        el_uint(&mut comp, CONTENT_COMP_ALGO, 3);
        el(&mut comp, CONTENT_COMP_SETTINGS, &vec![7; n]);
        let mut enc = Vec::new();
        el(&mut enc, CONTENT_COMPRESSION, &comp);
        enc
    };
    assert_eq!(entry(&[strip(256)]).stripped_header().map(<[u8]>::len), Some(256));
    let long = entry(&[strip(257)]);
    assert!(long.stripped_header().is_none() && !long.frames_readable());
    assert!(entry(&vec![strip(1); 16]).frames_readable());
    let many = entry(&vec![strip(1); 17]);
    assert_eq!(many.encodings.len(), 1);
    assert!(!many.frames_readable());
}
