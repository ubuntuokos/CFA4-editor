//! Optional AI Foley extension point (AC-22, R4.7).
//!
//! The default is **no provider**: [`default_ai_foley_provider`] returns `None`, nothing is
//! downloaded, and no network call is made. Procedural Sound Design stays fully usable (AC-03).
//! A later, separately approved worker may implement [`AiFoleyProvider`]; this crate never
//! fetches a model.

use cfa4_time::Tick;

use crate::error::DesignError;
use crate::generators::{ProceduralKind, render_duration};
use crate::pcm::{PlanarAudio, duration_frames};

/// Request handed to an optional AI Foley provider.
#[derive(Debug, Clone, PartialEq)]
pub struct AiFoleyRequest {
    pub prompt: String,
    pub duration: Tick,
    pub sample_rate: u32,
    pub seed: u64,
}

/// Optional AI Foley backend. Implementations must not download models on their own (R4.7).
pub trait AiFoleyProvider: Send + Sync {
    fn name(&self) -> &str;
    /// `true` when the provider will not run (missing model, user declined, offline mode).
    fn is_offline(&self) -> bool;
    fn synthesize(&self, request: &AiFoleyRequest) -> Result<PlanarAudio, DesignError>;
}

/// Default: no AI Foley provider is configured.
pub fn default_ai_foley_provider() -> Option<Box<dyn AiFoleyProvider>> {
    None
}

/// Explicit offline provider: every call fails with [`DesignError::AiOffline`], zero network.
#[derive(Debug, Default, Clone, Copy)]
pub struct OfflineAiFoley;

impl AiFoleyProvider for OfflineAiFoley {
    fn name(&self) -> &str {
        "offline"
    }

    fn is_offline(&self) -> bool {
        true
    }

    fn synthesize(&self, _request: &AiFoleyRequest) -> Result<PlanarAudio, DesignError> {
        Err(DesignError::AiOffline)
    }
}

/// Use the AI provider when it is present and online; otherwise render `fallback` procedurally.
/// A missing provider, an offline provider or a provider error all take the procedural path so
/// Sound Design stays usable without models (AC-03).
pub fn render_ai_or_procedural(
    request: &AiFoleyRequest,
    provider: Option<&dyn AiFoleyProvider>,
    fallback: &ProceduralKind,
) -> Result<PlanarAudio, DesignError> {
    if let Some(p) = provider
        && !p.is_offline()
        && let Ok(audio) = p.synthesize(request)
    {
        return Ok(audio);
    }
    procedural_fallback(request, fallback)
}

fn procedural_fallback(request: &AiFoleyRequest, fallback: &ProceduralKind) -> Result<PlanarAudio, DesignError> {
    let mono = render_duration(fallback, request.sample_rate, request.duration, request.seed)?;
    let frames = duration_frames(request.duration, request.sample_rate)?;
    let mut audio = PlanarAudio::silence(request.sample_rate, 1, frames)?;
    if let Some(plane) = audio.planes.get_mut(0) {
        for (dst, src) in plane.iter_mut().zip(mono.iter()) {
            *dst = *src;
        }
    }
    audio.sanitize();
    Ok(audio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::ImpactParams;
    use crate::pcm::DEFAULT_SAMPLE_RATE;

    #[test]
    fn default_provider_is_none_and_offline_never_synthesizes() {
        assert!(default_ai_foley_provider().is_none());
        let req = AiFoleyRequest {
            prompt: "gravel footsteps".into(),
            duration: Tick::from_units(4_800, DEFAULT_SAMPLE_RATE as i64),
            sample_rate: DEFAULT_SAMPLE_RATE,
            seed: 3,
        };
        assert_eq!(OfflineAiFoley.synthesize(&req).unwrap_err(), DesignError::AiOffline);
        let audio = render_ai_or_procedural(&req, None, &ProceduralKind::Impact(ImpactParams::default())).unwrap();
        assert_eq!(audio.sample_rate, DEFAULT_SAMPLE_RATE);
        assert!(audio.peak() > 0.0);
        let again = render_ai_or_procedural(&req, Some(&OfflineAiFoley), &ProceduralKind::Impact(ImpactParams::default())).unwrap();
        assert_eq!(audio, again);
    }
}
