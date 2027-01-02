//! The logical VRAM ledger (CFA4-VRAMSHARE-001 WP-05): what each GPU has, what CFA4 reserved on it
//! and what it could still grant. It is a view over the [`Manager`], the [`Snapshot`] and the
//! budget's exclusions, with no state of its own, so it cannot disagree with the reservations.
//!
//! Every number that cannot be read is `None` (JSON `null`), never 0. The cards are never added
//! up: one card's memory is not reachable from another one without a copy through host memory.

use serde::Serialize;

use crate::budget::GpuExcluded;
use crate::manager::{Class, Manager, ReservationId};
use crate::monitor::Monitor;
use crate::resources::Snapshot;

/// How one GPU's memory can be reached from another GPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PeerAccess {
    /// Not directly: only a copy staged through host memory.
    #[default]
    None,
}

/// One reservation held on a card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerGrant {
    pub id: ReservationId,
    pub class: Class,
    pub bytes: u64,
}

/// One GPU's memory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuLedger {
    pub node: String,
    pub pci: Option<String>,
    /// The card's own VRAM.
    pub total_bytes: Option<u64>,
    /// Kept free for the desktop and other programs; `None` on a card without a budget.
    pub system_reserve_bytes: Option<u64>,
    /// At most this much may CFA4 reserve.
    pub budget_bytes: Option<u64>,
    /// The sum of CFA4's logical reservations.
    pub reserved_bytes: u64,
    /// In use now, by every program.
    pub used_now_bytes: Option<u64>,
    /// The largest VRAM request this card would get now.
    pub grantable_bytes: Option<u64>,
    /// Why the card gets no work, if it gets none.
    pub excluded: Option<GpuExcluded>,
    pub grants: Vec<LedgerGrant>,
}

/// Host memory, kept apart from every card's VRAM.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RamLedger {
    pub budget_bytes: Option<u64>,
    pub reserved_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ledger {
    pub gpus: Vec<GpuLedger>,
    pub ram: RamLedger,
    pub peer_accessible: PeerAccess,
}

fn excluded_node(e: &GpuExcluded) -> &str {
    match e {
        GpuExcluded::VramUnknown { node }
        | GpuExcluded::DrivesDisplay { node }
        | GpuExcluded::DisplayUnknown { node }
        | GpuExcluded::TurnedOff { node }
        | GpuExcluded::TooSmall { node, .. } => node,
    }
}

/// The ledger of the cards in `snap`, as `manager` sees them now.
pub fn ledger(manager: &Manager, snap: &Snapshot, monitor: &Monitor) -> Ledger {
    let budget = manager.budget();
    let gpus = snap
        .nominal
        .gpus
        .iter()
        .map(|g| {
            let budgeted = budget.gpu(&g.node);
            let excluded = budget.excluded.iter().find(|e| excluded_node(e) == g.node).cloned();
            // a card left out on purpose gets nothing; one of unknown size is unknown
            let nothing = match excluded {
                None | Some(GpuExcluded::VramUnknown { .. }) => None,
                Some(_) => Some(0),
            };
            let grantable = match budgeted {
                Some(b) => {
                    let room = manager.gpu_room(b, snap, monitor);
                    if room.pressured { Some(0) } else { room.now.map(|now| now.min(room.in_budget)) }
                }
                None => nothing,
            };
            GpuLedger {
                node: g.node.clone(),
                pci: g.pci.clone(),
                total_bytes: g.vram_total_bytes,
                system_reserve_bytes: budgeted.map(|b| b.vram_reserve_bytes),
                budget_bytes: budgeted.map(|b| b.vram_bytes).or(nothing),
                reserved_bytes: manager.reserved_vram_bytes(&g.node),
                used_now_bytes: snap.current.gpu(&g.node).and_then(|c| c.vram_used_bytes),
                grantable_bytes: grantable,
                excluded,
                grants: manager.vram_grants(&g.node).map(|(id, class, bytes)| LedgerGrant { id, class, bytes }).collect(),
            }
        })
        .collect();
    Ledger { gpus, ram: RamLedger { budget_bytes: budget.ram_bytes, reserved_bytes: manager.reserved_ram_bytes() }, peer_accessible: PeerAccess::None }
}

/// Whether `snap`'s GPU list can be trusted to be complete. A card missing from a list that was
/// not fully read has not vanished.
pub fn gpu_inventory_complete(snap: &Snapshot) -> bool {
    // the probe notes a class directory it cannot read (or cuts short) and a node it leaves out
    snap.nominal.ram_physical_bytes.is_some() && !snap.notes.iter().any(|n| n.contains("class/drm") || (n.starts_with("renderD") && n.ends_with("left out")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::{Budget, BudgetSettings};
    use crate::manager::{GpuRequest, Request};
    use crate::resources::{Current, GpuCurrent, GpuNominal, Nominal};
    use cfa4_route::Vendor;

    const GIB: u64 = 1 << 30;

    /// A 16 GiB compute card, a 12 GiB one and an 8 GiB display card, `used` GiB in use on each.
    fn machine(used: Option<u64>) -> Snapshot {
        let cards = [("renderD128", 8, true), ("renderD129", 16, false), ("renderD130", 12, false)];
        Snapshot {
            nominal: Nominal {
                ram_physical_bytes: Some(64 * GIB),
                cpus_online: Some(16),
                gpus: cards
                    .iter()
                    .map(|(node, vram, display)| GpuNominal {
                        node: (*node).into(),
                        vendor: Vendor::Nvidia,
                        driver: "nvidia".into(),
                        vram_total_bytes: used.map(|_| vram * GIB),
                        drives_display: Some(*display),
                        pci: None,
                        pci_id: None,
                    })
                    .collect(),
                ..Nominal::default()
            },
            current: Current {
                ram_available_bytes: Some(60 * GIB),
                gpus: cards.iter().map(|(node, ..)| GpuCurrent { node: (*node).into(), vram_used_bytes: used.map(|u| u * GIB), busy_percent: None }).collect(),
                ..Current::default()
            },
            notes: vec![],
        }
    }

    fn manager(snap: &Snapshot) -> Manager {
        Manager::new(Budget::new(&snap.nominal, &BudgetSettings::default()))
    }

    fn vram(bytes: u64, node: &str) -> Request {
        Request { class: Class::Interactive, ram_bytes: 0, cpu_milli: 0, gpu: Some(GpuRequest { vram_bytes: bytes, node: Some(node.into()), vendor: None }) }
    }

    fn card<'a>(l: &'a Ledger, node: &str) -> &'a GpuLedger {
        l.gpus.iter().find(|g| g.node == node).unwrap()
    }

    #[test]
    fn a_reservation_shows_before_during_and_after() {
        let snap = machine(Some(1));
        let mut m = manager(&snap);
        let mon = Monitor::default();
        let before = ledger(&m, &snap, &mon);
        let c = card(&before, "renderD129");
        assert_eq!((c.total_bytes, c.system_reserve_bytes, c.budget_bytes), (Some(16 * GIB), Some(GIB / 2), Some(16 * GIB - GIB / 2)));
        assert_eq!((c.reserved_bytes, c.used_now_bytes, c.grantable_bytes), (0, Some(GIB), Some(15 * GIB - GIB / 2)));

        let grant = m.try_reserve(&vram(4 * GIB, "renderD129"), &snap, &mon).unwrap();
        let during = ledger(&m, &snap, &mon);
        let c = card(&during, "renderD129");
        assert_eq!((c.reserved_bytes, c.grantable_bytes), (4 * GIB, Some(11 * GIB - GIB / 2)));
        assert_eq!(c.grants, vec![LedgerGrant { id: grant.id, class: Class::Interactive, bytes: 4 * GIB }]);
        let other = card(&during, "renderD130");
        assert_eq!((other.reserved_bytes, other.grantable_bytes), (0, Some(11 * GIB - GIB / 2)), "the cards are kept apart");
        assert_eq!(during.ram.reserved_bytes, 0, "VRAM is not RAM");

        assert!(m.release(grant.id));
        assert_eq!(ledger(&m, &snap, &mon), before);
    }

    #[test]
    fn exactly_the_grantable_amount_is_granted() {
        let snap = machine(Some(2));
        let mut m = manager(&snap);
        let mon = Monitor::default();
        m.try_reserve(&vram(3 * GIB, "renderD129"), &snap, &mon).unwrap();
        let max = card(&ledger(&m, &snap, &mon), "renderD129").grantable_bytes.unwrap();
        assert!(m.check(&vram(max + 1, "renderD129"), &snap, &mon).is_err());
        assert!(m.check(&vram(max, "renderD129"), &snap, &mon).is_ok());
    }

    #[test]
    fn unknown_is_null_and_an_excluded_card_gets_nothing() {
        let snap = machine(None);
        let l = ledger(&manager(&snap), &snap, &Monitor::default());
        let json = serde_json::to_value(&l).unwrap();
        let c = &json["gpus"][1];
        assert!(c["totalBytes"].is_null() && c["budgetBytes"].is_null() && c["usedNowBytes"].is_null() && c["grantableBytes"].is_null(), "{c}");
        assert_eq!(c["excluded"]["reason"], "vramUnknown");
        assert_eq!(json["peerAccessible"], "none");

        let snap = machine(Some(0));
        let l = ledger(&manager(&snap), &snap, &Monitor::default());
        let display = card(&l, "renderD128");
        assert_eq!((display.budget_bytes, display.grantable_bytes), (Some(0), Some(0)));
        assert!(matches!(display.excluded, Some(GpuExcluded::DrivesDisplay { .. })));
    }

    #[test]
    fn a_partly_read_inventory_is_not_complete() {
        let mut snap = machine(Some(0));
        assert!(gpu_inventory_complete(&snap));
        snap.notes = vec!["renderD129: no PCI vendor and no driver, left out".into()];
        assert!(!gpu_inventory_complete(&snap));
        snap.notes = vec!["/sys/class/drm: permission denied".into()];
        assert!(!gpu_inventory_complete(&snap));
        assert!(!gpu_inventory_complete(&Snapshot::default()));
    }
}
