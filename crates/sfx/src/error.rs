//! Errors of Sound Design rendering, catalogue descriptors and the optional AI Foley hook.

/// A Sound Design, catalogue-descriptor or AI Foley failure. Every variant is recoverable: the
/// caller reports it and keeps running (R2.1).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DesignError {
    #[error("sample rate {0} Hz is not supported (44100, 48000, 88200, 96000 or 176400)")]
    UnsupportedSampleRate(u32),
    #[error("channel count must be 1 (mono) or 2 (stereo)")]
    BadChannelCount,
    #[error("the duration is empty, negative or longer than the render cap")]
    BadDuration,
    #[error("a scene may have at most {0} layers")]
    TooManyLayers(usize),
    #[error("layer `{id}` is invalid: {reason}")]
    BadLayer { id: String, reason: String },
    #[error("a gain, pan, envelope or generator parameter is not a finite number")]
    NonFinite,
    #[error("the catalogue descriptor is invalid: {0}")]
    BadDescriptor(String),
    #[error("AI Foley is offline: no provider is configured and CFA4 does not download models")]
    AiOffline,
    #[error("the AI Foley provider failed: {0}")]
    AiProvider(String),
}
