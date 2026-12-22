//! The speech-model download descriptor (plan §5.2 V-12, DP-10): `download:hf-openai-whisper`.
//!
//! The Whisper model files (`cfa4_speech::models`) are fetched by the confined `cfa4-fetch`
//! process from OpenAI's own Hugging Face repositories. This descriptor is the one source of the
//! hosts that download may reach; the engine passes its `allowed_hosts` to the request.
//!
//! [nyitott] The Hugging Face CDN / redirect hosts that `huggingface.co/…/resolve/…` sends a
//! client to are not listed: per plan §5.2 and DP-10 they are only added after a manual, labelled
//! run against the real service (not CI). Until then a redirect off `huggingface.co` is refused.

use crate::descriptor::{DescriptorError, ProviderDescriptor, validate_descriptor};

/// The descriptor id.
pub const HF_OPENAI_WHISPER_ID: &str = "download:hf-openai-whisper";

/// The descriptor text (schema 1). The licence fields restate `cfa4_speech::models`.
pub const HF_OPENAI_WHISPER_DESCRIPTOR: &str = r#"schema = 1
id = "download:hf-openai-whisper"
name = "OpenAI Whisper models (Hugging Face)"
kinds = ["download"]
# [nyitott] CDN / redirect hosts: only after a manual, labelled network run (plan §5.2, DP-10)
allowed_hosts = ["huggingface.co"]
tos_source = "https://huggingface.co/openai/whisper-small"
tos_date = "2026-12-13"
tos_permits = ["download"]
tos_quote = "license: apache-2.0"
legal_gate = "DP-10, CFA4-VIDEO-EXTERNAL-SOURCES-001 FINAL-1.0 (2026-12-13)"
licence_note = "Whisper code and weights: MIT (github.com/openai/whisper); the safetensors files OpenAI publishes on huggingface.co/openai/whisper-* are labelled Apache-2.0."
"#;

/// The validated `download:hf-openai-whisper` descriptor.
pub fn hf_openai_whisper() -> Result<ProviderDescriptor, Vec<DescriptorError>> {
    validate_descriptor(HF_OPENAI_WHISPER_DESCRIPTOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whisper_descriptor_is_valid_and_names_huggingface() {
        let d = hf_openai_whisper().unwrap();
        assert_eq!(d.id, HF_OPENAI_WHISPER_ID);
        assert_eq!(d.schema, 1);
        assert_eq!(d.kinds, vec!["download".to_string()]);
        assert!(!d.allowed_hosts.is_empty());
        assert!(d.allowed_hosts.contains(&"huggingface.co".to_string()));
    }
}
