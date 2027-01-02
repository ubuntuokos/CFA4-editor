//! dotLottie (`.lottie`) manifests: which animation of the archive to play, and where its
//! images are. The archive itself (a ZIP) is opened by the caller; this module only reads the
//! manifest and the entry names (dotLottie 1 and 2, as published at dotlottie.io/spec).

use serde_json::Value;

use crate::Error;

/// The animation picked from an archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    /// The archive entry of the Lottie JSON.
    pub entry: String,
    /// The animation id.
    pub id: String,
    /// The folder of the archive's images (`i/` in version 2, `images/` in version 1).
    pub images: String,
}

/// Picks an animation: `wanted` (an id) if given, else the manifest's initial or active one,
/// else the first listed, else the first JSON file in the animation folder. `names` lists the
/// archive's entries; `manifest` is `manifest.json`'s bytes, if the archive has one.
pub fn pick(manifest: Option<&[u8]>, names: &[String], wanted: Option<&str>) -> Result<Pick, Error> {
    let m: Option<Value> = match manifest {
        Some(b) if b.len() <= 1024 * 1024 => Some(serde_json::from_slice(b).map_err(|e| Error::Json(format!("manifest.json: {e}")))?),
        Some(_) => return Err(Error::Limit("manifest.json is larger than 1 MiB".into())),
        None => None,
    };
    let v2 = names.iter().any(|n| n.starts_with("a/")) || m.as_ref().and_then(|m| m.get("version")).and_then(Value::as_str).is_some_and(|v| v.starts_with('2'));
    let (dir, images) = if v2 { ("a/", "i/") } else { ("animations/", "images/") };
    let ids: Vec<String> = m
        .as_ref()
        .and_then(|m| m.get("animations"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| a.get("id").and_then(Value::as_str))
        .map(str::to_owned)
        .take(10_000)
        .collect();
    let initial = m.as_ref().and_then(|m| m.get("initial").and_then(|i| i.get("animation")).or_else(|| m.get("activeAnimationId"))).and_then(Value::as_str);
    let entry_of = |id: &str| format!("{dir}{id}.json");
    let chosen = match wanted {
        Some(w) => {
            if !ids.iter().any(|i| i == w) && !names.contains(&entry_of(w)) {
                return Err(Error::NotLottie(format!("the archive has no animation `{w}`")));
            }
            w.to_owned()
        }
        None => {
            match initial.filter(|i| names.contains(&entry_of(i))).map(str::to_owned).or_else(|| ids.iter().find(|i| names.contains(&entry_of(i))).cloned()) {
                Some(id) => id,
                None => {
                    let first = names
                        .iter()
                        .filter(|n| n.starts_with(dir) && n.ends_with(".json"))
                        .min()
                        .ok_or_else(|| Error::NotLottie("the archive has no animation".into()))?;
                    first.trim_start_matches(dir).trim_end_matches(".json").to_owned()
                }
            }
        }
    };
    let entry = entry_of(&chosen);
    if !names.contains(&entry) {
        return Err(Error::NotLottie(format!("the archive has no `{entry}`")));
    }
    Ok(Pick { entry, id: chosen, images: images.into() })
}
