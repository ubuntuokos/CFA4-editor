//! The GPUs of the local AI runtime (CFA4-VRAMSHARE-001 WP-06, 26.3–26.4). The editor's task
//! manager is the only VRAM ledger: before a model is loaded, every card the AI service may use is
//! reserved to the last grantable byte, and the service is started so that it sees no other card.
//! It is not known which card the service uses or how much of it, so reserving less is not safe.

use std::collections::BTreeSet;
use std::sync::Arc;

use cfa4_tasks::State;
use cfa4_tasks::manager::{Class, GpuRequest, Request};

use crate::ai_runtime::{self, coded};
use crate::task_host::{Admission, AiCard, Outcome, describe};
use crate::{Result, Session};

/// An automatically allowed card has at least this much VRAM (a "12 GB" card reports a little less
/// than 12 GiB).
const MIN_AUTO_VRAM: u64 = 12_000_000_000;
/// What a loaded model needs on top of its file.
const MODEL_HEADROOM: u64 = 1 << 30;
/// Why the service gets no GPU although one could be used.
pub const AMD_EXCLUDED: &str = "an AMD card is turned off or too small and cannot be hidden from the runtime: the AI runs on the processor";

/// The PCI addresses of the Vulkan adapters, in Vulkan's order. The application installs it, because
/// the Vulkan enumeration lives above this layer.
pub type VulkanPci = Arc<dyn Fn() -> Vec<Option<String>> + Send + Sync>;

/// The cards the service may see.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Allowed {
    /// `(render node, PCI address)`.
    pub cards: Vec<(String, String)>,
    /// A card could have been used but none is given: the reason, as the user reads it.
    pub notice: Option<&'static str>,
}

impl Allowed {
    fn from(cards: &[AiCard]) -> Self {
        let allowed = |c: &AiCard| c.budgeted && c.pci.is_some() && (c.switched_on || c.vram_total_bytes.is_some_and(|t| t >= MIN_AUTO_VRAM));
        // ROCm is not limited by the two variables, so one excluded AMD card excludes them all
        if cards.iter().any(|c| c.amd && !allowed(c)) {
            return Allowed { cards: Vec::new(), notice: Some(AMD_EXCLUDED) };
        }
        Allowed { cards: cards.iter().filter(|c| allowed(c)).filter_map(|c| Some((c.node.clone(), c.pci.clone()?))).collect(), notice: None }
    }

    /// `--allowed-gpus`.
    pub fn pci_list(&self) -> String {
        self.cards.iter().map(|(_, pci)| pci.as_str()).collect::<Vec<_>>().join(",")
    }

    /// `--vulkan-devices`: the indices of the allowed cards among the Vulkan adapters. A card that
    /// is not found is left out, never widened.
    pub fn vulkan_list(&self, adapters: &[Option<String>]) -> String {
        let listed = |pci: &str| self.cards.iter().any(|(_, p)| p.eq_ignore_ascii_case(pci));
        let indices: Vec<String> = adapters.iter().enumerate().filter(|(_, a)| a.as_deref().is_some_and(listed)).map(|(i, _)| i.to_string()).collect();
        indices.join(",")
    }
}

#[derive(Default)]
pub struct AiGpu {
    vulkan: Option<VulkanPci>,
    /// What the running service was started with.
    started: Option<Allowed>,
    /// The reservation tasks and what each holds.
    tasks: Vec<(String, u64)>,
    /// The project the reservation was made in.
    project: String,
    /// The loaded models.
    models: BTreeSet<String>,
}

impl AiGpu {
    /// Why the running service was given no GPU.
    pub(crate) fn notice(&self) -> Option<&'static str> {
        self.started.as_ref().and_then(|a| a.notice)
    }

    pub fn set_vulkan_pci(&mut self, source: VulkanPci) {
        self.vulkan = Some(source);
    }
}

/// The cards a service started now would be given, and their Vulkan indices.
pub(crate) fn allowed_now(s: &mut Session) -> (Allowed, String) {
    s.tasks.resample();
    let allowed = Allowed::from(&s.tasks.ai_cards().1);
    let adapters = match &s.ai_gpu.vulkan {
        Some(source) if !allowed.cards.is_empty() => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| source())).unwrap_or_default(),
        _ => Vec::new(),
    };
    let vulkan = allowed.vulkan_list(&adapters);
    (allowed, vulkan)
}

/// A service was started with `allowed`: nothing is loaded in it yet.
pub(crate) fn started(s: &mut Session, allowed: Allowed) {
    release(s, Outcome::Cancelled);
    s.ai_gpu.started = Some(allowed);
    s.ai_gpu.models.clear();
}

/// Gives every reserved card back. The caller has made sure the service no longer holds a model.
pub(crate) fn release(s: &mut Session, outcome: Outcome) {
    for (task, _) in std::mem::take(&mut s.ai_gpu.tasks) {
        s.tasks.end(&task, outcome);
    }
}

/// The service is gone: forget what was loaded in it.
pub(crate) fn stopped(s: &mut Session, outcome: Outcome) {
    release(s, outcome);
    s.ai_gpu.started = None;
    s.ai_gpu.models.clear();
}

/// Whether the cards are reserved now.
pub(crate) fn holds_cards(s: &Session) -> bool {
    !s.ai_gpu.tasks.is_empty()
}

/// Keeps the reservation and the service in step: a service that died gives its cards back; a
/// cancelled reservation (the user, a vanished card), a closed project or a changed card list stops
/// the service first and releases after.
pub fn check(s: &mut Session) {
    if s.ai_gpu.started.is_none() && s.ai_gpu.tasks.is_empty() {
        return;
    }
    if !ai_runtime::service_alive() {
        stopped(s, Outcome::Failed);
        return;
    }
    let mut stop = false;
    if !s.ai_gpu.tasks.is_empty() {
        s.tasks.tick();
        stop = s.ai_gpu.project != s.project.project_uuid || s.ai_gpu.tasks.iter().any(|(t, _)| s.tasks.state(t) != Some(State::Running));
    }
    // an inventory that was not fully read changes nothing
    let (complete, cards) = s.tasks.ai_cards();
    if complete && s.ai_gpu.started.as_ref().is_some_and(|a| *a != Allowed::from(&cards)) {
        stop = true;
    }
    if stop {
        ai_runtime::stop_service(s);
    }
}

/// Reserves the cards for `model` before it is loaded: all of them or none. `Some` are the reasons
/// it has to wait; nothing is reserved or queued then.
pub(crate) fn reserve(s: &mut Session, model: &str) -> Result<Option<Vec<String>>> {
    let cards = match &s.ai_gpu.started {
        Some(a) if !a.cards.is_empty() => a.cards.clone(),
        _ => return Ok(None),
    };
    let need = ai_runtime::model_file_bytes(model)?.saturating_add(MODEL_HEADROOM);
    if !s.ai_gpu.tasks.is_empty() {
        if s.ai_gpu.tasks.iter().any(|(_, held)| *held < need) {
            return Err(coded("RESOURCE_REJECTED", "the model does not fit in the GPU memory reserved for the loaded ones: unload them first"));
        }
        return Ok(None);
    }
    let ledger = s.tasks.gpu_ledger();
    let mut grants = Vec::new();
    for (node, _) in &cards {
        let Some(card) = ledger.gpus.iter().find(|g| &g.node == node) else {
            return Err(coded("RESOURCE_REJECTED", format!("the GPU {node} is not available")));
        };
        if card.budget_bytes.is_none_or(|b| b < need) {
            return Err(coded("RESOURCE_REJECTED", format!("the model never fits in the GPU memory of {node}")));
        }
        match card.grantable_bytes {
            Some(free) if free >= need => grants.push((node.clone(), free)),
            Some(_) => return Ok(Some(vec![format!("waiting: the GPU memory of {node} is in use")])),
            None => return Ok(Some(vec![format!("waiting: free GPU memory of {node} cannot be read")])),
        }
    }
    for (node, bytes) in grants {
        let task = s.tasks.new_id(&format!("ai-model/{node}"));
        s.tasks.set_label(&task, &format!("AI model ({node})"));
        let request =
            Request { class: Class::Interactive, ram_bytes: 0, cpu_milli: 0, gpu: Some(GpuRequest { vram_bytes: bytes, node: Some(node), vendor: None }) };
        let admission = s.tasks.admit(&task, |_| request);
        s.ai_gpu.tasks.push((task, bytes));
        match admission {
            Admission::Start => {}
            Admission::Wait(reasons) => {
                release(s, Outcome::Cancelled);
                return Ok(Some(if reasons.is_empty() { vec![describe(&gpu_wait())] } else { reasons }));
            }
            Admission::Refused(why) => {
                release(s, Outcome::Cancelled);
                return Err(coded("RESOURCE_REJECTED", why));
            }
        }
    }
    s.ai_gpu.project = s.project.project_uuid.clone();
    Ok(None)
}

fn gpu_wait() -> cfa4_tasks::manager::WaitReason {
    cfa4_tasks::manager::WaitReason::Unknown { resource: cfa4_tasks::manager::Resource::Vram { node: None } }
}

/// The model is in the service.
pub(crate) fn loaded(s: &mut Session, model: &str) {
    s.ai_gpu.models.insert(model.to_owned());
}

/// A model was unloaded: without any model the cards are free again.
pub(crate) fn unloaded(s: &mut Session, model: &str) {
    s.ai_gpu.models.remove(model);
    load_failed(s);
}

/// The service refused a load; a model loaded before keeps the cards.
pub(crate) fn load_failed(s: &mut Session) {
    if s.ai_gpu.models.is_empty() {
        release(s, Outcome::Succeeded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(node: &str, gb: u64, switched_on: bool, amd: bool, budgeted: bool) -> AiCard {
        AiCard { node: node.into(), pci: Some(format!("0000:{node}:00.0")), vram_total_bytes: Some(gb * 1_000_000_000), switched_on, amd, budgeted }
    }

    #[test]
    fn only_budgeted_cards_that_are_large_or_switched_on_are_allowed() {
        let cards =
            [card("01", 24, false, false, true), card("02", 8, false, false, true), card("03", 8, true, false, true), card("04", 24, true, false, false)];
        let a = Allowed::from(&cards);
        assert_eq!(a.pci_list(), "0000:01:00.0,0000:03:00.0");
        assert_eq!(a.notice, None);
        let adapters = [Some("0000:02:00.0".into()), None, Some("0000:03:00.0".into()), Some("0000:01:00.0".into())];
        assert_eq!(a.vulkan_list(&adapters), "2,3");
        assert_eq!(Allowed::from(&[]), Allowed::default());
    }

    #[test]
    fn an_excluded_amd_card_leaves_no_gpu_at_all() {
        let a = Allowed::from(&[card("01", 24, false, false, true), card("02", 8, false, true, true)]);
        assert_eq!((a.pci_list().as_str(), a.notice), ("", Some(AMD_EXCLUDED)));
        assert_eq!(Allowed::from(&[card("02", 16, false, true, true)]).notice, None);
    }
}
