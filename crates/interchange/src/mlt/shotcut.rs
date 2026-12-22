//! Shotcut filters (SC-5.3): the table keyed by (`shotcut:filter` name, MLT service) pair (C4).
//! The properties are those of Shotcut's own filter panels (`src/qml/filters/*/ui.qml`, read for
//! this table) and of the MLT services; a filter this table does not decide is left to the caller,
//! which reports it by name and never replaces it with something similar.
//!
//! | Shotcut filter (name → service) | CFA4 |
//! |---|---|
//! | `brightnessOpacity`, none → `brightness` (`level`, 1 = unchanged) | Brightness (offset; approximate) |
//! | `brightness` with `alpha` ≠ 1 | Opacity |
//! | `fadeInBrightness`, `fadeOutBrightness` (`level` or `alpha` keys, 0…1) | keyframed Opacity (D5) |
//! | `fadeInMovit`, `fadeOutMovit` → `movit.opacity` (`opacity` keys, 0…1) | keyframed Opacity (D5) |
//! | `audioGain`, `fadeInVolume`, `fadeOutVolume` → `volume` (`level` in dB) | Volume level (keyframed) |
//! | `muteVolume` → `volume` (`gain` 0) | Volume level −287.5 dB |
//! | `crop` → `crop` (edges in pixels) | Crop |
//! | `invert` → `invert` | Invert |
//! | `hue_lightness_saturation` → `avfilter.hue` with only `av.s` | ProcAmp saturation |
//!
//! A fade of the picture is an Opacity fade, not Shotcut's fade to black: over a lower track the two
//! differ, which the report says.

use cfa4_project::effect::find_effect;
use cfa4_project::{Param, ParamValue, TrackItem, TrackKind};
use roxmltree::Node;

use super::{Imp, prop};
use crate::common::set_param;

impl<'a, 'd> Imp<'a, 'd, '_> {
    /// Import one Shotcut filter of a clip. `true` when it was decided here (imported, or reported as
    /// dropped); `false` leaves it to the caller's report. A disabled filter comes in disabled where the
    /// CFA4 effect can be switched off; one that maps onto a built-in clip property (opacity, volume)
    /// cannot be, so it is reported and left out rather than made to change the picture.
    pub(super) fn shotcut_filter(&mut self, f: Node<'a, 'd>, kind: TrackKind, ti: &mut TrackItem, disabled: bool) -> bool {
        if !disabled {
            return self.shotcut_map(f, kind, ti);
        }
        let before = ti.effects.len();
        let mut trial = ti.clone();
        if !self.shotcut_map(f, kind, &mut trial) {
            // not mappable: a disabled filter that is not imported anyway is not reported
            return true;
        }
        let added: Vec<_> = trial.effects.iter().skip(before).filter(|e| e.def().is_some_and(|d| !d.intrinsic)).cloned().collect();
        let name = prop(f, "shotcut:filter").or_else(|| prop(f, "mlt_service")).unwrap_or("?");
        let at = format!("{}, clip {:?}, frame {}", self.cur_track, ti.name, self.rate.frame_at(ti.start));
        if added.is_empty() {
            self.report.unsupported_at(at, format!("the disabled filter {name:?} was not imported: its CFA4 equivalent cannot be switched off"));
        } else {
            for mut e in added {
                e.enabled = false;
                ti.effects.push(e);
            }
            self.report.warn_at(at, format!("the disabled filter {name:?} was imported disabled"));
        }
        true
    }

    fn shotcut_map(&mut self, f: Node<'a, 'd>, kind: TrackKind, ti: &mut TrackItem) -> bool {
        let name = prop(f, "shotcut:filter");
        let service = prop(f, "mlt_service").unwrap_or("");
        match (name, service, kind) {
            (Some("fadeInBrightness" | "fadeOutBrightness"), "brightness", TrackKind::Video) => {
                let key = if prop(f, "alpha").is_some_and(|a| a.trim() != "1") { "alpha" } else { "level" };
                self.opacity_keys(f, key, service, ti, " (Shotcut fades to black; CFA4's Opacity fades to transparent)")
            }
            (Some("fadeInMovit" | "fadeOutMovit"), "movit.opacity" | "placebo.movit.opacity", TrackKind::Video) => {
                let key = if service.starts_with("placebo") { "param.opacity" } else { "opacity" };
                self.opacity_keys(f, key, service, ti, "")
            }
            (_, "brightness", TrackKind::Video) => {
                if prop(f, "alpha").is_some_and(|a| a.trim() != "1") {
                    return self.opacity_keys(f, "alpha", service, ti, "");
                }
                self.brightness(f, ti)
            }
            (_, "crop", TrackKind::Video) => self.crop(f, ti),
            (_, "invert", TrackKind::Video) => {
                let Some(d) = find_effect("invert") else { return false };
                ti.effects.push(d.instance());
                self.imported(ti, "invert", "invert", "");
                true
            }
            (Some("muteVolume"), "volume", TrackKind::Audio) => self.mute(ti),
            (_, "volume", TrackKind::Audio) => self.volume_db(f, ti),
            (Some("hue_lightness_saturation") | None, "avfilter.hue", TrackKind::Video) => self.saturation(f, ti),
            _ => false,
        }
    }

    /// Keys of `key` (0…1) as the clip's Opacity (percent).
    fn opacity_keys(&mut self, f: Node<'a, 'd>, key: &str, service: &str, ti: &mut TrackItem, note: &str) -> bool {
        let Some(keys) = self.keys(f, key) else { return false };
        let p = self.param_of(&keys, |v| (v * 100.0).clamp(0.0, 100.0));
        let p = self.joined(ti, "opacity", "opacity", p, |a, b| a * b / 100.0);
        set_param(ti, "opacity", "opacity", p);
        self.imported(ti, service, "opacity", note);
        true
    }

    /// A fade in and a fade out on one clip are two filters that Shotcut applies one after the other, so
    /// their keys join: the new keys are merged into the keys the clip's parameter already has (`both`
    /// combines two values at one time). Keys that overlap in time are only approximately the product
    /// of the two curves, which is reported.
    fn joined(&mut self, ti: &TrackItem, effect: &str, id: &str, new: Param, both: impl Fn(f64, f64) -> f64) -> Param {
        let Some(old) = ti.effect(effect).and_then(|e| e.params.get(id)).filter(|p| !p.keyframes.is_empty()) else { return new };
        if new.keyframes.is_empty() {
            return new;
        }
        let span = |p: &Param| (p.keyframes.iter().map(|k| k.time).min(), p.keyframes.iter().map(|k| k.time).max());
        let (o, n) = (span(old), span(&new));
        if n.0 < o.1 && n.1 > o.0 {
            let at = format!("{}, clip {:?}", self.cur_track, ti.name);
            self.report.warn_at(at, "two filters change the same value over overlapping times: their curves were joined approximately");
        }
        let mut out = old.clone();
        for k in &new.keyframes {
            match out.keyframes.iter_mut().find(|x| x.time == k.time) {
                Some(x) => {
                    if let (ParamValue::Float(a), ParamValue::Float(b)) = (&x.value, &k.value) {
                        x.value = ParamValue::Float(both(*a, *b));
                    }
                }
                None => out.keyframes.push(k.clone()),
            }
        }
        out.keyframes.sort_by_key(|k| k.time);
        if let Some(first) = out.keyframes.first() {
            out.value = first.value.clone();
        }
        out
    }

    /// Shotcut's `volume` filters keep a gain in dB under `level`; the legacy plain `gain` is a ratio.
    fn volume_db(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        if prop(f, "level").is_some() {
            let old = ti.effect("volume").and_then(|e| e.params.get("level")).cloned();
            if !self.volume(f, ti) {
                return false;
            }
            if let Some(old) = old {
                let new = ti.effect("volume").and_then(|e| e.params.get("level")).cloned().unwrap_or_else(|| old.clone());
                set_param(ti, "volume", "level", old);
                let joined = self.joined(ti, "volume", "level", new, |a, b| (a + b).clamp(-287.5, 15.0));
                set_param(ti, "volume", "level", joined);
            }
            self.imported(ti, "volume", "volume", "");
            return true;
        }
        let Some(gain) = prop(f, "gain").and_then(|g| g.trim().parse::<f64>().ok()).filter(|g| g.is_finite() && *g >= 0.0) else { return false };
        let db = if gain <= 0.0 { -287.5 } else { (20.0 * gain.log10()).clamp(-287.5, 15.0) };
        set_param(ti, "volume", "level", Param::new(ParamValue::Float(db)));
        self.imported(ti, "volume", "volume", " (a gain ratio became decibels)");
        true
    }

    fn mute(&mut self, ti: &mut TrackItem) -> bool {
        if ti.effect("volume").is_none() {
            return false;
        }
        set_param(ti, "volume", "level", Param::new(ParamValue::Float(-287.5)));
        self.imported(ti, "muteVolume", "volume", "");
        true
    }

    /// FFmpeg `hue` as Shotcut's Hue/Lightness/Saturation: only a saturation change (`av.s`, 1 =
    /// unchanged) is mapped; a hue or lightness change is left to the report.
    fn saturation(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        let zero = |n: &str| prop(f, n).is_none_or(|v| v.trim().parse::<f64>().is_ok_and(|v| v == 0.0));
        if !zero("av.h") || !zero("av.b") {
            return false;
        }
        let Some(keys) = self.keys(f, "av.s") else { return false };
        let p = self.param_of(&keys, |v| (v * 100.0).clamp(0.0, 200.0));
        set_param(ti, "proc_amp", "saturation", p);
        self.imported(ti, "avfilter.hue", "proc_amp", "");
        true
    }
}
