use crate::{
    AlphaMode, BackendKind, ChannelSemantic, ColorSpace, Error, FallbackFormat, MAX_DIMENSION, MAX_ITEMS, MAX_URI_BYTES, Manifest, MipMode, NormalConvention,
    ParamValue, SCHEMA_VERSION, Violation, ViolationCode,
};
use std::collections::{BTreeMap, BTreeSet};

/// Most violations reported; a hostile manifest cannot make the report itself large.
const MAX_VIOLATIONS: usize = 64;

struct Out(Vec<Violation>);

impl Out {
    fn add(&mut self, code: ViolationCode, path: impl Into<String>, message: impl Into<String>) {
        if self.0.len() < MAX_VIOLATIONS {
            self.0.push(Violation { code, path: path.into(), message: message.into() });
        }
    }
}

/// True for 64 lowercase hex digits.
pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_commit_hex(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Stable identifier: `[A-Za-z0-9][A-Za-z0-9._:-]{0,127}`.
fn is_id(s: &str) -> bool {
    let mut it = s.bytes();
    let Some(first) = it.next() else { return false };
    s.len() <= 128 && first.is_ascii_alphanumeric() && it.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

/// Backend id: lowercase `[a-z0-9][a-z0-9._-]{0,63}`.
fn is_backend_id(s: &str) -> bool {
    let mut it = s.bytes();
    let Some(first) = it.next() else { return false };
    s.len() <= 64
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && it.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
}

/// A managed relative path: no scheme, no drive, no absolute root, no `.` / `..` / empty segment,
/// no backslash or control character, within [`MAX_URI_BYTES`].
pub fn is_safe_relative_uri(s: &str) -> bool {
    if s.is_empty() || s.len() > MAX_URI_BYTES || s.starts_with('/') {
        return false;
    }
    if s.bytes().any(|b| b < 0x20 || b == 0x7f || b == b'\\' || b == b':') {
        return false;
    }
    s.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn short_text(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}

fn count(out: &mut Out, path: &str, len: usize, min: usize) {
    if len < min || len > MAX_ITEMS {
        out.add(ViolationCode::Count, path, format!("{len} entries, expected {min}..={MAX_ITEMS}"));
    }
}

fn dim(out: &mut Out, path: &str, v: u32) {
    if v == 0 || v > MAX_DIMENSION {
        out.add(ViolationCode::Dimension, path, format!("{v} is outside 1..={MAX_DIMENSION}"));
    }
}

/// Floor of log2 for a positive number, as a count of mip levels (`max(w, h)` → levels).
fn max_mip_levels(w: u32, h: u32) -> u32 {
    let m = w.max(h).max(1);
    32 - m.leading_zeros()
}

/// Checks every rule of schema version 2 and reports all violations (bounded).
pub fn validate(m: &Manifest) -> Result<(), Error> {
    let mut out = Out(Vec::new());
    if m.schema_version != SCHEMA_VERSION {
        out.add(ViolationCode::SchemaVersion, "/schema_version", format!("{} is not {SCHEMA_VERSION}", m.schema_version));
    }
    for (path, id) in [("/material_id", &m.material_id), ("/texture_set_id", &m.texture_set_id)] {
        if !is_id(id) {
            out.add(ViolationCode::BadId, path, "expected [A-Za-z0-9][A-Za-z0-9._:-]{0,127}");
        }
    }

    // Sources.
    count(&mut out, "/source_assets", m.source_assets.len(), 1);
    let mut ids = BTreeSet::new();
    for (i, s) in m.source_assets.iter().enumerate().take(MAX_ITEMS) {
        if !is_id(&s.asset_id) {
            out.add(ViolationCode::BadId, format!("/source_assets/{i}/asset_id"), "bad identifier");
        } else if !ids.insert(s.asset_id.as_str()) {
            out.add(ViolationCode::Duplicate, format!("/source_assets/{i}/asset_id"), "duplicate asset_id");
        }
        if !is_sha256_hex(&s.sha256) {
            out.add(ViolationCode::BadHash, format!("/source_assets/{i}/sha256"), "expected 64 lowercase hex digits");
        }
        dim(&mut out, &format!("/source_assets/{i}/width"), s.width);
        dim(&mut out, &format!("/source_assets/{i}/height"), s.height);
    }

    // Channels.
    count(&mut out, "/channel_semantics", m.channel_semantics.len(), 1);
    let mut seen: BTreeSet<ChannelSemantic> = BTreeSet::new();
    let mut slots = BTreeSet::new();
    for (i, c) in m.channel_semantics.iter().enumerate().take(MAX_ITEMS) {
        if !seen.insert(c.semantic) {
            out.add(ViolationCode::Duplicate, format!("/channel_semantics/{i}/semantic"), "a semantic can be bound once");
        }
        let in_range = usize::try_from(c.source_index).is_ok_and(|ix| ix < m.source_assets.len());
        if !in_range {
            out.add(ViolationCode::OutOfRange, format!("/channel_semantics/{i}/source_index"), "no such source asset");
        }
        if c.source_channel > 3 {
            out.add(ViolationCode::OutOfRange, format!("/channel_semantics/{i}/source_channel"), "expected 0..=3");
        }
        if !slots.insert((c.source_index, c.source_channel)) {
            out.add(ViolationCode::Duplicate, format!("/channel_semantics/{i}"), "this source channel already feeds another semantic");
        }
        let want = if c.semantic.is_colour() { ColorSpace::Srgb } else { ColorSpace::Linear };
        if c.color_space != want {
            out.add(ViolationCode::ColorSpace, format!("/channel_semantics/{i}/color_space"), format!("{:?} must be {want:?}", c.semantic));
        }
    }
    let has_normal = seen.contains(&ChannelSemantic::Normal);
    if has_normal == (m.normal_map_convention == NormalConvention::NotApplicable) {
        out.add(ViolationCode::NormalConvention, "/normal_map_convention", "must be open_gl or direct_x exactly when a normal channel exists");
    }
    let has_opacity = seen.contains(&ChannelSemantic::Opacity);
    if has_opacity == (m.alpha_mode == AlphaMode::None) {
        out.add(ViolationCode::AlphaMode, "/alpha_mode", "must be straight or premultiplied exactly when an opacity channel exists");
    }

    // Size and mips.
    dim(&mut out, "/dimensions/width", m.dimensions.width);
    dim(&mut out, "/dimensions/height", m.dimensions.height);
    match (m.mip_policy.mode, m.mip_policy.count) {
        (MipMode::Count, Some(n)) => {
            let max = max_mip_levels(m.dimensions.width, m.dimensions.height);
            if n == 0 || n > max {
                out.add(ViolationCode::MipPolicy, "/mip_policy/count", format!("{n} is outside 1..={max} for this size"));
            }
        }
        (MipMode::Count, None) => out.add(ViolationCode::MipPolicy, "/mip_policy/count", "mode count needs a count"),
        (_, Some(_)) => out.add(ViolationCode::MipPolicy, "/mip_policy/count", "a count is only allowed with mode count"),
        (_, None) => {}
    }

    // Backend, parameters, payload.
    if !is_backend_id(&m.backend_id) {
        out.add(ViolationCode::BadId, "/backend_id", "expected [a-z0-9][a-z0-9._-]{0,63}");
    }
    if !short_text(&m.backend_version, 64) {
        out.add(ViolationCode::BadText, "/backend_version", "expected 1..=64 characters, no control characters");
    }
    if m.encoder_parameters.len() > MAX_ITEMS {
        out.add(ViolationCode::Count, "/encoder_parameters", format!("{} entries, at most {MAX_ITEMS}", m.encoder_parameters.len()));
    }
    for (k, v) in m.encoder_parameters.iter().take(MAX_ITEMS) {
        if !is_backend_id(k) && !is_id(k) {
            out.add(ViolationCode::BadText, format!("/encoder_parameters/{k}"), "bad parameter name");
        }
        match v {
            ParamValue::Float(f) if !f.is_finite() => out.add(ViolationCode::NotFinite, format!("/encoder_parameters/{k}"), "float must be finite"),
            ParamValue::Text(t) if !short_text(t, 256) && !t.is_empty() => {
                out.add(ViolationCode::BadText, format!("/encoder_parameters/{k}"), "text too long or has control characters")
            }
            _ => {}
        }
    }
    if !is_safe_relative_uri(&m.payload_uri) {
        out.add(ViolationCode::BadUri, "/payload_uri", "expected a managed relative path");
    }
    if !is_sha256_hex(&m.payload_hash) {
        out.add(ViolationCode::BadHash, "/payload_hash", "expected 64 lowercase hex digits");
    }

    // Payload files (schema version 2).
    count(&mut out, "/textures", m.textures.len(), 1);
    let mut uris: BTreeSet<&str> = BTreeSet::new();
    let mut covered: BTreeSet<u32> = BTreeSet::new();
    let mut whole_set = 0usize;
    for (i, t) in m.textures.iter().enumerate().take(MAX_ITEMS) {
        match (t.source_index, t.covers_all_sources) {
            (None, true) => whole_set += 1,
            (Some(ix), false) => {
                if usize::try_from(ix).is_ok_and(|ix| ix < m.source_assets.len()) {
                    if !covered.insert(ix) {
                        out.add(ViolationCode::Duplicate, format!("/textures/{i}/source_index"), "this source already has a payload");
                    }
                } else {
                    out.add(ViolationCode::OutOfRange, format!("/textures/{i}/source_index"), "no such source asset");
                }
            }
            _ => out.add(ViolationCode::Inconsistent, format!("/textures/{i}"), "exactly one of source_index and covers_all_sources"),
        }
        if !is_backend_id(&t.format) {
            out.add(ViolationCode::BadText, format!("/textures/{i}/format"), "expected [a-z0-9][a-z0-9._-]{0,63}");
        }
        if !is_safe_relative_uri(&t.payload_uri) {
            out.add(ViolationCode::BadUri, format!("/textures/{i}/payload_uri"), "expected a managed relative path");
        } else if !uris.insert(t.payload_uri.as_str()) {
            out.add(ViolationCode::Duplicate, format!("/textures/{i}/payload_uri"), "two payloads cannot share a path");
        }
        if !is_sha256_hex(&t.payload_hash) {
            out.add(ViolationCode::BadHash, format!("/textures/{i}/payload_hash"), "expected 64 lowercase hex digits");
        }
    }
    let neural = m.backend_kind == BackendKind::Neural;
    if whole_set > 0 && whole_set != m.textures.len() {
        out.add(ViolationCode::Inconsistent, "/textures", "a payload covering the whole set cannot be mixed with per-source payloads");
    }
    if whole_set > 1 && !neural {
        out.add(ViolationCode::Inconsistent, "/textures", "only a neural backend writes several files for the whole set");
    }
    if neural && whole_set == 0 {
        out.add(ViolationCode::Inconsistent, "/textures", "a neural backend writes payloads covering the whole set");
    }
    // Roles (schema version 3): only on whole-set payloads, required and distinct when there are several.
    let mut roles = BTreeSet::new();
    for (i, t) in m.textures.iter().enumerate().take(MAX_ITEMS) {
        match t.role {
            Some(_) if !t.covers_all_sources => {
                out.add(ViolationCode::Inconsistent, format!("/textures/{i}/role"), "a role belongs to a whole-set payload");
            }
            Some(r) => {
                if !roles.insert(r) {
                    out.add(ViolationCode::Duplicate, format!("/textures/{i}/role"), "two payloads cannot share a role");
                }
            }
            None if t.covers_all_sources && whole_set > 1 => {
                out.add(ViolationCode::Inconsistent, format!("/textures/{i}/role"), "several whole-set payloads need a role each");
            }
            None => {}
        }
    }
    if whole_set == 0 {
        for (i, c) in m.channel_semantics.iter().enumerate().take(MAX_ITEMS) {
            if !covered.contains(&c.source_index) {
                out.add(ViolationCode::Inconsistent, format!("/channel_semantics/{i}/source_index"), "no payload for the source this channel reads");
            }
        }
    }
    if let Some(first) = m.textures.first()
        && (first.payload_uri != m.payload_uri || first.payload_hash != m.payload_hash)
    {
        out.add(ViolationCode::Inconsistent, "/payload_uri", "payload_uri and payload_hash must equal the first textures entry");
    }

    // Runtime.
    if m.runtime_requirements.gpu_features.len() > MAX_ITEMS {
        out.add(ViolationCode::Count, "/runtime_requirements/gpu_features", "too many features");
    }
    for (i, f) in m.runtime_requirements.gpu_features.iter().enumerate().take(MAX_ITEMS) {
        if !short_text(f, 64) || f.contains(char::is_whitespace) {
            out.add(ViolationCode::BadText, format!("/runtime_requirements/gpu_features/{i}"), "expected a feature name");
        }
    }

    // Fallbacks (mandatory for neural backends).
    if m.fallback_variants.len() > MAX_ITEMS {
        out.add(ViolationCode::Count, "/fallback_variants", "too many fallback variants");
    }
    if neural && m.fallback_variants.is_empty() {
        out.add(ViolationCode::MissingFallback, "/fallback_variants", "a neural payload needs at least one validated conventional fallback");
    }
    // Per format: either one whole-set variant or one per source, never both, no source twice (schema version 3).
    let mut by_format: BTreeMap<FallbackFormat, (bool, BTreeSet<u32>)> = BTreeMap::new();
    let mut fb_ok = true;
    for (i, f) in m.fallback_variants.iter().enumerate().take(MAX_ITEMS) {
        let entry = by_format.entry(f.format).or_default();
        match f.source_index {
            None => {
                if entry.0 || !entry.1.is_empty() {
                    fb_ok = false;
                    out.add(
                        ViolationCode::Duplicate,
                        format!("/fallback_variants/{i}"),
                        "this format already has a variant for the whole set or for some sources",
                    );
                }
                entry.0 = true;
            }
            Some(ix) if usize::try_from(ix).is_ok_and(|ix| ix < m.source_assets.len()) => {
                if entry.0 || !entry.1.insert(ix) {
                    fb_ok = false;
                    out.add(ViolationCode::Duplicate, format!("/fallback_variants/{i}/source_index"), "this source already has a variant of this format");
                }
            }
            Some(_) => {
                fb_ok = false;
                out.add(ViolationCode::OutOfRange, format!("/fallback_variants/{i}/source_index"), "no such source asset");
            }
        }
    }
    // A neural payload covers every source, so some fallback format must cover every source too.
    if neural && fb_ok && !m.fallback_variants.is_empty() {
        let n = m.source_assets.len();
        let complete = by_format.values().any(|(whole, per)| *whole || (n > 0 && per.len() == n));
        if !complete {
            out.add(ViolationCode::MissingFallback, "/fallback_variants", "no fallback format covers every source asset");
        }
    }
    for (i, f) in m.fallback_variants.iter().enumerate().take(MAX_ITEMS) {
        if !is_safe_relative_uri(&f.payload_uri) {
            out.add(ViolationCode::BadUri, format!("/fallback_variants/{i}/payload_uri"), "expected a managed relative path");
        } else if f.payload_uri == m.payload_uri || uris.contains(f.payload_uri.as_str()) {
            out.add(ViolationCode::Duplicate, format!("/fallback_variants/{i}/payload_uri"), "a fallback cannot be the primary payload");
        }
        if !is_sha256_hex(&f.payload_hash) {
            out.add(ViolationCode::BadHash, format!("/fallback_variants/{i}/payload_hash"), "expected 64 lowercase hex digits");
        }
    }

    // Quality.
    for (sem, c) in &m.quality_metrics.channels {
        if !seen.contains(sem) {
            out.add(ViolationCode::UnknownChannel, format!("/quality_metrics/channels/{sem:?}"), "metric for a channel the set does not have");
        }
        for (name, v, lo, hi) in [("psnr_db", c.psnr_db, 0.0, f64::MAX), ("ssim", c.ssim, 0.0, 1.0), ("delta_e", c.delta_e, 0.0, f64::MAX)] {
            if let Some(v) = v {
                if !v.is_finite() {
                    out.add(ViolationCode::NotFinite, format!("/quality_metrics/channels/{sem:?}/{name}"), "metric must be finite");
                } else if v < lo || v > hi {
                    out.add(ViolationCode::OutOfRange, format!("/quality_metrics/channels/{sem:?}/{name}"), format!("{v} is outside {lo}..={hi}"));
                }
            }
        }
    }

    // Provenance.
    if !short_text(&m.provenance.tool, 128) {
        out.add(ViolationCode::BadText, "/provenance/tool", "expected 1..=128 characters, no control characters");
    }
    if m.provenance.donor_commit.as_deref().is_some_and(|c| !is_commit_hex(c)) {
        out.add(ViolationCode::BadHash, "/provenance/donor_commit", "expected 40 lowercase hex digits");
    }

    if out.0.is_empty() { Ok(()) } else { Err(Error::Invalid(out.0)) }
}
