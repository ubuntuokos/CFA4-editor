//! Resume of a numbered-stills export after an interruption (CFA4-RENDER-INTEGRATION-PLAN-001
//! F3-7b), behind the render graph flag. Each finished batch saves a checkpoint next to the
//! output (`<path>.cfa4ckpt`); the next run continues after the finished frames only when the
//! checkpoint, the render graph, the settings and the frame files on disk all agree. Anything
//! else starts from frame 0. A video output is not continued (its file only exists when the
//! encoder finishes), so only stills use this.

use std::path::PathBuf;

use cfa4_render::checkpoint::{self, Checkpoint, Resume};
use cfa4_render::graph::GraphHash;

use crate::{ExportSettings, pcm, pipeline::Pipeline};

/// The checkpoint state of one stills export; inert (`off`) when the flag is off.
pub(crate) struct StillResume {
    on: Option<On>,
}

struct On {
    path: PathBuf,
    graph: GraphHash,
    settings: GraphHash,
    count: u64,
}

impl StillResume {
    /// With the flag off, or when no graph could be built, the export runs the old way.
    pub(crate) fn open(settings: &ExportSettings, pipe: &Pipeline, count: u64) -> StillResume {
        let Some(graph) = pipe.render_graph_root() else { return StillResume { on: None } };
        let settings_hash = GraphHash::of_bytes(b"cfa4-export-settings-v1", format!("{settings:?}").as_bytes());
        StillResume { on: Some(On { path: PathBuf::from(format!("{}.cfa4ckpt", settings.path)), graph, settings: settings_hash, count }) }
    }

    /// `(frames to skip, bytes they occupy)`: `(0, 0)` unless a checkpoint is trusted and the
    /// finished frame files measure what it says.
    pub(crate) fn skip_and_total(&self, settings: &ExportSettings, count: u64) -> (u64, u64) {
        let Some(on) = &self.on else { return (0, 0) };
        let decision = checkpoint::resume_decision(checkpoint::load(&on.path), on.graph, on.settings, on.count);
        let (done, bytes) = match decision {
            Resume::From { frame, output_bytes } => (frame, output_bytes),
            Resume::Complete { output_bytes } => (on.count, output_bytes),
            Resume::Restart(_) => return (0, 0),
        };
        let mut sum = 0u64;
        for i in 0..done {
            match std::fs::metadata(pcm::image_sequence_path(&settings.path, i, count)) {
                Ok(m) if m.is_file() && m.len() > 0 => sum = sum.saturating_add(m.len()),
                _ => return (0, 0),
            }
        }
        if sum == bytes { (done, bytes) } else { (0, 0) }
    }

    /// Save the progress after a finished batch; a failed save never fails the export.
    pub(crate) fn save(&self, frames_done: u64, output_bytes: u64) {
        if let Some(on) = &self.on {
            let _ = checkpoint::save(&on.path, &Checkpoint::new(on.graph, on.settings, on.count, frames_done, output_bytes));
        }
    }

    /// The export finished: the checkpoint is not needed any more.
    pub(crate) fn finish(&self) {
        if let Some(on) = &self.on {
            let _ = std::fs::remove_file(&on.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;

    fn setup(tag: &str) -> (std::sync::Arc<cfa4_project::Project>, cfa4_project::ItemId, ExportSettings, PathBuf) {
        let (p, seq, _) = crate::tests::project();
        let dir = std::env::temp_dir().join(format!("cfa4-still-resume-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = ExportSettings { format: Format::PngSequence, path: dir.join("shot.png").to_string_lossy().into_owned(), ..Default::default() };
        (p, seq, s, dir)
    }

    fn pipe(p: &std::sync::Arc<cfa4_project::Project>, seq: cfa4_project::ItemId, s: &ExportSettings, on: bool) -> Pipeline {
        Pipeline::new(p.clone(), seq, s, false).unwrap().with_render_graph(on)
    }

    fn write_frames(s: &ExportSettings, n: u64, count: u64) -> u64 {
        let mut bytes = 0;
        for i in 0..n {
            let data = vec![i as u8 + 1; 10 + i as usize];
            bytes += data.len() as u64;
            std::fs::write(pcm::image_sequence_path(&s.path, i, count), data).unwrap();
        }
        bytes
    }

    #[test]
    fn flag_off_never_skips_and_writes_nothing() {
        let (p, seq, s, dir) = setup("off");
        let r = StillResume::open(&s, &pipe(&p, seq, &s, false), 24);
        r.save(5, 100);
        assert_eq!(r.skip_and_total(&s, 24), (0, 0));
        assert!(!std::path::Path::new(&format!("{}.cfa4ckpt", s.path)).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_trusted_checkpoint_skips_the_finished_frames() {
        let (p, seq, s, dir) = setup("ok");
        let r = StillResume::open(&s, &pipe(&p, seq, &s, true), 24);
        let bytes = write_frames(&s, 9, 24);
        r.save(9, bytes);
        // a new run of the same job finds it
        let again = StillResume::open(&s, &pipe(&p, seq, &s, true), 24);
        assert_eq!(again.skip_and_total(&s, 24), (9, bytes));
        again.finish();
        assert_eq!(StillResume::open(&s, &pipe(&p, seq, &s, true), 24).skip_and_total(&s, 24), (0, 0), "finished: no checkpoint left");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn anything_that_disagrees_restarts_from_frame_zero() {
        let (p, seq, s, dir) = setup("bad");
        let r = StillResume::open(&s, &pipe(&p, seq, &s, true), 24);
        let bytes = write_frames(&s, 9, 24);
        r.save(9, bytes);
        // another frame count
        assert_eq!(StillResume::open(&s, &pipe(&p, seq, &s, true), 25).skip_and_total(&s, 25), (0, 0));
        // changed settings
        let s2 = ExportSettings { quality: s.quality.wrapping_add(1), ..s.clone() };
        let ck = format!("{}.cfa4ckpt", s.path);
        assert_eq!(StillResume::open(&s2, &pipe(&p, seq, &s2, true), 24).skip_and_total(&s2, 24), (0, 0), "{ck}");
        // a frame file cut short
        std::fs::write(pcm::image_sequence_path(&s.path, 3, 24), b"x").unwrap();
        assert_eq!(StillResume::open(&s, &pipe(&p, seq, &s, true), 24).skip_and_total(&s, 24), (0, 0));
        // a frame file missing
        let _ = std::fs::remove_file(pcm::image_sequence_path(&s.path, 3, 24));
        assert_eq!(StillResume::open(&s, &pipe(&p, seq, &s, true), 24).skip_and_total(&s, 24), (0, 0));
        // a damaged checkpoint file
        std::fs::write(&ck, b"junk").unwrap();
        assert_eq!(StillResume::open(&s, &pipe(&p, seq, &s, true), 24).skip_and_total(&s, 24), (0, 0));
        let _ = std::fs::remove_dir_all(dir);
    }
}
