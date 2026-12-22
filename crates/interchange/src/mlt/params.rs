//! Parameters of the most common Kdenlive effects (KDN-1 / KDN-20 rest): the CFA4 parameter ids and
//! value ranges for `brightness`, `avfilter.eq` (brightness, contrast, saturation), `audiopan`, `crop`,
//! `avfilter.gblur` and `qtblend` (position, size, rotation). The value ranges are those of Kdenlive's
//! own effect descriptions (`data/effects/*.xml`); where the CFA4 effect is not the same operation the
//! import says it is approximate. Every other effect keeps going through the KDN-20 table with default
//! settings. A function here returns `false` before it changes the clip when it cannot map the effect,
//! so the caller falls back to the table.

use cfa4_geom::Vec2;
use cfa4_project::effect::find_effect;
use cfa4_project::{Interpolation, Keyframe, Param, ParamValue, TrackItem, TrackKind};
use roxmltree::Node;

use super::{Imp, prop};
use crate::common::set_param;

/// `(frame, value, interpolation)` keys of an animated number.
type Keys = Vec<(i64, f64, Interpolation)>;

impl<'a, 'd> Imp<'a, 'd, '_> {
    /// Map a Kdenlive filter to its CFA4 effect with parameters. `false`: not one of the mapped effects
    /// (or one whose settings cannot be mapped), nothing was changed.
    pub(super) fn mapped_effect(&mut self, service: &str, f: Node<'a, 'd>, kind: TrackKind, ti: &mut TrackItem) -> bool {
        match (service, kind) {
            ("brightness", TrackKind::Video) => self.brightness(f, ti),
            ("avfilter.eq", TrackKind::Video) => self.video_eq(f, ti),
            ("audiopan", TrackKind::Audio) => self.audio_pan(f, ti),
            ("crop", TrackKind::Video) => self.crop(f, ti),
            ("avfilter.gblur", TrackKind::Video) => self.gaussian_blur(f, ti),
            ("qtblend", TrackKind::Video) => self.qtblend(f, ti),
            _ => false,
        }
    }

    pub(super) fn keys(&mut self, f: Node<'a, 'd>, name: &str) -> Option<Keys> {
        let v = prop(f, name)?;
        self.animation(v)
    }

    /// The CFA4 parameter of the keys, each value through `map`.
    pub(super) fn param_of(&self, keys: &Keys, map: impl Fn(f64) -> f64) -> Param {
        let mut p = Param::new(ParamValue::Float(keys.first().map(|k| map(k.1)).unwrap_or(0.0)));
        if keys.len() > 1 {
            for (frame, v, interp) in keys {
                let mut kf = Keyframe::new(self.rate.tick_of(frame.saturating_add(self.key_shift)), ParamValue::Float(map(*v)));
                kf.interp = *interp;
                p.keyframes.push(kf);
            }
            p.keyframes.sort_by_key(|k| k.time);
        }
        p
    }

    pub(super) fn imported(&mut self, ti: &TrackItem, service: &str, cfa4: &str, note: &str) {
        let name = find_effect(cfa4).map(|d| d.name).unwrap_or(cfa4);
        let at = format!("{}, clip {:?}, frame {}", self.cur_track, ti.name, self.rate.frame_at(ti.start));
        let program = if self.dialect == super::Dialect::Shotcut { "Shotcut" } else { "Kdenlive" };
        self.report.warn_at(at, format!("the {program} effect {service:?} was imported as CFA4's {name:?} with its parameters{note}"));
    }

    /// MLT `brightness`: a multiplier (`level`, 1 = unchanged); CFA4's Brightness is an offset.
    pub(super) fn brightness(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        let Some(keys) = self.keys(f, "level") else { return false };
        let p = self.param_of(&keys, |v| ((v - 1.0) * 100.0).clamp(-100.0, 100.0));
        set_param(ti, "brightness_contrast", "brightness", p);
        self.imported(ti, "brightness", "brightness_contrast", " (a multiplier became an offset: approximate)");
        true
    }

    /// FFmpeg `eq`: contrast (1 = unchanged), brightness (−1…1), saturation (1 = unchanged). CFA4's
    /// ProcAmp has the same three on a percentage scale. Gamma is not imported.
    fn video_eq(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        let table = [("av.brightness", "brightness", -100.0, 100.0), ("av.contrast", "contrast", 0.0, 200.0), ("av.saturation", "saturation", 0.0, 200.0)];
        let mut found = Vec::new();
        for (name, id, lo, hi) in table {
            if prop(f, name).is_some() {
                let Some(keys) = self.keys(f, name) else { return false };
                found.push((id, self.param_of(&keys, move |v| (v * 100.0).clamp(lo, hi))));
            }
        }
        if found.is_empty() {
            return false;
        }
        for (id, p) in found {
            set_param(ti, "proc_amp", id, p);
        }
        let gamma = ["av.gamma", "av.gamma_r", "av.gamma_g", "av.gamma_b"]
            .iter()
            .any(|g| prop(f, g).and_then(|v| v.trim().parse::<f64>().ok()).is_some_and(|v| (v - 1.0).abs() > 1e-9));
        self.imported(ti, "avfilter.eq", "proc_amp", if gamma { "; the gamma settings are not imported" } else { "" });
        true
    }

    /// MLT `panner`: `start` 0 (left) … 1 (right), 0.5 centred; CFA4's Panner balance is −100…100.
    fn audio_pan(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        let Some(keys) = self.keys(f, "start") else { return false };
        let p = self.param_of(&keys, |v| ((v - 0.5) * 200.0).clamp(-100.0, 100.0));
        set_param(ti, "panner", "balance", p);
        self.imported(ti, "audiopan", "panner", "");
        true
    }

    /// MLT `crop`: pixels of the project frame (`use_profile`), CFA4's Crop is a percentage of the frame.
    /// The automatic centre crop and a crop in clip pixels are left to the table.
    pub(super) fn crop(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        let flag = |n: &str, default: bool| prop(f, n).map_or(default, |v| v.trim() == "1");
        if flag("center", false) || !flag("use_profile", true) {
            return false;
        }
        let (w, h) = self.dim;
        let edge = |n: &str| prop(f, n).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
        let (Some(top), Some(left), Some(bottom), Some(right)) = (edge("top"), edge("left"), edge("bottom"), edge("right")) else { return false };
        if w <= 0.0 || h <= 0.0 {
            return false;
        }
        let pct = |px: f64, of: f64| (px / of * 100.0).clamp(0.0, 100.0);
        for (id, v) in [("left", pct(left, w)), ("top", pct(top, h)), ("right", pct(right, w)), ("bottom", pct(bottom, h))] {
            set_param(ti, "crop", id, Param::new(ParamValue::Float(v)));
        }
        self.imported(ti, "crop", "crop", "");
        true
    }

    /// FFmpeg `gblur`: `sigma` (horizontal) and `sigmaV`. Both equal: blur in both directions with that
    /// value; one zero: that direction only; anything else is left to the table. CFA4's Blurriness is
    /// not the same unit as a sigma, so the value is carried over unchanged and reported as approximate.
    fn gaussian_blur(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        let (Some(h), Some(v)) = (self.keys(f, "av.sigma"), self.keys(f, "av.sigmaV")) else { return false };
        let zero = |k: &Keys| k.iter().all(|k| k.1 == 0.0);
        let same = h.len() == v.len() && h.iter().zip(&v).all(|(a, b)| a.0 == b.0 && a.1 == b.1);
        let (keys, dims) = if same {
            (&h, 0)
        } else if zero(&v) {
            (&h, 1)
        } else if zero(&h) {
            (&v, 2)
        } else {
            return false;
        };
        let p = self.param_of(keys, |s| s.clamp(0.0, 3000.0));
        set_param(ti, "gaussian_blur", "blurriness", p);
        set_param(ti, "gaussian_blur", "dimensions", Param::new(ParamValue::Choice(dims)));
        self.imported(ti, "avfilter.gblur", "gaussian_blur", " (a sigma carried over as Blurriness: approximate)");
        true
    }

    /// `qtblend` as a clip effect: a rectangle `x/y:WxH:opacity` in project pixels and a rotation.
    /// CFA4's Transform has the rectangle's centre as Position and its size as Scale (percent of the
    /// frame); this assumes the clip fills the frame, which the report says. A rectangle in percent, a
    /// composite mode other than alpha blend, or an opacity other than full is left to the table.
    fn qtblend(&mut self, f: Node<'a, 'd>, ti: &mut TrackItem) -> bool {
        if prop(f, "compositing").is_some_and(|c| c.trim() != "0") {
            return false;
        }
        let (fw, fh) = self.dim;
        if fw <= 0.0 || fh <= 0.0 {
            return false;
        }
        let Some(rect) = prop(f, "rect") else { return false };
        let mut keys: Vec<(i64, [f64; 4])> = Vec::new();
        for part in rect.split(';').map(str::trim).filter(|p| !p.is_empty()).take(10_000) {
            let (pos, val) = match part.split_once('=') {
                Some((p, v)) => (p.trim_end_matches(['~', '|', '$', '-', '+', '*', '/', '%']), v),
                None => ("0", part),
            };
            let Some(frame) = self.frames(pos.trim()).filter(|f| *f >= 0) else { return false };
            if val.contains('%') {
                return false;
            }
            let n: Vec<f64> = val.split([' ', ',', '/', ':', 'x']).filter(|s| !s.is_empty()).map_while(|s| s.parse::<f64>().ok()).collect();
            if n.len() < 4 || n.iter().any(|v| !v.is_finite()) || n[2] <= 0.0 || n[3] <= 0.0 {
                return false;
            }
            // the opacity is only taken when it is full (1 or 100)
            if n.get(4).is_some_and(|o| *o != 1.0 && *o != 100.0) {
                return false;
            }
            keys.push((frame, [n[0], n[1], n[2], n[3]]));
        }
        if keys.is_empty() {
            return false;
        }
        keys.sort_by_key(|k| k.0);
        let distort = prop(f, "distort").is_some_and(|d| d.trim() == "1");
        let rot = match prop(f, "rotation") {
            Some(_) => match self.keys(f, "rotation") {
                Some(k) => Some(k),
                None => return false,
            },
            None => None,
        };
        let mut position = Param::new(ParamValue::Vec2(Vec2::new(0.0, 0.0)));
        let mut sh = Param::new(ParamValue::Float(100.0));
        let mut sw = Param::new(ParamValue::Float(100.0));
        let mut approx = false;
        for (i, (frame, r)) in keys.iter().enumerate() {
            let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            let (kw, kh) = (r[2] / fw * 100.0, r[3] / fh * 100.0);
            let (vw, vh) = if distort {
                (kw, kh)
            } else {
                if (kw - kh).abs() > 1.0 {
                    approx = true;
                }
                let m = kw.min(kh);
                (m, m)
            };
            let t = self.rate.tick_of(frame.saturating_add(self.key_shift));
            let at = |v: ParamValue| {
                let mut kf = Keyframe::new(t, v);
                kf.interp = Interpolation::Linear;
                kf
            };
            if i == 0 {
                position.value = ParamValue::Vec2(Vec2::new(cx, cy));
                sh.value = ParamValue::Float(vh.clamp(0.0, 10000.0));
                sw.value = ParamValue::Float(vw.clamp(0.0, 10000.0));
            }
            if keys.len() > 1 {
                position.keyframes.push(at(ParamValue::Vec2(Vec2::new(cx, cy))));
                sh.keyframes.push(at(ParamValue::Float(vh.clamp(0.0, 10000.0))));
                sw.keyframes.push(at(ParamValue::Float(vw.clamp(0.0, 10000.0))));
            }
        }
        set_param(ti, "transform", "position", position);
        set_param(ti, "transform", "scale_height", sh);
        set_param(ti, "transform", "scale_width", sw);
        set_param(ti, "transform", "uniform_scale", Param::new(ParamValue::Bool(!distort)));
        if let Some(r) = rot {
            let p = self.param_of(&r, |v| v);
            set_param(ti, "transform", "rotation", p);
        }
        let note = if approx {
            "; position and size assume the clip fills the frame, and the rectangle's shape differs from the frame's (approximate)"
        } else {
            "; position and size assume the clip fills the frame"
        };
        self.imported(ti, "qtblend", "transform", note);
        true
    }
}
