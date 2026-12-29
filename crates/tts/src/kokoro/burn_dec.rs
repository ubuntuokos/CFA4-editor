//! The Kokoro decoder and vocoder convolutions on the GPU through Burn (Vulkan), R3.3 of
//! CFA4-ACCEL-G5-REMAINING-001.
//!
//! The same network as the candle path in [`super::layers`] and [`super::model`] (adaptive
//! residual blocks, the two upsampling stages with Snake residual blocks and source injection,
//! `conv_post`), read from the same fused weights. It is a [`cfa4_ai_runtime::Session`]
//! (graph `kokoro.decoder`): inputs `asr` `[1,512,F]`, `f0` and `n` `[1,1,2F]`, `s` `[1,128]`,
//! `har` `[1,22,T]` (the harmonic source's STFT, made on the CPU); output `spec` `[1,22,T']`.
//! What stays on the CPU: the text and prosody networks (their LSTMs measured no faster on the GPU
//! in the R3.0 spike), the harmonic source and the inverse STFT.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use burn::tensor::ops::{ConvOptions, ConvTransposeOptions};
use burn::tensor::{Device, DeviceKind, Tensor, TensorData, activation, module};
use cfa4_ai_runtime::{AiError, DeviceInfo, ModelRef, Runtime, Session, Tensor as AiTensor, Tensors};
use cfa4_route::{BackendId, Device as RouteDevice, DeviceKind as RouteKind, Task, Vendor};

use super::weights::Weights;

/// The router identity of this runtime.
pub const BACKEND: &str = "burn-vulkan";
/// The router task Kokoro's decoder is routed as.
pub const TASK: &str = "ai.tts.kokoro";

fn bad(e: impl std::fmt::Display) -> AiError {
    AiError::ModelCorrupt(e.to_string())
}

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

/// A weight of the checkpoint as a Burn tensor of rank `N`.
fn get<const N: usize>(w: &Weights, name: &str, dev: &Device) -> Result<Tensor<N>, AiError> {
    let t = w.get(name).map_err(bad)?;
    let dims = t.dims().to_vec();
    if dims.len() != N {
        return Err(bad(format!("weight `{name}` has rank {}, expected {N}", dims.len())));
    }
    let v: Vec<f32> = t.flatten_all().and_then(|t| t.to_vec1()).map_err(bad)?;
    Ok(Tensor::from_data(TensorData::new(v, dims), dev))
}

struct Conv {
    w: Tensor<3>,
    b: Option<Tensor<1>>,
    opts: ConvOptions<1>,
}

impl Conv {
    fn load(w: &Weights, name: &str, pad: usize, stride: usize, dil: usize, groups: usize, dev: &Device) -> Result<Conv, AiError> {
        Ok(Conv {
            w: get(w, &format!("{name}.weight"), dev)?,
            b: get(w, &format!("{name}.bias"), dev).ok(),
            opts: ConvOptions::new([stride], [pad], [dil], groups),
        })
    }

    /// `pad = dil · (k − 1) / 2`: "same" length for stride 1.
    fn same(w: &Weights, name: &str, dil: usize, dev: &Device) -> Result<Conv, AiError> {
        let k = w.get(&format!("{name}.weight")).map_err(bad)?.dims().get(2).copied().unwrap_or(1);
        Conv::load(w, name, dil * k.saturating_sub(1) / 2, 1, dil, 1, dev)
    }

    fn f(&self, x: Tensor<3>) -> Tensor<3> {
        module::conv1d(x, self.w.clone(), self.b.clone(), self.opts.clone())
    }
}

struct ConvT {
    w: Tensor<3>,
    b: Option<Tensor<1>>,
    opts: ConvTransposeOptions<1>,
}

impl ConvT {
    fn load(w: &Weights, name: &str, pad: usize, out_pad: usize, stride: usize, groups: usize, dev: &Device) -> Result<ConvT, AiError> {
        Ok(ConvT {
            w: get(w, &format!("{name}.weight"), dev)?,
            b: get(w, &format!("{name}.bias"), dev).ok(),
            opts: ConvTransposeOptions::new([stride], [pad], [out_pad], [1], groups),
        })
    }

    fn f(&self, x: Tensor<3>) -> Tensor<3> {
        module::conv_transpose1d(x, self.w.clone(), self.b.clone(), self.opts.clone())
    }
}

fn leaky(x: Tensor<3>, slope: f64) -> Tensor<3> {
    activation::leaky_relu(x, slope)
}

/// Normalise over the last dimension (time) without affine.
fn norm_last(x: Tensor<3>, eps: f32) -> Tensor<3> {
    let mean = x.clone().mean_dim(2);
    let xc = x - mean;
    let var = xc.clone().powi_scalar(2).mean_dim(2);
    xc / (var + eps).sqrt()
}

/// Adaptive instance norm: the style `[1,128]` gives a scale and a shift per channel.
struct AdaIn {
    wt: Tensor<2>,
    b: Tensor<2>,
}

impl AdaIn {
    fn load(w: &Weights, name: &str, dev: &Device) -> Result<AdaIn, AiError> {
        let m: Tensor<2> = get(w, &format!("{name}.fc.weight"), dev)?;
        let b: Tensor<1> = get(w, &format!("{name}.fc.bias"), dev)?;
        Ok(AdaIn { wt: m.transpose(), b: b.unsqueeze::<2>() })
    }

    fn f(&self, x: Tensor<3>, s: Tensor<2>) -> Tensor<3> {
        let h = s.matmul(self.wt.clone()) + self.b.clone();
        let c = h.dims()[1] / 2;
        let gamma = (h.clone().narrow(1, 0, c) + 1.0).reshape([1, c, 1]);
        let beta = h.narrow(1, c, c).reshape([1, c, 1]);
        norm_last(x, 1e-5) * gamma + beta
    }
}

/// Nearest-neighbour ×2 along time.
fn upsample2(x: Tensor<3>) -> Tensor<3> {
    let [b, c, t] = x.dims();
    x.reshape([b, c, t, 1]).repeat_dim(3, 2).reshape([b, c, t * 2])
}

struct AdaResBlock {
    norm1: AdaIn,
    norm2: AdaIn,
    conv1: Conv,
    conv2: Conv,
    shortcut: Option<Conv>,
    pool: Option<ConvT>,
}

impl AdaResBlock {
    fn load(w: &Weights, name: &str, upsample: bool, dev: &Device) -> Result<AdaResBlock, AiError> {
        let shortcut = match get::<3>(w, &format!("{name}.conv1x1.weight"), dev) {
            Ok(sw) => Some(Conv { w: sw, b: None, opts: ConvOptions::new([1], [0], [1], 1) }),
            Err(_) => None,
        };
        let pool = if upsample {
            let c = w.get(&format!("{name}.pool.weight")).map_err(bad)?.dim(0).map_err(bad)?;
            Some(ConvT::load(w, &format!("{name}.pool"), 1, 1, 2, c, dev)?)
        } else {
            None
        };
        Ok(AdaResBlock {
            norm1: AdaIn::load(w, &format!("{name}.norm1"), dev)?,
            norm2: AdaIn::load(w, &format!("{name}.norm2"), dev)?,
            conv1: Conv::same(w, &format!("{name}.conv1"), 1, dev)?,
            conv2: Conv::same(w, &format!("{name}.conv2"), 1, dev)?,
            shortcut,
            pool,
        })
    }

    fn f(&self, x: Tensor<3>, s: &Tensor<2>) -> Tensor<3> {
        let mut r = leaky(self.norm1.f(x.clone(), s.clone()), 0.2);
        if let Some(p) = &self.pool {
            r = p.f(r);
        }
        r = self.conv1.f(r);
        r = leaky(self.norm2.f(r, s.clone()), 0.2);
        r = self.conv2.f(r);
        let mut sc = x;
        if self.pool.is_some() {
            sc = upsample2(sc);
        }
        if let Some(c) = &self.shortcut {
            sc = c.f(sc);
        }
        (r + sc) / std::f32::consts::SQRT_2
    }
}

/// Snake activation `x + sin²(αx) / α`, α learned per channel.
fn snake(x: Tensor<3>, alpha: &Tensor<3>) -> Tensor<3> {
    let s2 = (x.clone() * alpha.clone()).sin().powi_scalar(2);
    x + s2 / (alpha.clone() + 1e-9)
}

struct SnakeResBlock {
    convs1: Vec<Conv>,
    convs2: Vec<Conv>,
    adain1: Vec<AdaIn>,
    adain2: Vec<AdaIn>,
    alpha1: Vec<Tensor<3>>,
    alpha2: Vec<Tensor<3>>,
}

impl SnakeResBlock {
    fn load(w: &Weights, name: &str, dilations: [usize; 3], dev: &Device) -> Result<SnakeResBlock, AiError> {
        let mut b = SnakeResBlock { convs1: vec![], convs2: vec![], adain1: vec![], adain2: vec![], alpha1: vec![], alpha2: vec![] };
        for (j, d) in dilations.iter().enumerate() {
            b.convs1.push(Conv::same(w, &format!("{name}.convs1.{j}"), *d, dev)?);
            b.convs2.push(Conv::same(w, &format!("{name}.convs2.{j}"), 1, dev)?);
            b.adain1.push(AdaIn::load(w, &format!("{name}.adain1.{j}"), dev)?);
            b.adain2.push(AdaIn::load(w, &format!("{name}.adain2.{j}"), dev)?);
            b.alpha1.push(get(w, &format!("{name}.alpha1.{j}"), dev)?);
            b.alpha2.push(get(w, &format!("{name}.alpha2.{j}"), dev)?);
        }
        Ok(b)
    }

    fn f(&self, x: Tensor<3>, s: &Tensor<2>) -> Tensor<3> {
        let mut x = x;
        for j in 0..self.convs1.len() {
            let (Some(c1), Some(c2), Some(n1), Some(n2), Some(a1), Some(a2)) =
                (self.convs1.get(j), self.convs2.get(j), self.adain1.get(j), self.adain2.get(j), self.alpha1.get(j), self.alpha2.get(j))
            else {
                break;
            };
            let mut t = snake(n1.f(x.clone(), s.clone()), a1);
            t = c1.f(t);
            t = snake(n2.f(t, s.clone()), a2);
            t = c2.f(t);
            x = x + t;
        }
        x
    }
}

/// The loaded decoder and vocoder convolutions on a device.
pub struct BurnDecoder {
    f0_conv: Conv,
    n_conv: Conv,
    encode: AdaResBlock,
    decode: Vec<(AdaResBlock, bool)>,
    asr_res: Conv,
    noise_convs: Vec<Conv>,
    noise_res: Vec<SnakeResBlock>,
    ups: Vec<ConvT>,
    resblocks: Vec<SnakeResBlock>,
    conv_post: Conv,
    info: DeviceInfo,
    device: Device,
}

impl BurnDecoder {
    pub(crate) fn load(w: &Weights, device: Device, info: DeviceInfo) -> Result<BurnDecoder, AiError> {
        let d = &device;
        let g = "decoder.generator";
        let dil = [1, 3, 5];
        let mut decode = Vec::new();
        for i in 0..4 {
            decode.push((AdaResBlock::load(w, &format!("decoder.decode.{i}"), i == 3, d)?, i == 3));
        }
        let mut resblocks = Vec::new();
        for i in 0..6 {
            resblocks.push(SnakeResBlock::load(w, &format!("{g}.resblocks.{i}"), dil, d)?);
        }
        Ok(BurnDecoder {
            f0_conv: Conv::load(w, "decoder.F0_conv", 1, 2, 1, 1, d)?,
            n_conv: Conv::load(w, "decoder.N_conv", 1, 2, 1, 1, d)?,
            encode: AdaResBlock::load(w, "decoder.encode", false, d)?,
            decode,
            asr_res: Conv::load(w, "decoder.asr_res.0", 0, 1, 1, 1, d)?,
            noise_convs: vec![Conv::load(w, &format!("{g}.noise_convs.0"), 3, 6, 1, 1, d)?, Conv::load(w, &format!("{g}.noise_convs.1"), 0, 1, 1, 1, d)?],
            noise_res: vec![SnakeResBlock::load(w, &format!("{g}.noise_res.0"), dil, d)?, SnakeResBlock::load(w, &format!("{g}.noise_res.1"), dil, d)?],
            ups: vec![ConvT::load(w, &format!("{g}.ups.0"), 5, 0, 10, 1, d)?, ConvT::load(w, &format!("{g}.ups.1"), 3, 0, 6, 1, d)?],
            resblocks,
            conv_post: Conv::same(w, &format!("{g}.conv_post"), 1, d)?,
            info,
            device,
        })
    }

    fn input(&self, inputs: &Tensors, name: &str, rank_shape: &[usize]) -> Result<TensorData, AiError> {
        let t = inputs.require(name)?;
        let data = t.as_f32().ok_or_else(|| AiError::InvalidInput(format!("`{name}` must be f32")))?;
        let s = t.shape();
        let ok = s.len() == rank_shape.len() && s.iter().zip(rank_shape).all(|(a, b)| *b == 0 || a == b);
        if !ok {
            return Err(AiError::InvalidInput(format!("`{name}` has shape {s:?}, expected {rank_shape:?} (0 = any length)")));
        }
        Ok(TensorData::new(data.to_vec(), s.to_vec()))
    }

    fn forward(&self, asr: Tensor<3>, f0: Tensor<3>, n: Tensor<3>, s: Tensor<2>, har: Tensor<3>) -> Tensor<3> {
        let f = self.f0_conv.f(f0);
        let nn = self.n_conv.f(n);
        let frames = asr.dims()[2].min(f.dims()[2]).min(nn.dims()[2]);
        let asr = asr.narrow(2, 0, frames);
        let f = f.narrow(2, 0, frames);
        let nn = nn.narrow(2, 0, frames);
        let mut x = self.encode.f(Tensor::cat(vec![asr.clone(), f.clone(), nn.clone()], 1), &s);
        let res = self.asr_res.f(asr);
        let mut concat = true;
        for (b, up) in &self.decode {
            if concat {
                x = Tensor::cat(vec![x, res.clone(), f.clone(), nn.clone()], 1);
            }
            x = b.f(x, &s);
            if *up {
                concat = false;
            }
        }
        for i in 0..2 {
            let (Some(nc), Some(nr), Some(up)) = (self.noise_convs.get(i), self.noise_res.get(i), self.ups.get(i)) else { break };
            x = leaky(x, 0.1);
            let xs = nr.f(nc.f(har.clone()), &s);
            x = up.f(x);
            if i == 1 {
                // reflection pad one frame on the left
                let first = x.clone().narrow(2, 1, 1);
                x = Tensor::cat(vec![first, x], 2);
            }
            let t = x.dims()[2].min(xs.dims()[2]);
            x = x.narrow(2, 0, t) + xs.narrow(2, 0, t);
            let mut acc: Option<Tensor<3>> = None;
            for j in 0..3 {
                let Some(rb) = self.resblocks.get(i * 3 + j) else { break };
                let y = rb.f(x.clone(), &s);
                acc = Some(match acc {
                    Some(a) => a + y,
                    None => y,
                });
            }
            if let Some(a) = acc {
                x = a / 3.0;
            }
        }
        x = leaky(x, 0.01);
        self.conv_post.f(x)
    }
}

impl Session for BurnDecoder {
    fn device_info(&self) -> DeviceInfo {
        self.info.clone()
    }

    fn run(&mut self, inputs: &Tensors) -> Result<Tensors, AiError> {
        let asr = self.input(inputs, "asr", &[1, 512, 0])?;
        let f0 = self.input(inputs, "f0", &[1, 1, 0])?;
        let n = self.input(inputs, "n", &[1, 1, 0])?;
        let s = self.input(inputs, "s", &[1, 128])?;
        let har = self.input(inputs, "har", &[1, 22, 0])?;
        let this = &*self;
        let (v, dims) = catch_unwind(AssertUnwindSafe(|| {
            let d = &this.device;
            let y =
                this.forward(Tensor::from_data(asr, d), Tensor::from_data(f0, d), Tensor::from_data(n, d), Tensor::from_data(s, d), Tensor::from_data(har, d));
            let dims = y.dims();
            y.into_data().try_to_vec::<f32>().map(|v| (v, dims)).map_err(|e| AiError::Other(format!("{e:?}")))
        }))
        .map_err(|p| classify(&panic_text(p)))??;
        let mut r = Tensors::new();
        r.insert("spec", AiTensor::f32(dims.to_vec(), v)?)?;
        Ok(r)
    }
}

/// The Burn-on-Vulkan runtime of the Kokoro decoder, registered in the router as `burn-vulkan`.
pub struct BurnVulkanRuntime {
    id: BackendId,
}

impl BurnVulkanRuntime {
    pub fn new() -> Result<Arc<Self>, AiError> {
        let id = BackendId::new(BACKEND).map_err(|e| AiError::Other(e.to_string()))?;
        Ok(Arc::new(Self { id }))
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
        if task.id.as_str() != TASK {
            return Err("this runtime runs only the Kokoro decoder".into());
        }
        Ok(())
    }

    fn load(&self, model: &ModelRef, device: &RouteDevice) -> Result<Box<dyn Session>, AiError> {
        if model.graph != "kokoro.decoder" {
            return Err(AiError::Unsupported(format!("graph `{}`", model.graph)));
        }
        let file = model.files.first().ok_or_else(|| AiError::InvalidInput("no checkpoint file".into()))?;
        let w = Weights::load(file).map_err(|e| AiError::ModelCorrupt(e.to_string()))?;
        let kind = adapter_kind(device).map_err(AiError::Unsupported)?;
        let info = DeviceInfo { backend: self.id.clone(), device: device.id.to_string(), name: device.name.clone() };
        let dec = catch_unwind(AssertUnwindSafe(|| BurnDecoder::load(&w, Device::vulkan(kind), info))).map_err(|p| classify(&panic_text(p)))??;
        Ok(Box::new(dec))
    }
}

/// The Burn device kind of the Vulkan adapter that is the router's `device`: the adapter with the
/// same PCI vendor and device id, never the default one (Vulkan's adapter order differs from
/// sysfs and `nvidia-smi`; the reference machine lists the display card first).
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
    let mut discrete = 0usize;
    let mut integrated = 0usize;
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
            return Ok(if kind == wgpu::DeviceType::DiscreteGpu { DeviceKind::DiscreteGpu(idx) } else { DeviceKind::IntegratedGpu(idx) });
        }
    }
    Err("no Vulkan adapter matches this device".into())
}

#[cfg(test)]
#[path = "burn_dec_tests.rs"]
mod tests;
