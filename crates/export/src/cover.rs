//! Cover art for MP4, MOV and M4A exports (Kdenlive plan KDN-15, step b): the picture named by
//! `metadata.cover` is read and checked here, then written by the muxer as the iTunes `covr` item.

use cfa4_isobmff::{Cover, CoverFormat, MAX_COVER_BYTES};

use crate::settings::ExportMetadata;
use crate::{ExportError, Result};

const JPEG_MAGIC: &[u8] = &[0xFF, 0xD8, 0xFF];
const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The format a picture's first bytes name, `None` for anything but JPEG and PNG.
pub fn sniff(data: &[u8]) -> Option<CoverFormat> {
    if data.starts_with(JPEG_MAGIC) {
        Some(CoverFormat::Jpeg)
    } else if data.starts_with(PNG_MAGIC) {
        Some(CoverFormat::Png)
    } else {
        None
    }
}

/// Reads and checks the cover picture; `None` when the settings name none. A picture that cannot be
/// read, is not a JPEG or PNG, or is larger than [`MAX_COVER_BYTES`] is an error: the export would
/// otherwise finish without the artwork the user asked for.
pub fn load(md: &ExportMetadata) -> Result<Option<Cover>> {
    let path = md.cover.trim();
    if path.is_empty() {
        return Ok(None);
    }
    let file = std::fs::File::open(path).map_err(|e| ExportError::Io(format!("cover picture {path}: {e}")))?;
    let mut data = Vec::new();
    // one byte past the limit tells "too large" without reading a huge file
    std::io::Read::read_to_end(&mut std::io::Read::take(file, MAX_COVER_BYTES as u64 + 1), &mut data)
        .map_err(|e| ExportError::Io(format!("cover picture {path}: {e}")))?;
    if data.len() > MAX_COVER_BYTES {
        return Err(ExportError::Unsupported(format!("the cover picture is larger than {} MiB", MAX_COVER_BYTES / (1024 * 1024))));
    }
    let format = sniff(&data).ok_or_else(|| ExportError::Unsupported("the cover picture must be a JPEG or PNG file".into()))?;
    Ok(Some(Cover { format, data }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(path: &str) -> ExportMetadata {
        ExportMetadata { cover: path.into(), ..Default::default() }
    }

    fn temp(name: &str, bytes: &[u8]) -> String {
        let p = std::env::temp_dir().join(format!("cfa4-cover-{}-{name}", std::process::id()));
        std::fs::write(&p, bytes).expect("write");
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn jpeg_and_png_are_recognised_by_their_first_bytes() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(CoverFormat::Jpeg));
        assert_eq!(sniff(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]), Some(CoverFormat::Png));
        assert_eq!(sniff(b"GIF89a"), None);
        assert_eq!(sniff(&[]), None);
    }

    #[test]
    fn no_cover_named_is_no_cover() {
        assert!(load(&md("")).expect("ok").is_none());
        assert!(load(&md("   ")).expect("ok").is_none());
    }

    #[test]
    fn a_picture_that_cannot_be_used_is_an_error_not_a_silent_skip() {
        assert!(matches!(load(&md("/nonexistent/cover.png")), Err(ExportError::Io(_))));
        let gif = temp("gif", b"GIF89a....");
        assert!(matches!(load(&md(&gif)), Err(ExportError::Unsupported(_))));
        let jpg = temp("jpg", &[0xFF, 0xD8, 0xFF, 0xE0, 9, 9]);
        let c = load(&md(&jpg)).expect("ok").expect("cover");
        assert_eq!(c.format, CoverFormat::Jpeg);
        assert_eq!(c.data.len(), 6);
        for f in [gif, jpg] {
            let _ = std::fs::remove_file(f);
        }
    }
}
