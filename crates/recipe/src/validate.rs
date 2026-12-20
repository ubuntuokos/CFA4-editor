//! Semantic rules on a parsed recipe: ranges, ordering, references, licence and the determinism
//! rule (G-8). `validate` returns the first problem as a [`RecipeError`] with the field path.

use std::collections::{BTreeMap, BTreeSet};

use cfa4_time::Tick;

use crate::error::{ErrorClass, RecipeError};
use crate::limits::*;
use crate::schema::*;

/// Licences a recipe may carry: open, GPL-3.0-or-later-compatible, no non-commercial or
/// share-alike-incompatible terms (rules R3.2, R3.4, R4.2, R4.3). `LicenseRef-CFA4-Own` marks work
/// made for CFA4 under the project licence.
pub const ALLOWED_LICENSES: &[&str] = &["CC0-1.0", "MIT", "Apache-2.0", "BSD-3-Clause", "CC-BY-4.0", "GPL-3.0-or-later", "LicenseRef-CFA4-Own"];

/// Licences that require attribution text.
const NEEDS_ATTRIBUTION: &[&str] = &["MIT", "Apache-2.0", "BSD-3-Clause", "CC-BY-4.0"];

fn sem(code: &'static str, msg: impl Into<String>, path: impl Into<String>) -> RecipeError {
    RecipeError::new(ErrorClass::Semantic, code, msg).at(path)
}

fn is_slug(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else { return false };
    s.chars().count() <= MAX_SLUG_CHARS
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == '.')
}

fn clean_text(s: &str, max_chars: usize, field: &str, empty_ok: bool) -> Result<(), RecipeError> {
    if !empty_ok && s.trim().is_empty() {
        return Err(sem("RECIPE_TEXT_EMPTY", format!("{field} must not be empty"), field));
    }
    if s.chars().count() > max_chars {
        return Err(RecipeError::new(ErrorClass::TooLarge, "RECIPE_TEXT_TOO_LONG", format!("{field} is longer than {max_chars} characters")).at(field));
    }
    if s.chars().any(|c| c.is_control()) {
        return Err(sem("RECIPE_TEXT_CONTROL", format!("{field} contains a control character"), field));
    }
    Ok(())
}

fn check_range(v: f64, lo: f64, hi: f64, path: &str) -> Result<(), RecipeError> {
    if !v.is_finite() || v < lo || v > hi {
        return Err(sem("RECIPE_VALUE_RANGE", format!("value {v} is outside {lo}..={hi}"), path));
    }
    Ok(())
}

/// Checks a recipe. The first problem found is returned.
pub fn validate(r: &Recipe) -> Result<(), RecipeError> {
    if !(MIN_SCHEMA_VERSION..=SCHEMA_VERSION).contains(&r.schema_version) {
        return Err(RecipeError::new(
            ErrorClass::Schema,
            "RECIPE_SCHEMA_VERSION",
            format!("schema_version {} is not supported (expected {MIN_SCHEMA_VERSION} to {SCHEMA_VERSION})", r.schema_version),
        )
        .at("schema_version"));
    }
    if !is_slug(&r.id) {
        return Err(sem("RECIPE_ID_INVALID", "id must be a lowercase slug (a-z, 0-9, '-', '_', '.') of at most 64 characters", "id"));
    }
    clean_text(&r.name, MAX_NAME_CHARS, "name", false)?;
    clean_text(&r.summary, MAX_SUMMARY_CHARS, "summary", true)?;
    if r.tags.len() > MAX_TAGS {
        return Err(RecipeError::new(ErrorClass::TooLarge, "RECIPE_TOO_MANY_TAGS", format!("more than {MAX_TAGS} tags")).at("tags"));
    }
    for (i, t) in r.tags.iter().enumerate() {
        if !is_slug(t) {
            return Err(sem("RECIPE_TAG_INVALID", "a tag must be a lowercase slug", format!("tags[{i}]")));
        }
    }
    validate_license(&r.license)?;
    clean_text(&r.provenance.author, MAX_NAME_CHARS, "provenance.author", false)?;
    if let Some(n) = &r.provenance.note {
        clean_text(n, MAX_SUMMARY_CHARS, "provenance.note", true)?;
    }
    if r.duration <= Tick::ZERO || r.duration > MAX_DURATION {
        return Err(sem("RECIPE_DURATION_RANGE", "duration must be above zero and at most ten minutes", "duration"));
    }
    validate_compat(r)?;
    let params = validate_parameters(&r.parameters)?;
    validate_steps(r, &params)
}

fn needs_v3(r: &Recipe, what: &str, path: impl Into<String>) -> Result<(), RecipeError> {
    if r.schema_version < 3 {
        return Err(RecipeError::new(ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_3", format!("{what} needs schema_version 3")).at(path));
    }
    Ok(())
}

fn needs_v2(r: &Recipe, what: &str, path: impl Into<String>) -> Result<(), RecipeError> {
    if r.schema_version < 2 {
        return Err(RecipeError::new(ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_2", format!("{what} needs schema_version 2")).at(path));
    }
    Ok(())
}

/// `major.minor.patch`, three plain numbers.
fn is_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 6 && p.chars().all(|c| c.is_ascii_digit()))
}

/// The compatibility record (J-6): schema 2 only; the version is `x.y.z` and the feature names are slugs.
fn validate_compat(r: &Recipe) -> Result<(), RecipeError> {
    let Some(c) = &r.compat else { return Ok(()) };
    needs_v2(r, "`compat`", "compat")?;
    if let Some(v) = &c.min_app_version
        && !is_version(v)
    {
        return Err(sem("RECIPE_COMPAT_VERSION", "min_app_version must be three numbers like 0.10.0", "compat.min_app_version"));
    }
    if c.requires.len() > MAX_REQUIRES {
        return Err(
            RecipeError::new(ErrorClass::TooLarge, "RECIPE_TOO_MANY_REQUIRES", format!("more than {MAX_REQUIRES} required features")).at("compat.requires")
        );
    }
    let mut seen = BTreeSet::new();
    for (i, f) in c.requires.iter().enumerate() {
        if !is_slug(f) || !seen.insert(f.as_str()) {
            return Err(sem("RECIPE_COMPAT_FEATURE", "a required feature is a unique lowercase name like easing.elastic", format!("compat.requires[{i}]")));
        }
    }
    Ok(())
}

/// The longest a path handle may reach, in pixels.
const MAX_HANDLE_PX: f64 = 20_000.0;

fn validate_mask(_r: &Recipe, s: &Step, at: &str) -> Result<(), RecipeError> {
    if s.property == Property::MaskShape {
        let Some(m) = &s.mask else {
            return Err(sem("RECIPE_MASK_MISSING", "a mask_shape step needs `mask`", format!("{at}.mask")));
        };
        if !s.keys.is_empty() {
            return Err(sem("RECIPE_MASK_KEYS", "a mask_shape step has no keys: it draws the mask once", format!("{at}.keys")));
        }
        for v in m.center {
            check_range(v, -100_000.0, 100_000.0, &format!("{at}.mask.center"))?;
        }
        for v in m.size {
            if !(v.is_finite() && v > 0.0 && v <= 100_000.0) {
                return Err(sem("RECIPE_MASK_SIZE", "the mask size must be above 0 and at most 100000 pixels", format!("{at}.mask.size")));
            }
        }
    } else if s.mask.is_some() {
        return Err(sem("RECIPE_MASK_UNEXPECTED", "`mask` belongs to a mask_shape step only", format!("{at}.mask")));
    }
    Ok(())
}

fn validate_path(r: &Recipe, s: &Step, at: &str) -> Result<(), RecipeError> {
    if s.property == Property::PositionPath {
        let Some(p) = &s.path else {
            return Err(sem("RECIPE_PATH_MISSING", "a position_path step needs `path`", format!("{at}.path")));
        };
        if !s.keys.is_empty() {
            return Err(sem("RECIPE_PATH_KEYS", "a position_path step has no keys: the path is walked from its start to its end", format!("{at}.keys")));
        }
        if p.points.len() < 2 || p.points.len() > MAX_PATH_POINTS {
            return Err(sem("RECIPE_PATH_POINTS", format!("a path needs 2..={MAX_PATH_POINTS} points"), format!("{at}.path.points")));
        }
        let (lo, hi) = s.property.range();
        for (i, pt) in p.points.iter().enumerate() {
            for v in pt {
                check_range(*v, lo, hi, &format!("{at}.path.points[{i}]"))?;
            }
        }
        if let Some(w) = p.points.windows(2).position(|w| w[0] == w[1]) {
            return Err(sem("RECIPE_PATH_POINTS", "neighbouring points of a path must differ", format!("{at}.path.points[{}]", w + 1)));
        }
        if let Some(h) = &p.handles {
            needs_v3(r, "`path.handles`", format!("{at}.path.handles"))?;
            if h.len() != p.points.len() {
                return Err(sem("RECIPE_PATH_HANDLES", "`handles` needs one entry per point (null for automatic)", format!("{at}.path.handles")));
            }
            for (i, e) in h.iter().enumerate() {
                for v in e.iter().flatten() {
                    check_range(*v, -MAX_HANDLE_PX, MAX_HANDLE_PX, &format!("{at}.path.handles[{i}]"))?;
                }
            }
        }
        needs_v2(r, "`position_path`", format!("{at}.property"))?;
    } else if s.path.is_some() {
        return Err(sem("RECIPE_PATH_UNEXPECTED", "`path` belongs to a position_path step only", format!("{at}.path")));
    }
    Ok(())
}

fn easing_name(e: Easing) -> &'static str {
    match e {
        Easing::Linear => "linear",
        Easing::EaseIn => "ease_in",
        Easing::EaseOut => "ease_out",
        Easing::EaseInOut => "ease_in_out",
        Easing::Hold => "hold",
        Easing::Sine => "sine",
        Easing::Expo => "expo",
        Easing::Circ => "circ",
        Easing::Back => "back",
        Easing::Elastic => "elastic",
        Easing::Bounce => "bounce",
        Easing::CubicBezier => "cubic_bezier",
    }
}

fn validate_license(l: &LicenseRecord) -> Result<(), RecipeError> {
    if !ALLOWED_LICENSES.contains(&l.spdx.as_str()) {
        return Err(
            RecipeError::new(ErrorClass::Licence, "RECIPE_LICENSE_REJECTED", format!("licence '{}' is not on the open list", l.spdx)).at("license.spdx")
        );
    }
    clean_text(&l.source, MAX_SUMMARY_CHARS, "license.source", false)?;
    if NEEDS_ATTRIBUTION.contains(&l.spdx.as_str()) {
        match &l.attribution {
            Some(a) if !a.trim().is_empty() => clean_text(a, MAX_SUMMARY_CHARS, "license.attribution", false)?,
            _ => {
                return Err(RecipeError::new(ErrorClass::Licence, "RECIPE_ATTRIBUTION_MISSING", format!("licence '{}' requires attribution text", l.spdx))
                    .at("license.attribution"));
            }
        }
    }
    Ok(())
}

fn validate_parameters(params: &[Parameter]) -> Result<BTreeMap<&str, &ParamKind>, RecipeError> {
    if params.len() > MAX_PARAMETERS {
        return Err(RecipeError::new(ErrorClass::TooLarge, "RECIPE_TOO_MANY_PARAMETERS", format!("more than {MAX_PARAMETERS} parameters")).at("parameters"));
    }
    let mut seen: BTreeMap<&str, &ParamKind> = BTreeMap::new();
    for (i, p) in params.iter().enumerate() {
        let at = format!("parameters[{i}]");
        if !is_slug(&p.name) {
            return Err(sem("RECIPE_PARAM_NAME", "parameter name must be a lowercase slug", format!("{at}.name")));
        }
        clean_text(&p.label, MAX_NAME_CHARS, &format!("{at}.label"), false)?;
        if seen.insert(p.name.as_str(), &p.kind).is_some() {
            return Err(sem("RECIPE_PARAM_DUPLICATE", format!("parameter '{}' is declared twice", p.name), format!("{at}.name")));
        }
        match &p.kind {
            ParamKind::Number { min, max, default } => {
                for v in [min, max, default] {
                    if !v.is_finite() {
                        return Err(sem("RECIPE_PARAM_RANGE", "parameter numbers must be finite", format!("{at}.kind")));
                    }
                }
                if !(min <= default && default <= max) {
                    return Err(sem("RECIPE_PARAM_RANGE", "parameter needs min <= default <= max", format!("{at}.kind")));
                }
            }
            ParamKind::Duration { min, max, default } => {
                if *min < Tick::ZERO || *max > MAX_DURATION || !(min <= default && default <= max) {
                    return Err(sem("RECIPE_PARAM_RANGE", "duration parameter needs 0 <= min <= default <= max <= ten minutes", format!("{at}.kind")));
                }
            }
            ParamKind::Toggle { .. } => {}
            ParamKind::Choice { options, default } => {
                if options.is_empty() || options.len() > MAX_CHOICES {
                    return Err(sem("RECIPE_PARAM_CHOICES", format!("a choice needs 1..={MAX_CHOICES} options"), format!("{at}.kind.options")));
                }
                let mut set = BTreeSet::new();
                for (j, o) in options.iter().enumerate() {
                    clean_text(o, MAX_NAME_CHARS, &format!("{at}.kind.options[{j}]"), false)?;
                    if !set.insert(o.as_str()) {
                        return Err(sem("RECIPE_PARAM_CHOICES", "choice options must be unique", format!("{at}.kind.options[{j}]")));
                    }
                }
                if !set.contains(default.as_str()) {
                    return Err(sem("RECIPE_PARAM_CHOICES", "the default must be one of the options", format!("{at}.kind.default")));
                }
            }
        }
    }
    Ok(seen)
}

fn validate_steps(r: &Recipe, params: &BTreeMap<&str, &ParamKind>) -> Result<(), RecipeError> {
    if r.steps.is_empty() {
        return Err(sem("RECIPE_NO_STEPS", "a recipe needs at least one step", "steps"));
    }
    if r.steps.len() > MAX_STEPS {
        return Err(RecipeError::new(ErrorClass::TooLarge, "RECIPE_TOO_MANY_STEPS", format!("more than {MAX_STEPS} steps")).at("steps"));
    }
    let mut targets = BTreeSet::new();
    // (target, property) -> intervals already written; two steps writing the same property of the
    // same target at the same time would make the result depend on evaluation order.
    let mut written: BTreeMap<(&str, Property), Vec<(Tick, Tick)>> = BTreeMap::new();
    for (i, s) in r.steps.iter().enumerate() {
        let at = format!("steps[{i}]");
        if !is_slug(&s.target) {
            return Err(sem("RECIPE_TARGET_NAME", "target must be a lowercase slug", format!("{at}.target")));
        }
        targets.insert(s.target.as_str());
        if targets.len() > MAX_TARGETS {
            return Err(RecipeError::new(ErrorClass::TooLarge, "RECIPE_TOO_MANY_TARGETS", format!("more than {MAX_TARGETS} targets")).at("steps"));
        }
        if s.start < Tick::ZERO || s.duration <= Tick::ZERO {
            return Err(sem("RECIPE_STEP_TIME", "a step needs start >= 0 and duration > 0", at.clone()));
        }
        let end = s.start.0.checked_add(s.duration.0).map(Tick).ok_or_else(|| sem("RECIPE_STEP_TIME", "step end overflows", at.clone()))?;
        if end > r.duration {
            return Err(sem("RECIPE_STEP_OUTSIDE", "a step must end inside the recipe duration", at.clone()));
        }
        validate_path(r, s, &at)?;
        validate_mask(r, s, &at)?;
        if s.property.needs_v3() {
            needs_v3(r, &format!("the property `{}`", s.property.as_str()), format!("{at}.property"))?;
        }
        if s.property.needs_v2() {
            needs_v2(r, &format!("the property `{}`", s.property.as_str()), format!("{at}.property"))?;
        }
        if s.property != Property::PositionPath && s.property != Property::MaskShape && (s.keys.is_empty() || s.keys.len() > MAX_KEYS_PER_STEP) {
            return Err(sem("RECIPE_KEY_COUNT", format!("a step needs 1..={MAX_KEYS_PER_STEP} keys"), format!("{at}.keys")));
        }
        if s.keys.len() > MAX_KEYS_PER_STEP {
            return Err(sem("RECIPE_KEY_COUNT", format!("a step needs at most {MAX_KEYS_PER_STEP} keys"), format!("{at}.keys")));
        }
        let (lo, hi) = s.property.range();
        let mut prev: Option<Tick> = None;
        for (j, k) in s.keys.iter().enumerate() {
            let kat = format!("{at}.keys[{j}]");
            if k.at < Tick::ZERO || k.at > s.duration {
                return Err(sem("RECIPE_KEY_TIME", "a key time must lie inside its step", format!("{kat}.at")));
            }
            if prev.is_some_and(|p| k.at <= p) {
                return Err(sem("RECIPE_KEY_ORDER", "key times must be strictly increasing", format!("{kat}.at")));
            }
            prev = Some(k.at);
            if k.easing.needs_v2() {
                needs_v2(r, &format!("the easing `{}`", easing_name(k.easing)), format!("{kat}.easing"))?;
            }
            if k.easing.needs_v3() {
                needs_v3(r, &format!("the easing `{}`", easing_name(k.easing)), format!("{kat}.easing"))?;
            }
            match (k.easing == Easing::CubicBezier, k.curve) {
                (true, None) => return Err(sem("RECIPE_CURVE_MISSING", "the easing cubic_bezier needs `curve` [x1, y1, x2, y2]", format!("{kat}.curve"))),
                (false, Some(_)) => return Err(sem("RECIPE_CURVE_EASING", "`curve` goes with the easing cubic_bezier", format!("{kat}.curve"))),
                (true, Some(c)) => {
                    check_range(c[0], 0.0, 1.0, &format!("{kat}.curve"))?;
                    check_range(c[2], 0.0, 1.0, &format!("{kat}.curve"))?;
                    check_range(c[1], -2.0, 3.0, &format!("{kat}.curve"))?;
                    check_range(c[3], -2.0, 3.0, &format!("{kat}.curve"))?;
                }
                (false, None) => {}
            }
            if let Some(inf) = k.influence {
                needs_v2(r, "`influence`", format!("{kat}.influence"))?;
                if k.easing != Easing::EaseInOut {
                    return Err(sem("RECIPE_INFLUENCE_EASING", "`influence` goes with the easing ease_in_out", format!("{kat}.influence")));
                }
                for v in inf {
                    check_range(v, 0.01, 1.0, &format!("{kat}.influence"))?;
                }
            }
            match &k.value {
                Value::Literal(v) => check_range(*v, lo, hi, &format!("{kat}.value"))?,
                Value::Param { param } => match params.get(param.as_str()) {
                    Some(ParamKind::Number { min, max, .. }) => {
                        if *min < lo || *max > hi {
                            return Err(sem(
                                "RECIPE_PARAM_RANGE",
                                format!("parameter '{param}' can leave the range of {}", s.property.as_str()),
                                format!("{kat}.value"),
                            ));
                        }
                    }
                    Some(_) => return Err(sem("RECIPE_PARAM_TYPE", format!("parameter '{param}' is not a number"), format!("{kat}.value"))),
                    None => return Err(sem("RECIPE_PARAM_UNKNOWN", format!("parameter '{param}' is not declared"), format!("{kat}.value"))),
                },
            }
        }
        // a path writes both position axes
        let props: &[Property] =
            if s.property == Property::PositionPath { &[Property::PositionX, Property::PositionY] } else { std::slice::from_ref(&s.property) };
        for prop in props {
            let slot = written.entry((s.target.as_str(), *prop)).or_default();
            if slot.iter().any(|&(a, b)| s.start < b && a < end) {
                return Err(sem("RECIPE_NONDETERMINISTIC_OVERLAP", format!("two steps write {} of '{}' at the same time", prop.as_str(), s.target), at));
            }
            slot.push((s.start, end));
        }
    }
    Ok(())
}
