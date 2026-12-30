//! Several titles on one DVD-Video disc (CFA4-DVD-MENU-001, D3a): every further sequence of
//! `dvdTitles` is exported like the first one, but its staged VOB and title set are collected
//! here instead of being authored into a disc; [`crate::export`] writes the disc when all titles
//! are in.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use cfa4_dvd::TitleSetSpec;

/// A title whose VOB is staged on disk, waiting for the disc to be written.
#[derive(Clone, Debug)]
pub(crate) struct StagedTitle {
    pub vob: PathBuf,
    pub spec: TitleSetSpec,
}

/// The titles collected so far, in [`crate::ExportSettings`]: internal, never serialized.
#[derive(Clone, Default)]
pub struct Collect(pub(crate) Option<Arc<Mutex<Vec<(u32, StagedTitle)>>>>);

impl std::fmt::Debug for Collect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "Collect(titles)" } else { "Collect(none)" })
    }
}

impl Collect {
    pub(crate) fn new() -> Collect {
        Collect(Some(Arc::new(Mutex::new(Vec::new()))))
    }

    /// Add title `n` (1-based).
    pub(crate) fn push(&self, n: u32, t: StagedTitle) {
        if let Some(c) = &self.0 {
            c.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((n, t));
        }
    }

    /// The collected titles in title order.
    pub(crate) fn take(&self) -> Vec<StagedTitle> {
        let mut v = self.0.as_ref().map(|c| std::mem::take(&mut *c.lock().unwrap_or_else(std::sync::PoisonError::into_inner))).unwrap_or_default();
        v.sort_by_key(|(n, _)| *n);
        v.into_iter().map(|(_, t)| t).collect()
    }
}

/// The staging name of title `n`'s VOB.
pub(crate) fn stage_name(n: u32) -> String {
    format!(".cfa4-dvd-stage-{n}.vob")
}

/// Delete the staged VOBs of an export that failed.
pub(crate) fn remove_staged(c: &Collect) {
    for t in c.take() {
        let _ = std::fs::remove_file(&t.vob);
    }
}

/// Total size of the files in `dir`.
pub(crate) fn folder_bytes(dir: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

/// Write the disc of the collected `titles` (names for the menu) into `dir/VIDEO_TS`.
pub(crate) fn write_disc(dir: &std::path::Path, titles: &[StagedTitle], names: &[String], menu: Option<&crate::dvd_menu::DvdMenu>) -> crate::Result<()> {
    if titles.is_empty() {
        return Err(crate::ExportError::Encode("internal: no DVD title was staged".into()));
    }
    let (main, chapters) = match menu {
        Some(m) => {
            let specs: Vec<(&str, &TitleSetSpec)> = titles.iter().zip(names).map(|(t, n)| (n.as_str(), &t.spec)).collect();
            let (main, chapters) = crate::dvd_menu::build_titles(m, &specs)?;
            (Some(main), chapters)
        }
        None => (None, vec![None; titles.len()]),
    };
    let disc: Vec<cfa4_dvd::DiscTitle> = titles.iter().zip(chapters).map(|(t, c)| cfa4_dvd::DiscTitle { spec: t.spec.clone(), chapter_menu: c }).collect();
    let vobs: Vec<&std::path::Path> = titles.iter().map(|t| t.vob.as_path()).collect();
    cfa4_dvd::write_disc_titles(dir, &vobs, &disc, main.as_ref()).map(drop).map_err(|e| crate::ExportError::Encode(format!("DVD-Video authoring: {e}")))
}
