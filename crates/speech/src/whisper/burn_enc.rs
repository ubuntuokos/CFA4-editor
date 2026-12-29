//! The Whisper encoder on the GPU through Burn (Vulkan), R3.2 of CFA4-ACCEL-G5-REMAINING-001.
//!
//! The same network as [`super::model::Encoder`] (two convolutions with GELU, position table,
//! pre-LayerNorm self-attention blocks, final LayerNorm), written against Burn tensors and read
//! from the same Hugging Face safetensors file. It is a [`cfa4_ai_runtime::Session`]: input
//! `mel` (1, n_mels, 3000), output `audio_features` (1, 1500, d). The router picks the device
//! (`ai.speech.whisper`, `burn-vulkan`); [`adapter_kind`] turns that choice into the matching
//! Vulkan adapter, because Vulkan lists the adapters in its own order (on the reference machine
//! the display card first), so the default adapter would be the wrong one.
//!
//! Measured in the R3.0 spike (docs/audit/R3.0-burn-spike.md): ≈17× faster than candle on eight
//! cores, relative L2 difference 7e-6, 805 MiB for the small model.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use burn::tensor::ops::ConvOptions;
use burn::tensor::{Device, DeviceKind, Tensor, TensorData, activation, module};
use cfa4_ai_runtime::{AiError, DeviceInfo, ModelRef, Runtime, Session, Tensor as AiTensor, Tensors};
use cfa4_route::{BackendId, Device as RouteDevice, DeviceKind as RouteKind, Task, Vendor};
use safetensors::SafeTensors;

use super::model::Config;

/// Mel frames of one window.
const N_FRAMES: usize = 3000;
/// Largest weight file we read (the biggest Whisper model is 3 GiB).
const MAX_WEIGHTS_BYTES: u64 = 4 << 30;

/// The router identity of this runtime.
pub const BACKEND: &str = "burn-vulkan";

fn corrupt(msg: impl Into<String>) -> AiError {
    AiError::ModelCorrupt(msg.into())
}

/// Maps a panic or error text of the GPU stack to the error class the router acts on.
fn classify(text: &str) -> AiError {
    let l = text.to_lowercase();
    if l.contains("out of memory") || l.contains("out_of_memory") || l.contains("outofmemory") {
        AiError::OutOfMemory(text.to_owned())
    } else if l.contains("lost") || l.contains("device") {
        AiError::DeviceLost(text.to_owned())
    } else {
        AiError::Other(text.to_owned())
    }
}

fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_else(|| "the GPU stack panicked".into())
}

struct Lin {
    wt: Tensor<3>,
    b: Option<Tensor<3>>,
}

struct Ln {
    w: Tensor<3>,
    b: Tensor<3>,
}

struct Layer {
    q: Lin,
    k: Lin,
    v: Lin,
    o: Lin,
    ln1: Ln,
    fc1: Lin,
    fc2: Lin,
    ln2: Ln,
}

/// The loaded encoder weights on a device.
pub struct BurnEncoder {
    c1w: Tensor<3>,
    c1b: Tensor<1>,
    c2w: Tensor<3>,
    c2b: Tensor<1>,
    pos: Tensor<3>,
    layers: Vec<Layer>,
    ln: Ln,
    heads: usize,
    n_mels: usize,
    d: usize,
    info: DeviceInfo,
    device: Device,
}

fn f32s(st: &SafeTensors<'_>, name: &str) -> Result<(Vec<f32>, Vec<usize>), AiError> {
    let t = st.tensor(name).map_err(|e| corrupt(format!("{name}: {e}")))?;
    if t.dtype() != safetensors::Dtype::F32 {
        return Err(corrupt(format!("{name}: only f32 weights are supported")));
    }
    let v = t.data().chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    Ok((v, t.shape().to_vec()))
}

fn expect_shape(name: &str, got: &[usize], want: &[usize]) -> Result<(), AiError> {
    if got == want { Ok(()) } else { Err(corrupt(format!("{name}: shape {got:?}, expected {want:?}"))) }
}

fn t1(st: &SafeTensors<'_>, n: &str, len: usize, dev: &Device) -> Result<Tensor<1>, AiError> {
    let (v, s) = f32s(st, n)?;
    expect_shape(n, &s, &[len])?;
    Ok(Tensor::from_data(TensorData::new(v, s), dev))
}

fn t3(st: &SafeTensors<'_>, n: &str, shape: [usize; 3], dev: &Device) -> Result<Tensor<3>, AiError> {
    let (v, s) = f32s(st, n)?;
    expect_shape(n, &s, &shape)?;
    Ok(Tensor::from_data(TensorData::new(v, s), dev))
}

fn lin(st: &SafeTensors<'_>, p: &str, inp: usize, out: usize, bias: bool, dev: &Device) -> Result<Lin, AiError> {
    let name = format!("{p}.weight");
    let (v, s) = f32s(st, &name)?;
    expect_shape(&name, &s, &[out, inp])?;
    let w: Tensor<2> = Tensor::from_data(TensorData::new(v, s), dev);
    let b = if bias { Some(t1(st, &format!("{p}.bias"), out, dev)?.reshape([1, 1, -1])) } else { None };
    Ok(Lin { wt: w.transpose().unsqueeze::<3>(), b })
}

fn ln(st: &SafeTensors<'_>, p: &str, d: usize, dev: &Device) -> Result<Ln, AiError> {
    Ok(Ln { w: t1(st, &format!("{p}.weight"), d, dev)?.reshape([1, 1, -1]), b: t1(st, &format!("{p}.bias"), d, dev)?.reshape([1, 1, -1]) })
}

impl Lin {
    fn f(&self, x: Tensor<3>) -> Tensor<3> {
        let y = x.matmul(self.wt.clone());
        match &self.b {
            Some(b) => y + b.clone(),
            None => y,
        }
    }
}

impl Ln {
    fn f(&self, x: Tensor<3>) -> Tensor<3> {
        let mu = x.clone().mean_dim(2);
        let xc = x - mu;
        let var = xc.clone().powi_scalar(2).mean_dim(2);
        xc / (var + 1e-5f32).sqrt() * self.w.clone() + self.b.clone()
    }
}

impl BurnEncoder {
    /// Reads the encoder weights of `weights` (a Hugging Face `model.safetensors`) onto `device`.
    pub fn load(cfg: &Config, weights: &[u8], device: Device, info: DeviceInfo) -> Result<Self, AiError> {
        let (d, n_mels) = (cfg.d_model, cfg.num_mel_bins);
        if d == 0 || cfg.encoder_attention_heads == 0 || !d.is_multiple_of(cfg.encoder_attention_heads) || cfg.encoder_layers > 256 || d > 8192 || n_mels > 1024
        {
            return Err(corrupt("implausible encoder configuration"));
        }
        let st = SafeTensors::deserialize(weights).map_err(|e| corrupt(format!("model.safetensors: {e}")))?;
        let p = "model.encoder";
        let mut layers = Vec::with_capacity(cfg.encoder_layers);
        for i in 0..cfg.encoder_layers {
            let l = format!("{p}.layers.{i}");
            layers.push(Layer {
                q: lin(&st, &format!("{l}.self_attn.q_proj"), d, d, true, &device)?,
                k: lin(&st, &format!("{l}.self_attn.k_proj"), d, d, false, &device)?,
                v: lin(&st, &format!("{l}.self_attn.v_proj"), d, d, true, &device)?,
                o: lin(&st, &format!("{l}.self_attn.out_proj"), d, d, true, &device)?,
                ln1: ln(&st, &format!("{l}.self_attn_layer_norm"), d, &device)?,
                fc1: lin(&st, &format!("{l}.fc1"), d, 4 * d, true, &device)?,
                fc2: lin(&st, &format!("{l}.fc2"), 4 * d, d, true, &device)?,
                ln2: ln(&st, &format!("{l}.final_layer_norm"), d, &device)?,
            });
        }
        let (pv, ps) = f32s(&st, &format!("{p}.embed_positions.weight"))?;
        expect_shape("embed_positions.weight", &ps, &[cfg.max_source_positions, d])?;
        let pos: Tensor<2> = Tensor::from_data(TensorData::new(pv, ps), &device);
        Ok(Self {
            c1w: t3(&st, &format!("{p}.conv1.weight"), [d, n_mels, 3], &device)?,
            c1b: t1(&st, &format!("{p}.conv1.bias"), d, &device)?,
            c2w: t3(&st, &format!("{p}.conv2.weight"), [d, d, 3], &device)?,
            c2b: t1(&st, &format!("{p}.conv2.bias"), d, &device)?,
            pos: pos.unsqueeze::<3>(),
            layers,
            ln: ln(&st, &format!("{p}.layer_norm"), d, &device)?,
            heads: cfg.encoder_attention_heads,
            n_mels,
            d,
            info,
            device,
        })
    }

    fn forward(&self, mel: Tensor<3>) -> Result<Tensor<3>, AiError> {
        let x = activation::gelu(module::conv1d(mel, self.c1w.clone(), Some(self.c1b.clone()), ConvOptions::new([1], [1], [1], 1)));
        let x = activation::gelu(module::conv1d(x, self.c2w.clone(), Some(self.c2b.clone()), ConvOptions::new([2], [1], [1], 1)));
        let x = x.swap_dims(1, 2);
        let [_, t, d] = x.dims();
        let [_, tp, _] = self.pos.dims();
        if t > tp {
            return Err(AiError::InvalidInput(format!("{t} audio frames but only {tp} positions")));
        }
        let mut x = x + self.pos.clone().narrow(1, 0, t);
        let (h, dh) = (self.heads, d / self.heads);
        for l in &self.layers {
            let y = l.ln1.f(x.clone());
            let split = |z: Tensor<3>| z.reshape([1, t, h, dh]).swap_dims(1, 2);
            let q = split(l.q.f(y.clone())).mul_scalar((dh as f32).powf(-0.5));
            let k = split(l.k.f(y.clone()));
            let v = split(l.v.f(y));
            let w = activation::softmax(q.matmul(k.swap_dims(2, 3)), 3);
            let a = w.matmul(v).swap_dims(1, 2).reshape([1, t, d]);
            x = x + l.o.f(a);
            let m = l.fc2.f(activation::gelu(l.fc1.f(l.ln2.f(x.clone()))));
            x = x + m;
        }
        Ok(self.ln.f(x))
    }
}

impl Session for BurnEncoder {
    fn device_info(&self) -> DeviceInfo {
        self.info.clone()
    }

    fn run(&mut self, inputs: &Tensors) -> Result<Tensors, AiError> {
        let mel = inputs.require("mel")?;
        let data = mel.as_f32().ok_or_else(|| AiError::InvalidInput("`mel` must be f32".into()))?;
        if mel.shape() != [1, self.n_mels, N_FRAMES] {
            return Err(AiError::InvalidInput(format!("`mel` has shape {:?}, expected [1, {}, {N_FRAMES}]", mel.shape(), self.n_mels)));
        }
        let this = &*self;
        let out = catch_unwind(AssertUnwindSafe(|| {
            let m: Tensor<3> = Tensor::from_data(TensorData::new(data.to_vec(), [1, this.n_mels, N_FRAMES]), &this.device);
            this.forward(m).and_then(|y| {
                let dims = y.dims();
                y.into_data().try_to_vec::<f32>().map(|v| (v, dims)).map_err(|e| AiError::Other(format!("{e:?}")))
            })
        }))
        .map_err(|p| classify(&panic_text(p)))??;
        let (v, dims) = out;
        let mut r = Tensors::new();
        r.insert("audio_features", AiTensor::f32(dims.to_vec(), v)?)?;
        debug_assert_eq!(dims[2], self.d);
        Ok(r)
    }
}

/// The Burn-on-Vulkan runtime registered in the router as `burn-vulkan`.
pub struct BurnVulkanRuntime {
    id: BackendId,
    config: Config,
}

impl BurnVulkanRuntime {
    /// A runtime for the model with this `config.json`.
    pub fn new(config: Config) -> Result<Arc<Self>, AiError> {
        let id = BackendId::new(BACKEND).map_err(|e| AiError::Other(e.to_string()))?;
        Ok(Arc::new(Self { id, config }))
    }
}

impl Runtime for BurnVulkanRuntime {
    fn backend_id(&self) -> &BackendId {
        &self.id
    }

    fn device_kinds(&self) -> &[RouteKind] {
        &[RouteKind::Gpu]
    }

    fn accepts(&self, task: &Task, _device: &RouteDevice) -> Result<(), String> {
        if task.id.as_str() != "ai.speech.whisper" {
            return Err("this runtime runs only the Whisper encoder".into());
        }
        Ok(())
    }

    fn load(&self, model: &ModelRef, device: &RouteDevice) -> Result<Box<dyn Session>, AiError> {
        if model.graph != "encoder" {
            return Err(AiError::Unsupported(format!("graph `{}`", model.graph)));
        }
        let file = model.files.first().ok_or_else(|| AiError::InvalidInput("no weight file".into()))?;
        let size = std::fs::metadata(file).map_err(|e| AiError::InvalidInput(format!("{}: {e}", file.display())))?.len();
        if size > MAX_WEIGHTS_BYTES {
            return Err(corrupt("weight file is implausibly large"));
        }
        let bytes = std::fs::read(file).map_err(|e| AiError::InvalidInput(format!("{}: {e}", file.display())))?;
        let kind = adapter_kind(device).map_err(AiError::Unsupported)?;
        let info = DeviceInfo { backend: self.id.clone(), device: device.id.to_string(), name: device.name.clone() };
        let (cfg, id) = (self.config.clone(), info);
        let enc = catch_unwind(AssertUnwindSafe(|| BurnEncoder::load(&cfg, &bytes, Device::vulkan(kind), id))).map_err(|p| classify(&panic_text(p)))??;
        Ok(Box::new(enc))
    }
}

/// The Burn device kind of the Vulkan adapter that is the router's `device`: the discrete GPU
/// with the same PCI vendor and device id. Vulkan's adapter order differs from the order of
/// `nvidia-smi` or sysfs (the reference machine lists the A1000, the display card, first), so
/// the router's choice must be matched explicitly and never left to the default adapter.
pub fn adapter_kind(device: &RouteDevice) -> Result<DeviceKind, String> {
    let want_vendor = match device.vendor {
        Vendor::Nvidia => 0x10de,
        Vendor::Amd => 0x1002,
        Vendor::Intel => 0x8086,
        _ => return Err("the device's maker is not known to Vulkan".into()),
    };
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let infos: Vec<(u32, u32, wgpu::DeviceType)> = adapters.iter().map(|a| a.get_info()).map(|i| (i.vendor, i.device, i.device_type)).collect();
    pick(&infos, want_vendor, device.pci_device)
}

/// `infos`: (PCI vendor id, PCI device id, adapter type) in Vulkan's order.
fn pick(infos: &[(u32, u32, wgpu::DeviceType)], vendor: u32, pci_device: Option<u16>) -> Result<DeviceKind, String> {
    let mut discrete = 0u32;
    let mut integrated = 0u32;
    for &(v, dev, kind) in infos {
        let idx = match kind {
            wgpu::DeviceType::DiscreteGpu => {
                discrete += 1;
                discrete - 1
            }
            wgpu::DeviceType::IntegratedGpu => {
                integrated += 1;
                integrated - 1
            }
            _ => continue,
        };
        if v == vendor && pci_device.is_none_or(|p| u32::from(p) == dev) {
            return Ok(if kind == wgpu::DeviceType::DiscreteGpu { DeviceKind::DiscreteGpu(idx as usize) } else { DeviceKind::IntegratedGpu(idx as usize) });
        }
    }
    Err("no Vulkan adapter matches this device".into())
}

#[cfg(test)]
#[path = "burn_enc_tests.rs"]
mod tests;
