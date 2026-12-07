//! The volume bridge (plan CFA4-AX-INTERPRETER-001, X2): CFX expressions over block grids.
//!
//! A [`Grid`] is a set of 8×8×8 blocks of `f32` (one value, or three for a `vec3`) with a background
//! value, the shape the OpenVDB worker hands over as raw tiles ([`encode_grids`] / [`decode_grids`]
//! are that exchange format). [`run_volume`] evaluates a compiled program on every voxel of every
//! block that any *read* grid has, on 1 to N threads:
//!
//! - **Deterministic:** a voxel's result depends only on its inputs, blocks are independent and are
//!   merged in block order, so 1 and N threads give bit-identical grids (and the same error).
//! - **Bounded:** a memory limit on the active data (default 1 GiB), a time limit (default 30 s,
//!   owner decision 2026-11-23), a fuel limit per voxel, and a cancel flag checked before every block,
//!   so a stop takes at most one block's time.
//! - **Never panics:** a worker thread that panics is an error value.
//!
//! Block coordinates are block indices; voxel `(x, y, z)` of block `b` is index
//! `b * 8 + (x, y, z)`, and its world position is `index * voxel_size` (the voxel's corner).

use cfa4_cfx::{Env, Program, Schema, Ty, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub const BLOCK_DIM: usize = 8;
pub const BLOCK_VOXELS: usize = BLOCK_DIM * BLOCK_DIM * BLOCK_DIM;
/// Default limit of the active data one run may hold (owner decision 2026-11-23).
pub const DEFAULT_MAX_BYTES: u64 = 1 << 30;
/// Default time limit of one run (owner decision 2026-11-23).
pub const DEFAULT_DEADLINE: Duration = Duration::from_secs(30);
/// Most grids and most blocks one exchange file may declare.
pub const MAX_GRIDS: usize = 64;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum VolumeError {
    #[error("attribute @{0} is {1}; only float and vec3 grids are supported")]
    Unsupported(String, &'static str),
    #[error("the expression reads @{0}, but no grid of that name was given")]
    MissingGrid(String),
    #[error("grid @{name} holds {found} values but the expression says {expected}")]
    TypeMismatch { name: String, expected: &'static str, found: &'static str },
    #[error("the expression reads no grid, so it has no active voxels")]
    NothingToRun,
    #[error("the active data needs {need} bytes, the limit is {limit}")]
    TooLarge { need: u64, limit: u64 },
    #[error("stopped by the user")]
    Cancelled,
    #[error("the time limit of {0:?} ran out")]
    Deadline(Duration),
    #[error("block {block:?}, voxel {ijk:?}: {message}")]
    Expression { block: [i32; 3], ijk: [i32; 3], message: String },
    #[error("a worker thread failed")]
    Internal,
    #[error("bad exchange data: {0}")]
    Format(&'static str),
}

/// One attribute over space.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub name: String,
    /// `Ty::Float` or `Ty::Vec3`.
    pub ty: Ty,
    pub background: [f32; 3],
    /// Block index → `512 * comps` values, voxel order `z * 64 + y * 8 + x`.
    pub blocks: BTreeMap<[i32; 3], Vec<f32>>,
}

fn comps(ty: Ty) -> usize {
    if ty == Ty::Vec3 { 3 } else { 1 }
}

fn ty_name(ty: Ty) -> &'static str {
    match ty {
        Ty::Float => "float",
        Ty::Int => "int",
        Ty::Bool => "bool",
        Ty::Vec3 => "vec3",
    }
}

impl Grid {
    pub fn new(name: &str, ty: Ty) -> Grid {
        Grid { name: name.to_string(), ty, background: [0.0; 3], blocks: BTreeMap::new() }
    }

    /// The value of the voxel at local `(x, y, z)` of block `key` (the background outside blocks).
    pub fn value(&self, key: [i32; 3], local: usize) -> Value {
        let c = comps(self.ty);
        let at = self.blocks.get(&key).and_then(|b| b.get(local * c..local * c + c));
        match (self.ty, at) {
            (Ty::Vec3, Some(s)) => Value::Vec3([s[0], s[1], s[2]]),
            (Ty::Vec3, None) => Value::Vec3(self.background),
            (_, Some(s)) => Value::Float(s[0]),
            (_, None) => Value::Float(self.background[0]),
        }
    }

    /// Same bits everywhere (NaN equals the same NaN), for determinism checks.
    pub fn same_bits(&self, o: &Grid) -> bool {
        self.name == o.name
            && self.ty == o.ty
            && self.background.iter().zip(&o.background).all(|(a, b)| a.to_bits() == b.to_bits())
            && self.blocks.len() == o.blocks.len()
            && self
                .blocks
                .iter()
                .zip(&o.blocks)
                .all(|((ka, va), (kb, vb))| ka == kb && va.len() == vb.len() && va.iter().zip(vb).all(|(a, b)| a.to_bits() == b.to_bits()))
    }
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    /// Worker threads (0 and 1 both mean one).
    pub threads: usize,
    /// Instruction budget per voxel.
    pub fuel: u32,
    pub max_bytes: u64,
    pub deadline: Option<Duration>,
    pub voxel_size: f32,
    /// `param` values in declaration order (missing ones take their defaults).
    pub params: Vec<Value>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self { threads: 1, fuel: cfa4_cfx::DEFAULT_FUEL, max_bytes: DEFAULT_MAX_BYTES, deadline: Some(DEFAULT_DEADLINE), voxel_size: 1.0, params: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VolumeResult {
    /// One grid per written attribute, in schema order.
    pub outputs: Vec<Grid>,
    pub blocks: usize,
    pub voxels: u64,
    pub fuel_used: u64,
    pub wrote_nan: bool,
}

struct BlockOut {
    values: Vec<Vec<f32>>,
    fuel: u64,
    nan: bool,
}

/// Run `prog` (compiled against `schema`) over `inputs`. `cancel` is checked before every block.
pub fn run_volume(prog: &Program, schema: &Schema, inputs: &[Grid], opts: &RunOptions, cancel: &AtomicBool) -> Result<VolumeResult, VolumeError> {
    let started = Instant::now();
    for (n, ty) in &schema.attrs {
        if !matches!(ty, Ty::Float | Ty::Vec3) {
            return Err(VolumeError::Unsupported(n.clone(), ty_name(*ty)));
        }
    }
    // the grid behind each schema attribute
    let mut src: Vec<Option<&Grid>> = Vec::with_capacity(schema.attrs.len());
    for (i, (n, ty)) in schema.attrs.iter().enumerate() {
        let g = inputs.iter().find(|g| &g.name == n);
        if let Some(g) = g
            && g.ty != *ty
        {
            return Err(VolumeError::TypeMismatch { name: n.clone(), expected: ty_name(*ty), found: ty_name(g.ty) });
        }
        if g.is_none() && prog.reads().contains(&i) {
            return Err(VolumeError::MissingGrid(n.clone()));
        }
        src.push(g);
    }
    let mut keys: Vec<[i32; 3]> = prog.reads().iter().filter_map(|&i| src.get(i).copied().flatten()).flat_map(|g| g.blocks.keys().copied()).collect();
    keys.sort_unstable();
    keys.dedup();
    if prog.reads().is_empty() || keys.is_empty() {
        return Err(VolumeError::NothingToRun);
    }
    let per_voxel: u64 = prog.reads().iter().chain(prog.writes()).map(|&i| schema.attrs.get(i).map_or(0, |a| comps(a.1) as u64 * 4)).sum();
    let need = (keys.len() as u64).saturating_mul(BLOCK_VOXELS as u64).saturating_mul(per_voxel);
    if need > opts.max_bytes {
        return Err(VolumeError::TooLarge { need, limit: opts.max_bytes });
    }

    let next = AtomicUsize::new(0);
    let first_error = AtomicUsize::new(usize::MAX);
    let stop = AtomicBool::new(false);
    let threads = opts.threads.clamp(1, 256).min(keys.len());
    type Done = Vec<(usize, Result<BlockOut, VolumeError>)>;
    let work = |_t: usize| -> Done {
        let mut done: Done = Vec::new();
        let mut vm = prog.new_vm();
        let mut ins = vec![Value::Float(0.0); schema.attrs.len()];
        let mut outs = ins.clone();
        loop {
            let b = next.fetch_add(1, Ordering::Relaxed);
            if b >= keys.len() || b > first_error.load(Ordering::Relaxed) {
                break;
            }
            let fail = |e: VolumeError, done: &mut Done| {
                first_error.fetch_min(b, Ordering::Relaxed);
                done.push((b, Err(e)));
            };
            if cancel.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                stop.store(true, Ordering::Relaxed);
                fail(VolumeError::Cancelled, &mut done);
                break;
            }
            if let Some(d) = opts.deadline
                && started.elapsed() > d
            {
                stop.store(true, Ordering::Relaxed);
                fail(VolumeError::Deadline(d), &mut done);
                break;
            }
            let Some(&key) = keys.get(b) else { break };
            let mut out = BlockOut {
                values: prog.writes().iter().map(|&i| vec![0.0; BLOCK_VOXELS * schema.attrs.get(i).map_or(1, |a| comps(a.1))]).collect(),
                fuel: 0,
                nan: false,
            };
            let mut error = None;
            'voxels: for local in 0..BLOCK_VOXELS {
                let (x, y, z) = (local % BLOCK_DIM, (local / BLOCK_DIM) % BLOCK_DIM, local / (BLOCK_DIM * BLOCK_DIM));
                let ijk = [key[0] * 8 + x as i32, key[1] * 8 + y as i32, key[2] * 8 + z as i32];
                for (i, g) in src.iter().enumerate() {
                    if let (Some(slot), Some(g)) = (ins.get_mut(i), g) {
                        *slot = g.value(key, local);
                    }
                }
                outs.clone_from(&ins);
                let env = Env {
                    p: [ijk[0] as f32 * opts.voxel_size, ijk[1] as f32 * opts.voxel_size, ijk[2] as f32 * opts.voxel_size],
                    ijk,
                    voxel_size: opts.voxel_size,
                    id: 0,
                };
                match prog.run(&mut vm, opts.fuel, &env, &opts.params, &ins, &mut outs) {
                    Ok(stats) => {
                        out.fuel += u64::from(stats.fuel_used);
                        out.nan |= stats.wrote_nan;
                    }
                    Err(e) => {
                        error = Some(VolumeError::Expression { block: key, ijk, message: e.to_string() });
                        break 'voxels;
                    }
                }
                for (w, &i) in prog.writes().iter().enumerate() {
                    let (Some(buf), Some(v)) = (out.values.get_mut(w), outs.get(i)) else { continue };
                    match *v {
                        Value::Vec3(a) => buf[local * 3..local * 3 + 3].copy_from_slice(&a),
                        Value::Float(f) => buf[local] = f,
                        _ => {}
                    }
                }
            }
            match error {
                Some(e) => fail(e, &mut done),
                None => done.push((b, Ok(out))),
            }
        }
        done
    };
    let mut all: Done = Vec::new();
    let mut internal = false;
    if threads <= 1 {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(0))) {
            Ok(d) => all = d,
            Err(_) => internal = true,
        }
    } else {
        std::thread::scope(|s| {
            let handles: Vec<_> = (0..threads)
                .map(|t| {
                    s.spawn({
                        let work = &work;
                        move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(t)))
                    })
                })
                .collect();
            for h in handles {
                match h.join() {
                    Ok(Ok(d)) => all.extend(d),
                    _ => internal = true,
                }
            }
        });
    }
    if internal {
        return Err(VolumeError::Internal);
    }
    all.sort_by_key(|(b, _)| *b);
    let mut result = VolumeResult { outputs: Vec::new(), blocks: keys.len(), voxels: 0, fuel_used: 0, wrote_nan: false };
    for &w in prog.writes() {
        let (n, ty) = schema.attrs.get(w).cloned().unwrap_or_default_attr();
        let background = src.get(w).copied().flatten().map_or([0.0; 3], |g| g.background);
        result.outputs.push(Grid { name: n, ty, background, blocks: BTreeMap::new() });
    }
    for (b, r) in all {
        let out = r?;
        let key = keys.get(b).copied().unwrap_or([0; 3]);
        result.voxels += BLOCK_VOXELS as u64;
        result.fuel_used += out.fuel;
        result.wrote_nan |= out.nan;
        for (g, v) in result.outputs.iter_mut().zip(out.values) {
            g.blocks.insert(key, v);
        }
    }
    Ok(result)
}

trait AttrDefault {
    fn unwrap_or_default_attr(self) -> (String, Ty);
}

impl AttrDefault for Option<(String, Ty)> {
    fn unwrap_or_default_attr(self) -> (String, Ty) {
        self.unwrap_or((String::new(), Ty::Float))
    }
}

// ---------------------------------------------------------------------------------------------
// the raw tile exchange format (worker <-> host)

const MAGIC: &[u8; 8] = b"CFXTILE1";

/// Encode grids: `MAGIC, u32 grid count`, then per grid `u16 name length, name, u8 comps, 3 × f32
/// background, u32 block count`, then per block `3 × i32 index, 512 × comps × f32` (little endian).
pub fn encode_grids(grids: &[Grid]) -> Vec<u8> {
    let mut o = MAGIC.to_vec();
    o.extend((grids.len() as u32).to_le_bytes());
    for g in grids {
        let name = g.name.as_bytes();
        o.extend((name.len().min(usize::from(u16::MAX)) as u16).to_le_bytes());
        o.extend(&name[..name.len().min(usize::from(u16::MAX))]);
        o.push(comps(g.ty) as u8);
        for b in g.background {
            o.extend(b.to_le_bytes());
        }
        o.extend((g.blocks.len() as u32).to_le_bytes());
        for (k, v) in &g.blocks {
            for c in k {
                o.extend(c.to_le_bytes());
            }
            for f in v {
                o.extend(f.to_le_bytes());
            }
        }
    }
    o
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], VolumeError> {
        if n > self.0.len() {
            return Err(VolumeError::Format("truncated"));
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u32(&mut self) -> Result<u32, VolumeError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn f32(&mut self) -> Result<f32, VolumeError> {
        Ok(f32::from_bits(self.u32()?))
    }
}

/// Decode an exchange file. Every count is checked against what is left of the input and against
/// `max_bytes` before anything is allocated.
pub fn decode_grids(bytes: &[u8], max_bytes: u64) -> Result<Vec<Grid>, VolumeError> {
    if bytes.len() as u64 > max_bytes {
        return Err(VolumeError::TooLarge { need: bytes.len() as u64, limit: max_bytes });
    }
    let mut r = Reader(bytes);
    if r.take(8)? != MAGIC {
        return Err(VolumeError::Format("not a tile file"));
    }
    let n = r.u32()? as usize;
    if n > MAX_GRIDS {
        return Err(VolumeError::Format("too many grids"));
    }
    let mut grids = Vec::new();
    for _ in 0..n {
        let l = r.take(2)?;
        let len = usize::from(u16::from_le_bytes([l[0], l[1]]));
        let name = String::from_utf8(r.take(len)?.to_vec()).map_err(|_| VolumeError::Format("grid name is not text"))?;
        let c = r.take(1)?[0];
        let ty = match c {
            1 => Ty::Float,
            3 => Ty::Vec3,
            _ => return Err(VolumeError::Format("components must be 1 or 3")),
        };
        let background = [r.f32()?, r.f32()?, r.f32()?];
        let count = r.u32()? as usize;
        let per_block = 12usize + BLOCK_VOXELS * usize::from(c) * 4;
        if count.checked_mul(per_block).is_none_or(|t| t > r.0.len()) {
            return Err(VolumeError::Format("block count does not fit the data"));
        }
        let mut blocks = BTreeMap::new();
        for _ in 0..count {
            let k = [r.u32()? as i32, r.u32()? as i32, r.u32()? as i32];
            let mut v = Vec::with_capacity(BLOCK_VOXELS * usize::from(c));
            for _ in 0..BLOCK_VOXELS * usize::from(c) {
                v.push(r.f32()?);
            }
            if blocks.insert(k, v).is_some() {
                return Err(VolumeError::Format("duplicate block"));
            }
        }
        grids.push(Grid { name, ty, background, blocks });
    }
    if !r.0.is_empty() {
        return Err(VolumeError::Format("trailing bytes"));
    }
    Ok(grids)
}
