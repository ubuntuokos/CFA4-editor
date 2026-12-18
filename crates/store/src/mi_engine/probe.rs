//! The container facts of a media file, read with `cfa4-media` (the metadata stage of the index).

use cfa4_media::MediaKind;
use cfa4_mi::{MediaFacts, MetadataProbe, MiError};

/// Opens the file with the CFA4 readers and reports its duration and container name.
pub struct MediaProbe;

impl MetadataProbe for MediaProbe {
    fn probe(&self, path: &str) -> Result<MediaFacts, MiError> {
        let source = cfa4_media::open_path(std::path::Path::new(path), &[]).map_err(|e| MiError::Unavailable(format!("{path}: {e}")))?;
        let info = source.info();
        let duration = (info.kind != MediaKind::Still).then_some(info.duration);
        let format = (!info.container.is_empty()).then(|| info.container.clone());
        Ok(MediaFacts { duration, format })
    }
}
