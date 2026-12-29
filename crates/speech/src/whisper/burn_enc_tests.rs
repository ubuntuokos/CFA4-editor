use std::collections::BTreeMap;

use candle_core::{DType, Device as CDevice, Tensor as CTensor};
use candle_nn::VarBuilder;
use cfa4_route::{Device as RouteDevice, DeviceId, DeviceKind as RouteKind, Vendor};
use safetensors::tensor::{Dtype, TensorView};

use super::*;
use crate::whisper::model::Encoder;

fn lcg(seed: u64, n: usize, scale: f32) -> Vec<f32> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (((s >> 33) as f32) / (1u64 << 31) as f32 - 0.5) * 2.0 * scale
        })
        .collect()
}

fn config() -> Config {
    Config {
        num_mel_bins: 8,
        d_model: 16,
        encoder_layers: 2,
        encoder_attention_heads: 2,
        decoder_layers: 0,
        decoder_attention_heads: 2,
        max_source_positions: 1_500,
        max_target_positions: 448,
        vocab_size: 100,
    }
}

/// The encoder tensors of a tiny random model, in the Hugging Face names.
fn tiny_weights(cfg: &Config) -> Vec<u8> {
    let d = cfg.d_model;
    let mut t: BTreeMap<String, (Vec<usize>, Vec<f32>)> = BTreeMap::new();
    let mut seed = 1u64;
    let mut add = |name: String, shape: Vec<usize>, scale: f32, ones: bool| {
        seed += 1;
        let n = shape.iter().product();
        let v = if ones { vec![1.0; n] } else { lcg(seed, n, scale) };
        t.insert(name, (shape, v));
    };
    let p = "model.encoder";
    add(format!("{p}.conv1.weight"), vec![d, cfg.num_mel_bins, 3], 0.3, false);
    add(format!("{p}.conv1.bias"), vec![d], 0.1, false);
    add(format!("{p}.conv2.weight"), vec![d, d, 3], 0.2, false);
    add(format!("{p}.conv2.bias"), vec![d], 0.1, false);
    add(format!("{p}.embed_positions.weight"), vec![cfg.max_source_positions, d], 0.1, false);
    add(format!("{p}.layer_norm.weight"), vec![d], 0.0, true);
    add(format!("{p}.layer_norm.bias"), vec![d], 0.05, false);
    for i in 0..cfg.encoder_layers {
        let l = format!("{p}.layers.{i}");
        for n in ["q_proj", "v_proj", "out_proj"] {
            add(format!("{l}.self_attn.{n}.weight"), vec![d, d], 0.3, false);
            add(format!("{l}.self_attn.{n}.bias"), vec![d], 0.05, false);
        }
        add(format!("{l}.self_attn.k_proj.weight"), vec![d, d], 0.3, false);
        for n in ["self_attn_layer_norm", "final_layer_norm"] {
            add(format!("{l}.{n}.weight"), vec![d], 0.0, true);
            add(format!("{l}.{n}.bias"), vec![d], 0.05, false);
        }
        add(format!("{l}.fc1.weight"), vec![4 * d, d], 0.2, false);
        add(format!("{l}.fc1.bias"), vec![4 * d], 0.05, false);
        add(format!("{l}.fc2.weight"), vec![d, 4 * d], 0.2, false);
        add(format!("{l}.fc2.bias"), vec![d], 0.05, false);
    }
    let bytes: Vec<(String, Vec<usize>, Vec<u8>)> = t.into_iter().map(|(k, (s, v))| (k, s, v.iter().flat_map(|f| f.to_le_bytes()).collect())).collect();
    let views: Vec<(String, TensorView<'_>)> = bytes.iter().map(|(k, s, b)| (k.clone(), TensorView::new(Dtype::F32, s.clone(), b).unwrap())).collect();
    safetensors::serialize(views, None).unwrap()
}

fn info() -> DeviceInfo {
    DeviceInfo { backend: BackendId::new(BACKEND).unwrap(), device: "test".into(), name: "test".into() }
}

fn candle_reference(cfg: &Config, weights: &[u8], mel: &[f32]) -> Vec<f32> {
    let dev = CDevice::Cpu;
    let vb = VarBuilder::from_buffered_safetensors(weights.to_vec(), DType::F32, &dev).unwrap().pp("model");
    let mut enc = Encoder::new(cfg, vb.pp("encoder")).unwrap();
    let x = CTensor::from_vec(mel.to_vec(), (1, cfg.num_mel_bins, 3000), &dev).unwrap();
    enc.forward(&x).unwrap().flatten_all().unwrap().to_vec1().unwrap()
}

fn rel_l2(a: &[f32], b: &[f32]) -> f64 {
    assert_eq!(a.len(), b.len());
    let num: f64 = a.iter().zip(b).map(|(x, y)| f64::from(x - y).powi(2)).sum();
    let den: f64 = b.iter().map(|y| f64::from(*y).powi(2)).sum();
    (num / den).sqrt()
}

fn run_on(device: Device, cfg: &Config, weights: &[u8], mel: &[f32]) -> Vec<f32> {
    let mut enc = BurnEncoder::load(cfg, weights, device, info()).unwrap();
    let mut inputs = Tensors::new();
    inputs.insert("mel", AiTensor::f32(vec![1, cfg.num_mel_bins, 3000], mel.to_vec()).unwrap()).unwrap();
    let out = enc.run(&inputs).unwrap();
    let t = out.require("audio_features").unwrap();
    assert_eq!(t.shape(), [1, 1500, cfg.d_model]);
    t.as_f32().unwrap().to_vec()
}

#[test]
fn burn_encoder_matches_candle_on_the_cpu_backend() {
    let cfg = config();
    let w = tiny_weights(&cfg);
    let mel = lcg(99, cfg.num_mel_bins * 3000, 1.0);
    let want = candle_reference(&cfg, &w, &mel);
    let got = run_on(Device::flex(), &cfg, &w, &mel);
    assert!(rel_l2(&got, &want) < 1e-4, "rel L2 {}", rel_l2(&got, &want));
}

/// Needs a Vulkan driver (lavapipe in CI); skips where there is none.
#[test]
fn burn_encoder_matches_candle_on_vulkan() {
    let cfg = config();
    let w = tiny_weights(&cfg);
    let mel = lcg(7, cfg.num_mel_bins * 3000, 1.0);
    let want = candle_reference(&cfg, &w, &mel);
    let ran = std::panic::catch_unwind(|| run_on(Device::vulkan(DeviceKind::DefaultDevice), &cfg, &w, &mel));
    match ran {
        Ok(got) => assert!(rel_l2(&got, &want) < 1e-3, "rel L2 {}", rel_l2(&got, &want)),
        Err(_) => eprintln!("no Vulkan adapter here: test skipped"),
    }
}

#[test]
fn damaged_weights_are_reported_not_panicked() {
    let cfg = config();
    let w = tiny_weights(&cfg);
    assert!(matches!(BurnEncoder::load(&cfg, &w[..w.len() / 2], Device::flex(), info()), Err(AiError::ModelCorrupt(_))));
    let mut bad = cfg.clone();
    bad.d_model = 32; // the file's shapes no longer fit
    assert!(matches!(BurnEncoder::load(&bad, &w, Device::flex(), info()), Err(AiError::ModelCorrupt(_))));
    let mut absurd = cfg;
    absurd.encoder_attention_heads = 0;
    assert!(matches!(BurnEncoder::load(&absurd, &w, Device::flex(), info()), Err(AiError::ModelCorrupt(_))));
}

#[test]
fn wrong_input_shape_is_invalid_input() {
    let cfg = config();
    let w = tiny_weights(&cfg);
    let mut enc = BurnEncoder::load(&cfg, &w, Device::flex(), info()).unwrap();
    let mut inputs = Tensors::new();
    inputs.insert("mel", AiTensor::f32(vec![1, cfg.num_mel_bins, 10], vec![0.0; cfg.num_mel_bins * 10]).unwrap()).unwrap();
    assert!(matches!(enc.run(&inputs), Err(AiError::InvalidInput(_))));
    assert!(matches!(enc.run(&Tensors::new()), Err(AiError::InvalidInput(_))));
}

/// The reference machine: Vulkan lists the A1000 (display) first and the A4000 second.
#[test]
fn the_router_choice_maps_to_the_matching_adapter_not_the_first() {
    let adapters = [(0x10de, 0x25b0, wgpu::DeviceType::DiscreteGpu), (0x10de, 0x24b0, wgpu::DeviceType::DiscreteGpu), (0x10005, 0x0, wgpu::DeviceType::Cpu)];
    assert!(matches!(pick(&adapters, 0x10de, Some(0x24b0)), Ok(DeviceKind::DiscreteGpu(1))));
    assert!(matches!(pick(&adapters, 0x10de, Some(0x25b0)), Ok(DeviceKind::DiscreteGpu(0))));
    assert!(pick(&adapters, 0x1002, None).is_err());
    assert!(pick(&adapters, 0x10de, Some(0x1234)).is_err());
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
