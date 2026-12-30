//! `expr.*` (CFA4-AX-INTERPRETER-001, X3): CFX expressions in the project, their check, approval and bake.
//!
//! | Command | |
//! |---|---|
//! | `expr.check` | compile a source (or a saved expression) against the attributes it is given; errors come back as data with line:column, never as a failure of the command |
//! | `expr.save` | create or change an expression (name, source, parameter values); one undo step; never runs it |
//! | `expr.list` / `expr.remove` | the expressions of the project and whether this machine trusts each source |
//! | `expr.approve` / `expr.revoke` | `human_only` (R5.12): trust or distrust the source's SHA-256 on this machine |
//! | `expr.bake` | run an expression over a `.vdb` volume and write a new `.vdb` (never over the input) |
//!
//! Loading a project never runs an expression (N3-7′). The *approval* is not in the project file: it is a
//! set of SHA-256 hashes kept per machine (`expr-approved.json` next to the preferences; memory only when
//! the session has no preferences file). A source written on this machine through `expr.save` is trusted
//! at once ("comes from this machine"); a source that arrives with a project file is not, until a human
//! approves it. The hash is always computed again from the source text; the stored one is informational.
//! `expr.run_preview` and `expr.cancel` follow with the preview path (X4) and the background queue (ACS-6):
//! `expr.bake` is one synchronous run under the 30 s and 1 GiB limits.

use cfa4_cfx::{Context, Diagnostic, MAX_SOURCE_BYTES, ParamDecl, Program, Schema, Ty, Value};
use cfa4_project::expr::{Expression, MAX_EXPRESSIONS, MAX_PARAMS, MAX_TEXT};
use cfa4_vdb::volume::{RunOptions, decode_grids, encode_grids, run_volume};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p, u64_p};
use crate::{EngineError, Result, Session};

/// Most hashes the machine-local approval list holds (and reads back).
const MAX_TRUSTED: usize = 10_000;
const TRUST_FILE: &str = "expr-approved.json";

/// The sources this machine trusts, by SHA-256.
#[derive(Default)]
pub struct Trust {
    hashes: BTreeSet<String>,
    loaded: bool,
}

fn trust_path(s: &Session) -> Option<PathBuf> {
    s.prefs_path.as_deref().and_then(Path::parent).map(|d| d.join(TRUST_FILE))
}

fn is_hash(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn load_trust(s: &mut Session) {
    if s.expr_trust.loaded {
        return;
    }
    s.expr_trust.loaded = true;
    let Some(path) = trust_path(s) else { return };
    // a hostile or damaged file only means fewer trusted sources
    let Ok(meta) = std::fs::metadata(&path) else { return };
    if meta.len() > 2 * 1024 * 1024 {
        return;
    }
    if let Ok(bytes) = std::fs::read(&path)
        && let Ok(list) = serde_json::from_slice::<Vec<String>>(&bytes)
    {
        s.expr_trust.hashes.extend(list.into_iter().filter(|h| is_hash(h)).take(MAX_TRUSTED));
    }
}

fn save_trust(s: &Session) {
    let Some(path) = trust_path(s) else { return };
    let list: Vec<&String> = s.expr_trust.hashes.iter().collect();
    if let Ok(bytes) = serde_json::to_vec(&list) {
        // best effort: a failed write leaves the session's memory list, and the user asked again next time
        let _ = cfa4_format::atomic_write(&path, &bytes);
    }
}

fn set_trusted(s: &mut Session, hash: &str, on: bool) {
    load_trust(s);
    if on {
        if s.expr_trust.hashes.len() >= MAX_TRUSTED {
            return;
        }
        s.expr_trust.hashes.insert(hash.to_string());
    } else {
        s.expr_trust.hashes.remove(hash);
    }
    save_trust(s);
}

fn is_trusted(s: &mut Session, hash: &str) -> bool {
    load_trust(s);
    s.expr_trust.hashes.contains(hash)
}

fn hash_of(source: &str) -> String {
    cfa4_qc::hash::sha256_hex(source.as_bytes())
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        c("expr.check", "Check Expression", r#"{"id":n?,"source":str?,"attrs":{name:"float"|"vec3"}?,"input":"file.vdb"?}"#, check, false),
        c("expr.save", "Save Expression", r#"{"id":n?,"name":str?,"source":str?,"params":{name:[1 or 3 numbers]}?}"#, save, true),
        c("expr.list", "List Expressions", "{}", list, false),
        c("expr.remove", "Remove Expression", r#"{"id":n}"#, remove, true),
        c("expr.approve", "Approve Expression", r#"{"id":n}"#, approve, false),
        c("expr.revoke", "Revoke Expression Approval", r#"{"id":n}"#, revoke, false),
        c(
            "expr.bake",
            "Bake Expression",
            r#"{"id":n,"input":"in.vdb","output":"out.vdb","outputs":{name:"float"|"vec3"}?,"threads":n?,"overwrite":bool?}"#,
            bake,
            false,
        ),
    ]
}

fn diag_json(d: &Diagnostic) -> Json {
    json!({"code": d.code, "line": d.line, "col": d.col, "len": d.len, "messageHu": d.message_hu, "messageEn": d.message_en})
}

fn ty_name(t: Ty) -> &'static str {
    match t {
        Ty::Float => "float",
        Ty::Int => "int",
        Ty::Bool => "bool",
        Ty::Vec3 => "vec3",
    }
}

fn attr_ty(cmd: &str, name: &str, v: &Json) -> Result<Ty> {
    match v.as_str() {
        Some("float") => Ok(Ty::Float),
        Some("vec3") => Ok(Ty::Vec3),
        _ => Err(bad(cmd, format!("attribute `{name}` must be \"float\" or \"vec3\"; only these grids are exchanged"))),
    }
}

fn attrs_p(cmd: &str, p: &Json, key: &str) -> Result<Vec<(String, Ty)>> {
    let Some(o) = p.get(key).filter(|v| !v.is_null()) else { return Ok(Vec::new()) };
    let o = o.as_object().ok_or_else(|| bad(cmd, format!("`{key}` must be an object of name → type")))?;
    if o.len() > MAX_PARAMS {
        return Err(bad(cmd, format!("`{key}` holds more than {MAX_PARAMS} attributes")));
    }
    o.iter().map(|(k, v)| Ok((k.clone(), attr_ty(cmd, k, v)?))).collect()
}

fn value_json(v: &Value) -> Json {
    match v {
        Value::Float(x) => json!([x]),
        Value::Int(x) => json!([x]),
        Value::Bool(b) => json!([u8::from(*b)]),
        Value::Vec3(a) => json!(a),
    }
}

fn describe(prog: &Program, schema: &Schema) -> Json {
    let names = |ix: &[usize]| ix.iter().filter_map(|&i| schema.attrs.get(i).map(|a| a.0.clone())).collect::<Vec<_>>();
    json!({
        "reads": names(prog.reads()), "writes": names(prog.writes()),
        "params": prog.params().iter().map(|d| json!({"name": d.name, "type": ty_name(d.ty), "default": value_json(&d.default)})).collect::<Vec<_>>(),
        "warnings": prog.warnings().iter().map(diag_json).collect::<Vec<_>>(),
    })
}

/// The float and vec3 grids of a `.vdb` as schema attributes (other grid types are not exchanged).
fn schema_of_file(worker: &cfa4_vdb::Worker, path: &Path) -> Result<Vec<(String, Ty)>> {
    let info = worker.inspect(path).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(info
        .grids
        .iter()
        .filter_map(|g| match g.value_type.as_str() {
            "float" => Some((g.name.clone(), Ty::Float)),
            "vec3s" => Some((g.name.clone(), Ty::Vec3)),
            _ => None,
        })
        .collect())
}

fn merge_attrs(into: &mut Vec<(String, Ty)>, more: Vec<(String, Ty)>) {
    for (n, t) in more {
        match into.iter_mut().find(|(m, _)| *m == n) {
            Some(slot) => slot.1 = t,
            None => into.push((n, t)),
        }
    }
}

fn source_of(s: &Session, cmd: &str, p: &Json) -> Result<(String, Option<u64>)> {
    if let Some(src) = str_p(p, "source") {
        return Ok((src.to_string(), u64_p(p, "id")));
    }
    let id = u64_p(p, "id").ok_or_else(|| bad(cmd, "need `source` or the `id` of a saved expression"))?;
    let e = s.project.expressions.get(id).ok_or_else(|| bad(cmd, format!("no expression {id}")))?;
    Ok((e.source.clone(), Some(id)))
}

fn check(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "expr.check";
    let (source, id) = source_of(s, C, p)?;
    let mut attrs = attrs_p(C, p, "attrs")?;
    if let Some(input) = str_p(p, "input") {
        let worker = cfa4_vdb::Worker::discover().map_err(|e| EngineError::Other(e.to_string()))?;
        merge_attrs(&mut attrs, schema_of_file(&worker, Path::new(input))?);
        merge_attrs(&mut attrs, attrs_p(C, p, "attrs")?);
    }
    let schema = Schema { context: Context::Volume, attrs };
    let hash = hash_of(&source);
    Ok(match cfa4_cfx::compile(&source, &schema) {
        Ok(prog) => {
            let mut v = describe(&prog, &schema);
            if let Some(o) = v.as_object_mut() {
                o.insert("ok".into(), json!(true));
                o.insert("sha256".into(), json!(hash));
                o.insert("id".into(), json!(id));
            }
            v
        }
        Err(d) => json!({"ok": false, "sha256": hash, "id": id, "error": diag_json(&d)}),
    })
}

fn params_p(cmd: &str, p: &Json) -> Result<Option<BTreeMap<String, Vec<f64>>>> {
    let Some(o) = p.get("params").filter(|v| !v.is_null()) else { return Ok(None) };
    let o = o.as_object().ok_or_else(|| bad(cmd, "`params` must be an object of name → numbers"))?;
    if o.len() > MAX_PARAMS {
        return Err(bad(cmd, format!("at most {MAX_PARAMS} parameters")));
    }
    let mut out = BTreeMap::new();
    for (k, v) in o {
        let nums: Option<Vec<f64>> = v.as_array().map(|a| a.iter().filter_map(Json::as_f64).filter(|x| x.is_finite()).collect());
        match nums {
            Some(n) if matches!(n.len(), 1 | 3) && v.as_array().is_some_and(|a| a.len() == n.len()) && k.len() <= MAX_TEXT => {
                out.insert(k.clone(), n);
            }
            _ => return Err(bad(cmd, format!("parameter `{k}` must be one finite number or three (vec3)"))),
        }
    }
    Ok(Some(out))
}

fn view(s: &mut Session, e: &Expression) -> Json {
    let hash = hash_of(&e.source);
    json!({
        "id": e.id, "name": e.name, "source": e.source, "sha256": hash,
        "storedHashMatches": e.sha256 == hash, "approved": is_trusted(s, &hash),
        "params": e.params,
    })
}

fn save(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "expr.save";
    let id = u64_p(p, "id");
    let existing = id.and_then(|i| s.project.expressions.get(i).cloned());
    if id.is_some() && existing.is_none() {
        return Err(bad(C, format!("no expression {}", id.unwrap_or(0))));
    }
    if existing.is_none() && s.project.expressions.items.len() >= MAX_EXPRESSIONS {
        return Err(bad(C, format!("a project holds at most {MAX_EXPRESSIONS} expressions")));
    }
    let source = match str_p(p, "source") {
        Some(src) => src.to_string(),
        None => existing.as_ref().map(|e| e.source.clone()).ok_or_else(|| bad(C, "a new expression needs `source`"))?,
    };
    if source.len() > MAX_SOURCE_BYTES {
        return Err(bad(C, format!("the source is larger than {MAX_SOURCE_BYTES} bytes")));
    }
    let name = match str_p(p, "name") {
        Some(n) if n.len() <= MAX_TEXT && !n.trim().is_empty() => n.trim().to_string(),
        Some(_) => return Err(bad(C, format!("`name` must be 1 to {MAX_TEXT} bytes"))),
        None => existing.as_ref().map_or_else(|| "Expression".to_string(), |e| e.name.clone()),
    };
    let params = params_p(C, p)?.or_else(|| existing.as_ref().map(|e| e.params.clone())).unwrap_or_default();
    let hash = hash_of(&source);
    let saved = s.edit("Save Expression", |proj, _| {
        let id = match id {
            Some(i) => i,
            None => proj.alloc_id(),
        };
        let e = Expression { id, name, source, sha256: hash.clone(), params };
        match proj.expressions.get_mut(id) {
            Some(slot) => *slot = e,
            None => proj.expressions.items.push(e),
        }
        Ok(id)
    })?;
    // written on this machine: trusted here (a source that comes with a project file is not)
    set_trusted(s, &hash, true);
    let e = s.project.expressions.get(saved).cloned();
    Ok(e.map(|e| view(s, &e)).unwrap_or(Json::Null))
}

fn list(s: &mut Session, _: &Json) -> Result<Json> {
    let items = s.project.expressions.items.clone();
    Ok(json!({"expressions": items.iter().map(|e| view(s, e)).collect::<Vec<_>>()}))
}

fn remove(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "expr.remove";
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    if s.project.expressions.get(id).is_none() {
        return Err(bad(C, format!("no expression {id}")));
    }
    s.edit("Remove Expression", |proj, _| {
        proj.expressions.items.retain(|e| e.id != id);
        Ok(())
    })?;
    Ok(json!({"removed": id}))
}

fn approval(s: &mut Session, cmd: &str, p: &Json, on: bool) -> Result<Json> {
    let id = u64_p(p, "id").ok_or_else(|| bad(cmd, "need `id`"))?;
    let hash = s.project.expressions.get(id).map(|e| hash_of(&e.source)).ok_or_else(|| bad(cmd, format!("no expression {id}")))?;
    set_trusted(s, &hash, on);
    Ok(json!({"id": id, "sha256": hash, "approved": is_trusted(s, &hash)}))
}

fn approve(s: &mut Session, p: &Json) -> Result<Json> {
    approval(s, "expr.approve", p, true)
}

fn revoke(s: &mut Session, p: &Json) -> Result<Json> {
    approval(s, "expr.revoke", p, false)
}

fn param_value(d: &ParamDecl, nums: &[f64]) -> std::result::Result<Value, String> {
    let one = || if let [x] = nums { Ok(*x) } else { Err(format!("parameter `{}` takes one number", d.name)) };
    match d.ty {
        Ty::Float => Ok(Value::Float(one()? as f32)),
        Ty::Int => {
            let x = one()?;
            if x.fract() == 0.0 && x >= f64::from(i32::MIN) && x <= f64::from(i32::MAX) {
                Ok(Value::Int(x as i32))
            } else {
                Err(format!("parameter `{}` must be a whole number in the int range", d.name))
            }
        }
        Ty::Bool => match one()? {
            0.0 => Ok(Value::Bool(false)),
            1.0 => Ok(Value::Bool(true)),
            _ => Err(format!("parameter `{}` must be 0 or 1", d.name)),
        },
        Ty::Vec3 => match nums {
            [a, b, c] => Ok(Value::Vec3([*a as f32, *b as f32, *c as f32])),
            _ => Err(format!("parameter `{}` takes three numbers", d.name)),
        },
    }
}

static SCRATCH: AtomicU64 = AtomicU64::new(0);

/// A private scratch directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch> {
        use std::os::unix::fs::DirBuilderExt;
        let n = SCRATCH.fetch_add(1, Ordering::Relaxed);
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("cfa4-expr-{}-{t}-{n}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|e| EngineError::Other(format!("cannot make a scratch folder: {e}")))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bake(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "expr.bake";
    let id = u64_p(p, "id").ok_or_else(|| bad(C, "need `id`"))?;
    let e = s.project.expressions.get(id).cloned().ok_or_else(|| bad(C, format!("no expression {id}")))?;
    let hash = hash_of(&e.source);
    if !is_trusted(s, &hash) {
        return Err(bad(
            C,
            format!("EXPR_NOT_APPROVED: the source (sha256 {hash}) did not come from this machine; a person has to approve it (`expr.approve`) before it runs"),
        ));
    }
    let input = PathBuf::from(str_p(p, "input").ok_or_else(|| bad(C, "need `input` (a .vdb file)"))?);
    let output = PathBuf::from(str_p(p, "output").ok_or_else(|| bad(C, "need `output` (a .vdb file)"))?);
    let ext_ok = |q: &Path| q.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("vdb"));
    if !ext_ok(&input) || !ext_ok(&output) {
        return Err(bad(C, "`input` and `output` must be .vdb files"));
    }
    let overwrite = bool_p(p, "overwrite").unwrap_or(false);
    let output = std::path::absolute(&output).map_err(|e| bad(C, e.to_string()))?;
    let parent = output.parent().ok_or_else(|| bad(C, "`output` has no folder"))?;
    if !parent.is_dir() {
        return Err(bad(C, format!("{}: the folder does not exist", parent.display())));
    }
    // the source file is never overwritten
    if std::fs::canonicalize(&input).map_err(|e| bad(C, format!("{}: {e}", input.display())))?
        == std::fs::canonicalize(&output).unwrap_or_else(|_| output.clone())
    {
        return Err(bad(C, "`output` is the input file; a bake never overwrites its source"));
    }
    if output.exists() && !overwrite {
        return Err(bad(C, format!("{} exists; pass `overwrite`", output.display())));
    }
    let extra = attrs_p(C, p, "outputs")?;
    let worker = cfa4_vdb::Worker::discover().map_err(|e| EngineError::Other(e.to_string()))?;
    let mut attrs = schema_of_file(&worker, &input)?;
    merge_attrs(&mut attrs, extra);
    let schema = Schema { context: Context::Volume, attrs };
    let prog = cfa4_cfx::compile(&e.source, &schema).map_err(|d| bad(C, format!("{d}")))?;
    let mut values = Vec::new();
    for d in prog.params() {
        values.push(match e.params.get(&d.name) {
            Some(n) => param_value(d, n).map_err(|m| bad(C, m))?,
            None => d.default,
        });
    }
    let voxel_size =
        worker.inspect(&input).ok().and_then(|i| i.grids.first().map(|g| g.voxel_size[0] as f32)).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0);
    let opts = RunOptions {
        threads: u64_p(p, "threads").map_or_else(|| std::thread::available_parallelism().map_or(1, usize::from), |t| t as usize),
        voxel_size,
        params: values,
        ..RunOptions::default()
    };

    let started = web_time::Instant::now();
    let scratch = Scratch::new()?;
    let (t_in, t_out) = (scratch.0.join("in.tiles"), scratch.0.join("out.tiles"));
    let info = worker.read_tiles(&input, &t_in, opts.max_bytes).map_err(|e| EngineError::Other(e.to_string()))?;
    let bytes = std::fs::read(&t_in).map_err(|e| EngineError::Other(e.to_string()))?;
    let grids = decode_grids(&bytes, opts.max_bytes).map_err(|e| EngineError::Other(e.to_string()))?;
    drop(bytes);
    let cancel = AtomicBool::new(false);
    let res = run_volume(&prog, &schema, &grids, &opts, &cancel).map_err(|e| EngineError::Other(format!("{C}: {e}")))?;
    drop(grids);
    std::fs::write(&t_out, encode_grids(&res.outputs)).map_err(|e| EngineError::Other(e.to_string()))?;
    let partial = output.with_extension(format!("vdb.partial-{}", std::process::id()));
    let done = worker.write_tiles(&t_out, &partial, Some(&input));
    let publish = done.map_err(|e| EngineError::Other(e.to_string())).and_then(|()| {
        let r = if overwrite {
            std::fs::rename(&partial, &output)
        } else {
            // no-clobber: fails when the name appeared meanwhile
            std::fs::hard_link(&partial, &output).and_then(|()| std::fs::remove_file(&partial))
        };
        r.map_err(|e| EngineError::Other(format!("{}: {e}", output.display())))
    });
    if publish.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    publish?;
    let mut o = Map::new();
    o.insert("id".into(), json!(id));
    o.insert("sha256".into(), json!(hash));
    o.insert("output".into(), json!(output.to_string_lossy()));
    o.insert("written".into(), json!(res.outputs.iter().map(|g| g.name.clone()).collect::<Vec<_>>()));
    o.insert("skippedGrids".into(), json!(info.skipped));
    o.insert("blocks".into(), json!(res.blocks));
    o.insert("voxels".into(), json!(res.voxels));
    o.insert("fuelUsed".into(), json!(res.fuel_used));
    o.insert("wroteNan".into(), json!(res.wrote_nan));
    o.insert("seconds".into(), json!(started.elapsed().as_secs_f64()));
    Ok(Json::Object(o))
}
