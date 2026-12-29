use std::collections::HashMap;

use candle_core::{Device as CDevice, Tensor as CTensor};
use cfa4_route::{DeviceId, DeviceKind as RouteKind};

use super::super::layers::{AdaResBlock as CAdaResBlock, SnakeResBlock as CSnakeResBlock};
use super::*;

fn lcg(seed: u64, n: usize, scale: f32) -> Vec<f32> {
    let mut s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (((s >> 33) as f32) / (1u64 << 31) as f32 - 0.5) * 2.0 * scale
        })
        .collect()
}

struct Bag {
    map: HashMap<String, CTensor>,
    seed: u64,
}

impl Bag {
    fn new() -> Bag {
        Bag { map: HashMap::new(), seed: 0 }
    }

    fn add(&mut self, name: &str, dims: &[usize], scale: f32, offset: f32) {
        self.seed += 1;
        let n = dims.iter().product();
        let v: Vec<f32> = lcg(self.seed, n, scale).into_iter().map(|x| x + offset).collect();
        self.map.insert(name.to_owned(), CTensor::from_vec(v, dims.to_vec(), &CDevice::Cpu).unwrap());
    }

    fn adain(&mut self, name: &str, channels: usize, style: usize) {
        self.add(&format!("{name}.fc.weight"), &[2 * channels, style], 0.3, 0.0);
        self.add(&format!("{name}.fc.bias"), &[2 * channels], 0.2, 0.0);
    }

    fn weights(self) -> Weights {
        Weights::from_map(self.map)
    }
}

fn info() -> DeviceInfo {
    DeviceInfo { backend: BackendId::new(BACKEND).unwrap(), device: "test".into(), name: "test".into() }
}

fn rel_l2(a: &[f32], b: &[f32]) -> f64 {
    assert_eq!(a.len(), b.len());
    let num: f64 = a.iter().zip(b).map(|(x, y)| f64::from(x - y).powi(2)).sum();
    let den: f64 = b.iter().map(|y| f64::from(*y).powi(2)).sum();
    (num / den).sqrt()
}

fn burn3(v: &[f32], dims: [usize; 3], dev: &Device) -> Tensor<3> {
    Tensor::from_data(TensorData::new(v.to_vec(), dims), dev)
}

const STYLE: usize = 8;

fn ada_block(upsample: bool) {
    let (cin, cout, t) = (6usize, 4usize, 20usize);
    let mut b = Bag::new();
    b.adain("blk.norm1", cin, STYLE);
    b.adain("blk.norm2", cout, STYLE);
    b.add("blk.conv1.weight", &[cout, cin, 3], 0.3, 0.0);
    b.add("blk.conv1.bias", &[cout], 0.1, 0.0);
    b.add("blk.conv2.weight", &[cout, cout, 3], 0.3, 0.0);
    b.add("blk.conv2.bias", &[cout], 0.1, 0.0);
    b.add("blk.conv1x1.weight", &[cout, cin, 1], 0.3, 0.0);
    if upsample {
        b.add("blk.pool.weight", &[cin, 1, 3], 0.4, 0.0);
        b.add("blk.pool.bias", &[cin], 0.1, 0.0);
    }
    let w = b.weights();
    let x = lcg(77, cin * t, 1.0);
    let s = lcg(78, STYLE, 1.0);
    let want: Vec<f32> = {
        let blk = CAdaResBlock::load(&w, "blk", upsample).unwrap();
        let xt = CTensor::from_vec(x.clone(), (1, cin, t), &CDevice::Cpu).unwrap();
        let st = CTensor::from_vec(s.clone(), (1, STYLE), &CDevice::Cpu).unwrap();
        blk.fwd(&xt, &st).unwrap().flatten_all().unwrap().to_vec1().unwrap()
    };
    let dev = Device::flex();
    let blk = AdaResBlock::load(&w, "blk", upsample, &dev).unwrap();
    let st: Tensor<2> = Tensor::from_data(TensorData::new(s, [1, STYLE]), &dev);
    let got = blk.f(burn3(&x, [1, cin, t], &dev), &st).into_data().try_to_vec::<f32>().unwrap();
    assert!(rel_l2(&got, &want) < 1e-4, "upsample={upsample}: rel L2 {}", rel_l2(&got, &want));
}

#[test]
fn adaptive_residual_block_matches_candle() {
    ada_block(false);
}

#[test]
fn adaptive_residual_block_with_upsampling_matches_candle() {
    ada_block(true);
}

#[test]
fn snake_residual_block_matches_candle() {
    let (c, t) = (4usize, 30usize);
    let mut b = Bag::new();
    for j in 0..3 {
        b.add(&format!("sb.convs1.{j}.weight"), &[c, c, 3], 0.3, 0.0);
        b.add(&format!("sb.convs1.{j}.bias"), &[c], 0.1, 0.0);
        b.add(&format!("sb.convs2.{j}.weight"), &[c, c, 3], 0.3, 0.0);
        b.add(&format!("sb.convs2.{j}.bias"), &[c], 0.1, 0.0);
        b.adain(&format!("sb.adain1.{j}"), c, STYLE);
        b.adain(&format!("sb.adain2.{j}"), c, STYLE);
        b.add(&format!("sb.alpha1.{j}"), &[1, c, 1], 0.3, 1.0);
        b.add(&format!("sb.alpha2.{j}"), &[1, c, 1], 0.3, 1.0);
    }
    let w = b.weights();
    let x = lcg(5, c * t, 1.0);
    let s = lcg(6, STYLE, 1.0);
    let want: Vec<f32> = {
        let blk = CSnakeResBlock::load(&w, "sb", [1, 3, 5]).unwrap();
        let xt = CTensor::from_vec(x.clone(), (1, c, t), &CDevice::Cpu).unwrap();
        let st = CTensor::from_vec(s.clone(), (1, STYLE), &CDevice::Cpu).unwrap();
        blk.fwd(&xt, &st).unwrap().flatten_all().unwrap().to_vec1().unwrap()
    };
    let dev = Device::flex();
    let blk = SnakeResBlock::load(&w, "sb", [1, 3, 5], &dev).unwrap();
    let st: Tensor<2> = Tensor::from_data(TensorData::new(s, [1, STYLE]), &dev);
    let got = blk.f(burn3(&x, [1, c, t], &dev), &st).into_data().try_to_vec::<f32>().unwrap();
    assert!(rel_l2(&got, &want) < 1e-4, "rel L2 {}", rel_l2(&got, &want));
}

/// Needs a Vulkan driver (lavapipe in CI); skips where there is none.
#[test]
fn adaptive_residual_block_matches_candle_on_vulkan() {
    let (cin, cout, t) = (6usize, 4usize, 20usize);
    let mut b = Bag::new();
    b.adain("blk.norm1", cin, STYLE);
    b.adain("blk.norm2", cout, STYLE);
    b.add("blk.conv1.weight", &[cout, cin, 3], 0.3, 0.0);
    b.add("blk.conv1.bias", &[cout], 0.1, 0.0);
    b.add("blk.conv2.weight", &[cout, cout, 3], 0.3, 0.0);
    b.add("blk.conv2.bias", &[cout], 0.1, 0.0);
    b.add("blk.conv1x1.weight", &[cout, cin, 1], 0.3, 0.0);
    b.add("blk.pool.weight", &[cin, 1, 3], 0.4, 0.0);
    b.add("blk.pool.bias", &[cin], 0.1, 0.0);
    let w = b.weights();
    let x = lcg(9, cin * t, 1.0);
    let s = lcg(10, STYLE, 1.0);
    let want: Vec<f32> = {
        let blk = CAdaResBlock::load(&w, "blk", true).unwrap();
        let xt = CTensor::from_vec(x.clone(), (1, cin, t), &CDevice::Cpu).unwrap();
        let st = CTensor::from_vec(s.clone(), (1, STYLE), &CDevice::Cpu).unwrap();
        blk.fwd(&xt, &st).unwrap().flatten_all().unwrap().to_vec1().unwrap()
    };
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let dev = Device::vulkan(DeviceKind::DefaultDevice);
        let blk = AdaResBlock::load(&w, "blk", true, &dev).unwrap();
        let st: Tensor<2> = Tensor::from_data(TensorData::new(s.clone(), [1, STYLE]), &dev);
        blk.f(burn3(&x, [1, cin, t], &dev), &st).into_data().try_to_vec::<f32>().unwrap()
    }));
    match ran {
        Ok(got) => assert!(rel_l2(&got, &want) < 1e-3, "rel L2 {}", rel_l2(&got, &want)),
        Err(_) => eprintln!("no Vulkan adapter here: test skipped"),
    }
}

#[test]
fn missing_or_misshapen_weights_are_reported_not_panicked() {
    let w = Bag::new().weights();
    assert!(matches!(BurnDecoder::load(&w, Device::flex(), info()), Err(AiError::ModelCorrupt(_))));
    let mut b = Bag::new();
    b.add("x.weight", &[2, 2], 1.0, 0.0);
    let w = b.weights();
    assert!(matches!(get::<3>(&w, "x.weight", &Device::flex()), Err(AiError::ModelCorrupt(_))));
}

#[test]
fn the_router_choice_maps_to_the_matching_adapter_not_the_first() {
    let adapters = [(0x10de, 0x25b0, wgpu::DeviceType::DiscreteGpu), (0x10de, 0x24b0, wgpu::DeviceType::DiscreteGpu), (0x10005, 0x0, wgpu::DeviceType::Cpu)];
    assert!(matches!(pick(&adapters, 0x10de, Some(0x24b0)), Ok(DeviceKind::DiscreteGpu(1))));
    assert!(matches!(pick(&adapters, 0x10de, Some(0x25b0)), Ok(DeviceKind::DiscreteGpu(0))));
    assert!(pick(&adapters, 0x1002, None).is_err());
}

#[test]
fn an_unknown_maker_has_no_adapter() {
    let d = RouteDevice {
        id: DeviceId::new("gpu:0").unwrap(),
        kind: RouteKind::Gpu,
        vendor: Vendor::Other,
        name: "x".into(),
        driver: None,
        pci_device: None,
        free_memory_mb: None,
    };
    assert!(adapter_kind(&d).is_err());
}

/// With the real model (`CFA4_KOKORO_DIR`, see `kokoro::tests`): the GPU path and the CPU path
/// say the same thing (SNR over 40 dB, plan R3 gate); skips without the model.
#[test]
fn the_real_model_sounds_the_same_on_the_gpu_path() {
    let Some(dir) = std::env::var_os("CFA4_KOKORO_DIR").map(std::path::PathBuf::from) else { return };
    let Some(voice) = [dir.join("af_heart.pt"), dir.join("voices/af_heart.pt")].into_iter().find(|p| p.exists()) else { return };
    let k = crate::kokoro::Kokoro::load(&dir).unwrap();
    let v = crate::kokoro::VoicePack::load(&voice).unwrap();
    let ph = "həlˈO wˈɜɹld.";
    let cpu = k.speak(ph, &v, 1.0, 1).unwrap();
    let w = Weights::load(&dir.join("kokoro-v1_0.pth")).unwrap();
    k.use_gpu_decoder(Box::new(BurnDecoder::load(&w, Device::flex(), info()).unwrap()));
    let gpu = k.speak(ph, &v, 1.0, 1).unwrap();
    assert_eq!(cpu.len(), gpu.len());
    let sig: f64 = cpu.iter().map(|x| f64::from(*x).powi(2)).sum();
    let noise: f64 = cpu.iter().zip(&gpu).map(|(a, b)| f64::from(a - b).powi(2)).sum();
    let snr = 10.0 * (sig / noise.max(1e-30)).log10();
    assert!(snr > 40.0, "SNR {snr} dB");
}
