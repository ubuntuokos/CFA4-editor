//! Structured catalogue entries and a `pgvector`-ready search descriptor (AC-22).
//!
//! This is a contract for later `cfa4-mi` / PostgreSQL indexing. It does **not** open a database
//! and does **not** run SQL migrations. Embedding length and version travel with the descriptor
//! so an indexer can store the vector without guessing.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::error::DesignError;
use crate::limits::{MAX_TAGS, MAX_TEXT};
use crate::manifest::Entry;
use crate::pcm::PlanarAudio;

/// Maximum embedding length accepted by the descriptor (hostile input cap).
pub const MAX_EMBEDDING_DIM: usize = 4_096;
/// Search hits returned at most.
pub const MAX_SEARCH_HITS: usize = 200;

/// Coarse Sound Design category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SfxCategory {
    Foley,
    Nature,
    Machine,
    Vehicle,
    Other,
}

/// Loudness and cheap spectral features of a rendered or analysed buffer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpectralFeatures {
    pub rms: f32,
    pub peak: f32,
    pub zero_crossing_rate: f32,
    pub spectral_centroid_hz: f32,
}

/// Optional embedding metadata for `cfa4-mi` / `pgvector`. The vector itself may be omitted
/// when only the contract (dimension + version) is known.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmbeddingMeta {
    pub dim: u32,
    pub version: String,
    #[serde(default)]
    pub vector: Option<Vec<f32>>,
}

/// Searchable description of one sound (file or procedural).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioSearchDescriptor {
    pub category: SfxCategory,
    pub tags: Vec<String>,
    pub duration: Tick,
    pub features: SpectralFeatures,
    #[serde(default)]
    pub embedding: Option<EmbeddingMeta>,
}

/// Catalogue row used by Sound Design search. File-backed rows can be built from [`Entry`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SfxCatalogEntry {
    pub id: String,
    pub name: String,
    pub descriptor: AudioSearchDescriptor,
    #[serde(default)]
    pub license_spdx: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

/// Query over [`SfxCatalogEntry`] rows. Text, category, tag and duration always work offline.
/// When `embedding` is set, hits that carry a matching vector are ranked by cosine similarity.
#[derive(Debug, Clone, Default)]
pub struct CatalogQuery {
    pub text: Option<String>,
    pub category: Option<SfxCategory>,
    pub tag: Option<String>,
    pub min_duration: Option<Tick>,
    pub max_duration: Option<Tick>,
    pub embedding: Option<Vec<f32>>,
    pub limit: usize,
}

impl SfxCatalogEntry {
    /// Build a search row from a file-catalogue [`Entry`] plus measured duration and features.
    pub fn from_file_entry(entry: &Entry, duration: Tick, features: SpectralFeatures, category: SfxCategory) -> Self {
        Self {
            id: entry.id.clone(),
            name: entry.name.clone(),
            descriptor: AudioSearchDescriptor { category, tags: entry.tags.clone(), duration, features, embedding: None },
            license_spdx: Some(entry.license.spdx.clone()),
            source: Some(entry.license.source.clone()),
        }
    }

    /// Build a search row from a procedural render.
    pub fn from_procedural(id: impl Into<String>, name: impl Into<String>, kind: &crate::generators::ProceduralKind, audio: &PlanarAudio) -> Self {
        let id = id.into();
        Self {
            name: name.into(),
            descriptor: AudioSearchDescriptor {
                category: kind.category(),
                tags: vec![kind.tag().to_string(), "procedural".into()],
                duration: audio.duration(),
                features: analyze_features(audio),
                embedding: None,
            },
            license_spdx: Some("GPL-3.0-or-later".into()),
            source: Some("cfa4-sfx procedural".into()),
            id,
        }
    }
}

/// Measure RMS, peak, zero-crossing rate and a bounded spectral centroid.
pub fn analyze_features(audio: &PlanarAudio) -> SpectralFeatures {
    let rms = audio.rms();
    let peak = audio.peak();
    let plane = audio.planes.first().map(Vec::as_slice).unwrap_or(&[]);
    let zcr = zero_crossing_rate(plane);
    let centroid = spectral_centroid_hz(plane, audio.sample_rate);
    SpectralFeatures { rms, peak, zero_crossing_rate: zcr, spectral_centroid_hz: centroid }
}

fn zero_crossing_rate(samples: &[f32]) -> f32 {
    if samples.len() < 2 {
        return 0.0;
    }
    let mut zc = 0usize;
    for w in samples.windows(2) {
        let a = w.first().copied().unwrap_or(0.0);
        let b = w.get(1).copied().unwrap_or(0.0);
        if a == 0.0 || b == 0.0 {
            continue;
        }
        if a.is_sign_positive() != b.is_sign_positive() {
            zc = zc.saturating_add(1);
        }
    }
    zc as f32 / (samples.len() - 1) as f32
}

fn spectral_centroid_hz(samples: &[f32], sample_rate: u32) -> f32 {
    let n = samples.len().min(512);
    if n < 8 || sample_rate == 0 {
        return 0.0;
    }
    let mut mag_sum = 0.0f64;
    let mut weighted = 0.0f64;
    let bins = n / 2;
    for k in 1..bins {
        let mut re = 0.0f64;
        let mut im = 0.0f64;
        for (i, &s) in samples.iter().take(n).enumerate() {
            if !s.is_finite() {
                continue;
            }
            let ang = -2.0 * std::f64::consts::PI * (k as f64) * (i as f64) / (n as f64);
            re += f64::from(s) * ang.cos();
            im += f64::from(s) * ang.sin();
        }
        let mag = (re * re + im * im).sqrt();
        let freq = (k as f64) * f64::from(sample_rate) / (n as f64);
        mag_sum += mag;
        weighted += mag * freq;
    }
    if mag_sum <= 0.0 { 0.0 } else { (weighted / mag_sum) as f32 }
}

/// Samples per analysis window of [`SoundProfile::measure`].
const PROFILE_WINDOW: usize = 512;
/// Windows spread over the analysed audio for the spectral centroid.
const PROFILE_WINDOWS: usize = 16;

/// Acoustic profile of one sound, for "sounds like this one" (plan 5.3): no model, no database,
/// deterministic. Five features on fixed scales, so a distance does not depend on what else is in
/// the catalogue. It is a ranking, not a probability.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundProfile([f32; 5]);

impl SoundProfile {
    /// `mono` is the start of the sound (the caller bounds it); `duration` is the whole sound's.
    pub fn measure(mono: &[f32], sample_rate: u32, duration: Tick) -> Self {
        let clean = |v: f32| if v.is_finite() { v.clamp(-8.0, 8.0) } else { 0.0 };
        let mut sum = 0.0f64;
        let mut peak = 0.0f32;
        for &s in mono {
            let s = clean(s);
            sum += f64::from(s) * f64::from(s);
            peak = peak.max(s.abs());
        }
        let rms = if mono.is_empty() { 0.0 } else { (sum / mono.len() as f64).sqrt() as f32 };
        // the centroid of windows spread over the sound, each weighted by its energy: the first
        // window alone is often silence or only the attack
        let step = (mono.len() / PROFILE_WINDOWS).max(PROFILE_WINDOW);
        let (mut weighted, mut weight) = (0.0f64, 0.0f64);
        for window in mono.chunks(step).take(PROFILE_WINDOWS) {
            let window = window.get(..PROFILE_WINDOW).unwrap_or(window);
            let energy: f64 = window.iter().map(|&s| f64::from(clean(s)).powi(2)).sum();
            weighted += energy * f64::from(spectral_centroid_hz(window, sample_rate));
            weight += energy;
        }
        let centroid = if weight > 0.0 { (weighted / weight) as f32 } else { 0.0 };
        let db = |v: f32| 20.0 * v.max(1e-6).log10();
        let seconds = (duration.0.max(0) as f64 / Tick::from_units(1, 1).0 as f64) as f32;
        Self([
            seconds.max(0.01).log2() / 2.0,  // one unit: four times as long
            db(rms) / 12.0,                  // one unit: 12 dB
            (db(peak) - db(rms)) / 6.0,      // one unit: 6 dB of crest factor (percussive or steady)
            centroid.max(20.0).log2(),       // one unit: one octave
            zero_crossing_rate(mono) * 10.0, // one unit: a tenth of the samples (noisiness)
        ])
    }

    /// Euclidean distance: 0 for the same features, larger is less alike.
    pub fn distance(&self, other: &Self) -> f32 {
        self.0.iter().zip(other.0.iter()).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt()
    }
}

/// Validate descriptor caps (R2.4).
pub fn check_descriptor(d: &AudioSearchDescriptor) -> Result<(), DesignError> {
    if d.tags.len() > MAX_TAGS || d.tags.iter().any(|t| t.trim().is_empty() || t.chars().count() > MAX_TEXT) {
        return Err(DesignError::BadDescriptor("too many tags, or an empty or too long tag".into()));
    }
    if d.duration.0 < 0 {
        return Err(DesignError::BadDescriptor("duration must be a non-negative tick".into()));
    }
    if !d.features.rms.is_finite() || !d.features.peak.is_finite() || !d.features.zero_crossing_rate.is_finite() || !d.features.spectral_centroid_hz.is_finite()
    {
        return Err(DesignError::NonFinite);
    }
    if let Some(e) = &d.embedding {
        if e.dim == 0 || e.dim as usize > MAX_EMBEDDING_DIM {
            return Err(DesignError::BadDescriptor("embedding dim is 0 or above the cap".into()));
        }
        if e.version.trim().is_empty() || e.version.chars().count() > MAX_TEXT {
            return Err(DesignError::BadDescriptor("embedding version is empty or too long".into()));
        }
        if let Some(v) = &e.vector {
            if v.len() != e.dim as usize {
                return Err(DesignError::BadDescriptor("embedding vector length does not match dim".into()));
            }
            if v.iter().any(|x| !x.is_finite()) {
                return Err(DesignError::NonFinite);
            }
        }
    }
    Ok(())
}

/// Filter and optionally rank catalogue rows. Offline, no database.
pub fn search_catalog<'a>(entries: &'a [SfxCatalogEntry], query: &CatalogQuery) -> Vec<&'a SfxCatalogEntry> {
    let words: Vec<String> = query.text.as_deref().unwrap_or("").split_whitespace().map(str::to_lowercase).collect();
    let tag = query.tag.as_deref().map(str::to_lowercase);
    let mut hits: Vec<&SfxCatalogEntry> = entries
        .iter()
        .filter(|e| {
            if check_descriptor(&e.descriptor).is_err() {
                return false;
            }
            if let Some(cat) = query.category
                && e.descriptor.category != cat
            {
                return false;
            }
            if let Some(t) = &tag
                && !e.descriptor.tags.iter().any(|x| x.to_lowercase() == *t)
            {
                return false;
            }
            if let Some(min) = query.min_duration
                && e.descriptor.duration < min
            {
                return false;
            }
            if let Some(max) = query.max_duration
                && e.descriptor.duration > max
            {
                return false;
            }
            if !words.is_empty() {
                let hay = format!("{} {} {}", e.id, e.name, e.descriptor.tags.join(" ")).to_lowercase();
                if !words.iter().all(|w| hay.contains(w.as_str())) {
                    return false;
                }
            }
            true
        })
        .collect();

    if let Some(qvec) = &query.embedding {
        hits.sort_by(|a, b| {
            let sa = cosine(qvec, a.descriptor.embedding.as_ref().and_then(|e| e.vector.as_deref()));
            let sb = cosine(qvec, b.descriptor.embedding.as_ref().and_then(|e| e.vector.as_deref()));
            sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.id.cmp(&b.id))
        });
    } else {
        hits.sort_by(|a, b| a.id.cmp(&b.id));
    }
    let limit = if query.limit == 0 { MAX_SEARCH_HITS } else { query.limit.min(MAX_SEARCH_HITS) };
    hits.truncate(limit);
    hits
}

fn cosine(query: &[f32], other: Option<&[f32]>) -> f32 {
    let Some(other) = other else {
        return -1.0;
    };
    if query.len() != other.len() || query.is_empty() {
        return -1.0;
    }
    let mut dot = 0.0f64;
    let mut nq = 0.0f64;
    let mut no = 0.0f64;
    for (a, b) in query.iter().zip(other.iter()) {
        if !a.is_finite() || !b.is_finite() {
            return -1.0;
        }
        dot += f64::from(*a) * f64::from(*b);
        nq += f64::from(*a) * f64::from(*a);
        no += f64::from(*b) * f64::from(*b);
    }
    let den = nq.sqrt() * no.sqrt();
    if den <= 0.0 { 0.0 } else { (dot / den) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::{ProceduralKind, WindParams};
    use crate::pcm::PlanarAudio;

    fn entry(id: &str, cat: SfxCategory, tags: &[&str], ms: i64, embed: Option<Vec<f32>>) -> SfxCatalogEntry {
        SfxCatalogEntry {
            id: id.into(),
            name: format!("Sound {id}"),
            descriptor: AudioSearchDescriptor {
                category: cat,
                tags: tags.iter().map(|t| (*t).to_string()).collect(),
                duration: Tick::from_units(ms, 1_000),
                features: SpectralFeatures { rms: 0.1, peak: 0.4, zero_crossing_rate: 0.2, spectral_centroid_hz: 800.0 },
                embedding: embed.map(|v| EmbeddingMeta { dim: v.len() as u32, version: "test-1".into(), vector: Some(v) }),
            },
            license_spdx: None,
            source: None,
        }
    }

    #[test]
    fn search_filters_category_tag_duration_and_ranks_embeddings() {
        let entries = vec![
            entry("rain-1", SfxCategory::Nature, &["rain"], 2_000, Some(vec![1.0, 0.0])),
            entry("step-1", SfxCategory::Foley, &["footstep"], 400, Some(vec![0.0, 1.0])),
            entry("wind-1", SfxCategory::Nature, &["wind"], 5_000, Some(vec![0.9, 0.1])),
        ];
        let q = CatalogQuery { category: Some(SfxCategory::Nature), limit: 10, ..CatalogQuery::default() };
        let hits = search_catalog(&entries, &q);
        assert_eq!(hits.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["rain-1", "wind-1"]);

        let q = CatalogQuery { tag: Some("FOOTSTEP".into()), limit: 10, ..CatalogQuery::default() };
        assert_eq!(search_catalog(&entries, &q).len(), 1);

        let q = CatalogQuery { max_duration: Some(Tick::from_units(500, 1_000)), limit: 10, ..CatalogQuery::default() };
        assert_eq!(search_catalog(&entries, &q)[0].id, "step-1");

        let q = CatalogQuery { embedding: Some(vec![1.0, 0.0]), limit: 2, ..CatalogQuery::default() };
        let ranked = search_catalog(&entries, &q);
        assert_eq!(ranked[0].id, "rain-1");
        assert_eq!(ranked[1].id, "wind-1");
    }

    #[test]
    fn sound_profile_ranks_the_closer_sound_first_and_takes_hostile_samples() {
        let tone = |hz: f32, amp: f32, n: usize| (0..n).map(|i| amp * (i as f32 * hz * std::f32::consts::TAU / 48_000.0).sin()).collect::<Vec<_>>();
        let second = Tick::from_units(1, 1);
        let low = SoundProfile::measure(&tone(200.0, 0.5, 48_000), 48_000, second);
        let near = SoundProfile::measure(&tone(240.0, 0.5, 48_000), 48_000, second);
        let high = SoundProfile::measure(&tone(6_000.0, 0.5, 48_000), 48_000, second);
        assert_eq!(low.distance(&low), 0.0);
        assert!(low.distance(&near) < low.distance(&high), "{} {}", low.distance(&near), low.distance(&high));
        for mono in [&[][..], &[f32::NAN, f32::INFINITY, -1e30][..], &[0.0; 7][..]] {
            assert!(low.distance(&SoundProfile::measure(mono, 0, Tick(i64::MIN))).is_finite());
        }
    }

    #[test]
    fn procedural_entry_carries_tick_duration_and_features() {
        let audio = PlanarAudio::silence(48_000, 1, 480).unwrap();
        let row = SfxCatalogEntry::from_procedural("wind-a", "Wind A", &ProceduralKind::Wind(WindParams::default()), &audio);
        assert_eq!(row.descriptor.category, SfxCategory::Nature);
        assert_eq!(row.descriptor.duration, audio.duration());
        assert!(check_descriptor(&row.descriptor).is_ok());
    }

    #[test]
    fn mismatched_embedding_is_rejected() {
        let mut d = entry("x", SfxCategory::Other, &["x"], 100, None).descriptor;
        d.embedding = Some(EmbeddingMeta { dim: 3, version: "v".into(), vector: Some(vec![1.0, 2.0]) });
        assert!(check_descriptor(&d).is_err());
    }
}
