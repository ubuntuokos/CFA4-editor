//! GPU Unlock card table (CFA4-SETTINGS-HW-007, `docs/plans/CFA4-SETTINGS-HW-007.md`).
//!
//! GPU Unlock is an optional, NVIDIA-only, GPL-2.0-only kernel module that lifts the half-rate cap
//! on FP16/BF16/TF32 tensor math of GeForce cards. CFA4 neither ships nor installs it (ADR-0017
//! items 6–7); the Settings pages only say, per GPU, what the pinned upstream snapshot states about
//! that exact PCI device id. The table (`gpu_unlock_table.rs`) is generated from facts only (ids,
//! names, opt-in flags) by `python/cfa4_devtools/gpu_unlock_snapshot.py`; nothing is downloaded at
//! run time.

use serde::Serialize;

// generated (see the module docs); rustfmt would rewrap it and break `render --check`
#[rustfmt::skip]
#[path = "gpu_unlock_table.rs"]
mod table;

/// NVIDIA's PCI vendor id.
pub const NVIDIA: u16 = 0x10de;

/// What the upstream snapshot says about one PCI device id (plan §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Upstream publishes a matched stock/unlocked measurement on this exact id, without an
    /// experimental switch.
    Measured,
    /// The model is on the upstream "stable" list (user reports), or one card report, no switch.
    Reported,
    /// Upstream admits the id only behind its own experimental switch and an exact PCI address.
    Experimental,
    /// The module accepts the id, but there is no measurement or report.
    Untested,
    /// On no upstream list: professional and data-centre cards, Blackwell, unknown ids.
    Unsupported,
}

/// A pinned upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Source {
    pub key: &'static str,
    pub project: &'static str,
    pub url: &'static str,
    pub commit: &'static str,
    pub date: &'static str,
    pub version: &'static str,
    pub licence: &'static str,
}

/// One PCI device id an upstream module accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Card {
    pub device: u16,
    /// The pci.ids name (empty when pci.ids has none).
    pub name: &'static str,
    pub chip: &'static str,
    pub status: Status,
    /// [`Source::key`] of the upstream the page points to (plan D2).
    pub source: &'static str,
    /// The module parameter that admits an experimental id.
    pub opt_in: Option<&'static str>,
    /// The id must be named by its exact PCI address in `gpu_unlock.targets=` (`all` never selects it).
    pub exact_address: bool,
    /// A laptop GPU: the unlock is lost when the laptop powers the GPU off while idle.
    pub laptop: bool,
}

/// How a watch-list project stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchStatus {
    HardwareBlocked,
    PartlyWorking,
}

/// A research project that is shown with a link only, never installable (plan §4, D4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct WatchItem {
    pub project: &'static str,
    pub url: &'static str,
    pub commit: &'static str,
    pub date: &'static str,
    pub device: u16,
    pub status: WatchStatus,
    pub licence: &'static str,
    pub note: &'static str,
}

/// The answer for one GPU.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Verdict {
    pub status: Status,
    /// The table row, unless the id is unsupported.
    pub card: Option<&'static Card>,
    pub source: Option<&'static Source>,
    /// Watch-list projects about this very card.
    pub watchlist: Vec<&'static WatchItem>,
}

/// The snapshot as a whole, for the System Settings (root) page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub snapshot_date: &'static str,
    pub sources: &'static [Source],
    pub watchlist: &'static [WatchItem],
}

/// The snapshot's date, sources and watch list.
pub fn snapshot() -> Snapshot {
    Snapshot { snapshot_date: table::SNAPSHOT_DATE, sources: table::SOURCES, watchlist: table::WATCHLIST }
}

/// Every id in the table.
pub fn cards() -> &'static [Card] {
    table::CARDS
}

/// The verdict for a GPU, or `None` when it is not an NVIDIA device (no GPU Unlock row at all).
pub fn lookup(pci_vendor: u16, pci_device: u16) -> Option<Verdict> {
    if pci_vendor != NVIDIA {
        return None;
    }
    let card = table::CARDS.iter().find(|c| c.device == pci_device);
    let source = card.and_then(|c| table::SOURCES.iter().find(|s| s.key == c.source));
    Some(Verdict {
        status: card.map_or(Status::Unsupported, |c| c.status),
        card,
        source,
        watchlist: table::WATCHLIST.iter().filter(|w| w.device == pci_device).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(dev: u16) -> Status {
        lookup(NVIDIA, dev).unwrap().status
    }

    #[test]
    fn reference_machine_cards_are_unsupported() {
        // RTX A1000 and RTX A4000 (docs/development/reference-machine.md)
        for dev in [0x25b0, 0x24b0] {
            let v = lookup(NVIDIA, dev).unwrap();
            assert_eq!(v.status, Status::Unsupported);
            assert!(v.card.is_none() && v.source.is_none() && v.watchlist.is_empty());
        }
    }

    #[test]
    fn statuses_follow_the_plan() {
        assert_eq!(status(0x2684), Status::Measured);
        assert_eq!(lookup(NVIDIA, 0x2684).unwrap().source.unwrap().key, "ada-fork");
        let v = lookup(NVIDIA, 0x2705).unwrap();
        assert_eq!(v.status, Status::Experimental);
        let card = v.card.unwrap();
        assert_eq!(card.opt_in, Some("ad103_experimental"));
        assert!(card.exact_address);
        assert!(!lookup(NVIDIA, 0x2685).unwrap().card.unwrap().exact_address);
        assert_eq!(status(0x2204), Status::Reported);
        assert_eq!(lookup(NVIDIA, 0x2204).unwrap().source.unwrap().key, "zagitta");
        assert_eq!(status(0x2584), Status::Reported);
        assert_eq!(status(0x1e04), Status::Untested);
        assert_eq!(status(0x2205), Status::Untested);
        assert_eq!(status(0x220d), Status::Untested);
        assert_eq!(status(0xffff), Status::Unsupported);
    }

    #[test]
    fn laptops_are_flagged() {
        assert!(lookup(NVIDIA, 0x28e1).unwrap().card.unwrap().laptop);
        assert!(lookup(NVIDIA, 0x249d).unwrap().card.unwrap().laptop);
        assert!(!lookup(NVIDIA, 0x2684).unwrap().card.unwrap().laptop);
    }

    #[test]
    fn rtx_5090_is_unsupported_with_its_watch_list() {
        let v = lookup(NVIDIA, 0x2b85).unwrap();
        assert_eq!(v.status, Status::Unsupported);
        let states: Vec<WatchStatus> = v.watchlist.iter().map(|w| w.status).collect();
        assert_eq!(states, [WatchStatus::HardwareBlocked, WatchStatus::PartlyWorking]);
    }

    #[test]
    fn other_vendors_get_no_row() {
        assert!(lookup(0x1002, 0x73bf).is_none());
        assert!(lookup(0x8086, 0x2684).is_none());
    }

    #[test]
    fn table_counts_and_sources_match_the_plan() {
        let count = |s: Status| cards().iter().filter(|c| c.status == s).count();
        assert_eq!(cards().len(), 88);
        assert_eq!((count(Status::Measured), count(Status::Reported), count(Status::Experimental), count(Status::Untested)), (1, 32, 16, 39));
        for c in cards() {
            assert!(snapshot().sources.iter().any(|s| s.key == c.source), "{c:?}");
            assert_eq!(c.opt_in.is_some(), c.status == Status::Experimental, "{c:?}");
        }
        let mut ids: Vec<u16> = cards().iter().map(|c| c.device).collect();
        ids.dedup();
        assert_eq!(ids.len(), cards().len(), "ids are sorted and unique");
        assert!(snapshot().sources.iter().all(|s| s.commit.len() == 40));
    }

    #[test]
    fn verdicts_serialize() {
        let v = serde_json::to_value(lookup(NVIDIA, 0x2705).unwrap()).unwrap();
        assert_eq!(v["status"], "experimental");
        assert_eq!(v["card"]["opt_in"], "ad103_experimental");
        assert_eq!(v["source"]["licence"], "GPL-2.0-only");
        let s = serde_json::to_value(snapshot()).unwrap();
        assert_eq!(s["watchlist"][1]["status"], "partly_working");
    }
}
