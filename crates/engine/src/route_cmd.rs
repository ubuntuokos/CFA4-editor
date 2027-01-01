//! `route.retry` (clear the routes excluded after a device failure), `route.preferences` and `route.setPreference` (CFA4-ACCEL-G5-REMAINING-001 R1/b): which device
//! each family of accelerated work may use, saved in the user's `route-preferences.json`
//! (`cfa4_route::Preferences`). The routes are made once when CFA4 starts (the hardware decoder and
//! the compositor's GPU are bound then), so a saved choice applies at the next start; the query
//! says when the saved choices differ from the ones in force (`restartRequired`).
//!
//! Only the families the routes serve today are offered: the compositor (`display`) and video
//! decoding (`codec_decode`). Hardware encoding stays Export ▸ Hardware encoding, per export.

use std::path::Path;

use cfa4_route::{DeviceId, DeviceKind, Family, Inventory, Preference, Preferences};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p};
use crate::{Result, Session};

/// The families the user chooses a device for.
const FAMILIES: [Family; 2] = [Family::Display, Family::CodecDecode];

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false };
    vec![
        c("route.preferences", "Device Choices", "{}", preferences),
        c(
            "route.setPreference",
            "Set Device Choice",
            r#"{"family":"display"|"codec_decode"?,"preference":"auto"|"cpu"|<device id>?,"allowVendorLocked":bool?}"#,
            set_preference,
        ),
        c("route.retry", "Try Excluded Devices Again", "{}", retry),
    ]
}

fn preference_text(p: &Preference) -> String {
    match p {
        Preference::Automatic => "auto".into(),
        Preference::CpuOnly => "cpu".into(),
        Preference::Device(id) => id.as_str().into(),
    }
}

fn devices_json(inventory: &Inventory) -> Vec<Value> {
    inventory
        .devices()
        .iter()
        .filter(|d| d.kind != DeviceKind::Cpu)
        .map(|d| json!({"id": d.id.as_str(), "kind": format!("{:?}", d.kind).to_lowercase(), "name": d.name}))
        .collect()
}

/// The answer of `route.preferences`: `saved` (the file) against `applied` (in force since start).
fn describe(saved: &Preferences, warning: Option<String>, applied: Option<&Preferences>, inventory: &Inventory) -> Value {
    let families: Vec<Value> = FAMILIES
        .iter()
        .map(|&f| {
            json!({
                "family": f.key(),
                "preference": preference_text(saved.get(f)),
                "applied": applied.map(|a| preference_text(a.get(f))),
            })
        })
        .collect();
    let restart = applied.is_some_and(|a| FAMILIES.iter().any(|&f| a.get(f) != saved.get(f)) || a.allow_vendor_locked != saved.allow_vendor_locked);
    json!({
        "families": families,
        "allowVendorLocked": saved.allow_vendor_locked,
        "appliedAllowVendorLocked": applied.map(|a| a.allow_vendor_locked),
        "devices": devices_json(inventory),
        "restartRequired": restart,
        "warning": warning,
    })
}

fn parse_preference(cmd: &str, family: Family, text: &str, inventory: &Inventory) -> Result<Preference> {
    match text {
        "auto" => Ok(Preference::Automatic),
        "cpu" => Ok(Preference::CpuOnly),
        other => {
            let id = DeviceId::new(other).map_err(|_| bad(cmd, "`preference` is auto, cpu or a device id"))?;
            // The decoder opens the first device of its vendor (VA-API render node, CUDA device 0)
            // whatever the router records, so a device choice for it would report a route the
            // decoder does not take; until the decoder opens the chosen device only auto and cpu
            // are accepted for it. An NPU serves the AI family only.
            if family == Family::CodecDecode {
                return Err(bad(cmd, "for codec_decode `preference` is auto or cpu (the decoder opens the first device of its vendor)"));
            }
            match inventory.get(&id) {
                Some(d) if d.kind == DeviceKind::Gpu => Ok(Preference::Device(id)),
                _ => Err(bad(cmd, format!("no such GPU: {other}"))),
            }
        }
    }
}

fn path(cmd: &str) -> Result<std::path::PathBuf> {
    Preferences::user_file_path().ok_or_else(|| bad(cmd, "no configuration directory (neither XDG_CONFIG_HOME nor HOME is set)"))
}

fn query_at(file: &Path) -> Value {
    let snapshot = cfa4_route::report::snapshot();
    let (saved, warning) = Preferences::load_user_file(file);
    describe(&saved, warning, snapshot.preferences.as_ref(), &snapshot.inventory.unwrap_or_default())
}

fn set_at(cmd: &str, file: &Path, p: &Value, inventory: &Inventory) -> Result<()> {
    let (mut prefs, warning) = Preferences::load_user_file(file);
    if let Some(w) = warning {
        // saving now would replace the user's file with the defaults and the new choice
        return Err(bad(cmd, format!("the preferences file {} was not changed: {w}; fix or delete it", file.display())));
    }
    let mut changed = false;
    if p.get("family").is_some() && str_p(p, "family").is_none() {
        return Err(bad(cmd, "`family` is text: display or codec_decode"));
    }
    if let Some(key) = str_p(p, "family") {
        let family = Family::from_key(key).filter(|f| FAMILIES.contains(f)).ok_or_else(|| bad(cmd, "`family` is display or codec_decode"))?;
        let text = str_p(p, "preference").ok_or_else(|| bad(cmd, "need `preference`: auto, cpu or a device id"))?;
        prefs.set(family, parse_preference(cmd, family, text, inventory)?);
        changed = true;
    }
    if let Some(on) = bool_p(p, "allowVendorLocked") {
        prefs.allow_vendor_locked = on;
        changed = true;
    }
    if !changed {
        return Err(bad(cmd, "need `family` with `preference`, or `allowVendorLocked`"));
    }
    prefs.save_user_file(file).map_err(|e| bad(cmd, e.to_string()))
}

fn preferences(_s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(query_at(&path("route.preferences")?))
}

fn set_preference(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "route.setPreference";
    let file = path(cmd)?;
    let inventory = cfa4_route::report::snapshot().inventory.unwrap_or_default();
    set_at(cmd, &file, p, &inventory)?;
    Ok(query_at(&file))
}

/// Lets the routes excluded after a device failure be tried again.
fn retry(_s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({"cleared": cfa4_route::exclusion::shared().clear()}))
}

#[cfg(test)]
mod tests {
    use cfa4_route::{Device, Vendor};

    use super::*;

    fn gpu(node: &str) -> Device {
        Device {
            id: DeviceId::new(format!("gpu:{node}")).unwrap(),
            kind: DeviceKind::Gpu,
            vendor: Vendor::Amd,
            name: node.into(),
            driver: None,
            pci_device: None,
            free_memory_mb: None,
        }
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-route-cmd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("route-preferences.json")
    }

    #[test]
    fn choices_are_saved_validated_and_reported() {
        let file = tmp("save");
        let inv = Inventory::new([gpu("renderd128"), gpu("renderd129")]);
        set_at("t", &file, &json!({"family": "display", "preference": "gpu:renderd129"}), &inv).unwrap();
        set_at("t", &file, &json!({"family": "codec_decode", "preference": "cpu"}), &inv).unwrap();
        set_at("t", &file, &json!({"allowVendorLocked": false}), &inv).unwrap();
        // a device for the decoder is not offered until the decoder opens it
        assert!(set_at("t", &file, &json!({"family": "codec_decode", "preference": "gpu:renderd129"}), &inv).is_err());
        let (saved, warning) = Preferences::load_user_file(&file);
        assert!(warning.is_none() && !saved.allow_vendor_locked);
        assert_eq!((preference_text(&saved.display), preference_text(&saved.codec_decode)), ("gpu:renderd129".to_string(), "cpu".to_string()));
        // nothing was routed in this process: nothing is "applied", no restart is asked for
        let v = describe(&saved, None, None, &inv);
        assert_eq!(v["families"][0]["preference"], "gpu:renderd129");
        assert_eq!((v["restartRequired"].clone(), v["devices"].as_array().map(Vec::len)), (json!(false), Some(2)));
        // against the choices in force the saved ones differ: restart
        let v = describe(&saved, None, Some(&Preferences::default()), &inv);
        assert_eq!((v["restartRequired"].clone(), v["families"][1]["applied"].clone()), (json!(true), json!("auto")));
        assert_eq!(describe(&saved, None, Some(&saved), &inv)["restartRequired"], false);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn bad_choices_are_refused_and_leave_the_file_alone() {
        let file = tmp("refuse");
        let inv = Inventory::new([gpu("renderd128")]);
        set_at("t", &file, &json!({"family": "display", "preference": "cpu"}), &inv).unwrap();
        let before = std::fs::read_to_string(&file).unwrap();
        for bad in [
            json!({}),
            json!({"family": "display"}),
            json!({"family": "video", "preference": "auto"}),
            json!({"family": "codec_encode", "preference": "auto"}),
            json!({"family": "display", "preference": "gpu:renderd140"}),
            json!({"family": "display", "preference": "cpu:cpu0"}),
            json!({"family": "display", "preference": "GPU 0"}),
            json!({"family": "display", "preference": 7}),
            json!({"family": 7, "preference": "cpu", "allowVendorLocked": false}),
            json!({"family": "codec_decode", "preference": "gpu:renderd128"}),
        ] {
            assert!(set_at("t", &file, &bad, &inv).is_err(), "{bad}");
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn a_bad_file_is_reported_and_not_overwritten() {
        let file = tmp("badfile");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{").unwrap();
        let (saved, warning) = Preferences::load_user_file(&file);
        assert!(describe(&saved, warning, None, &Inventory::default())["warning"].is_string());
        assert!(set_at("t", &file, &json!({"family": "display", "preference": "cpu"}), &Inventory::default()).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{");
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn an_npu_is_not_a_display_choice() {
        let file = tmp("npu");
        let npu = Device { id: DeviceId::new("npu:accel0").unwrap(), kind: DeviceKind::Npu, ..gpu("x") };
        let inv = Inventory::new([npu]);
        assert!(set_at("t", &file, &json!({"family": "display", "preference": "npu:accel0"}), &inv).is_err());
    }
}
