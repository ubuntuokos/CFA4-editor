//! CPU reference decoder of the TSNC network (plan CFA4-TECH-INTEL-TSNC-001, phase P6-1, step R9).
//!
//! Written from the facts recorded in the R8 report (`TSNC-R8-donor-tenyek.md`, donor commit
//! `36d994ae983f498a7c32dc63e65a80ea7866103b`, FMA path); no donor code is copied (nothing to
//! register under licensing §5). It evaluates the three-layer MLP for **one texel**: the caller
//! supplies the 12 latent channels (4 latents x RGB, BC1 decoded to 0..1), the decoder returns
//! the output channels (3 per texture). Latent decoding and sampling are not part of it, so the
//! decoder does not depend on the GPU.
//!
//! The arithmetic is `f32` (the stored `f16` weights are widened exactly). Per output the
//! accumulator starts at the bias and adds `weight * input` over the inputs in order; the hidden
//! layers apply the activation to the finished sum; the output layer has no activation and no
//! clamp (the caller clamps).
//!
//! Where the donor is silent the strict reading is taken (R0.1) and the file is refused:
//! a non-zero `shift_x`/`shift_y`, padded weights or biases, a layer chain that does not fit the
//! shader, `OUT` other than 9 or 12 and a latent count other than 4 are
//! [`DecodeError::Unsupported`] or [`DecodeError::InvalidFormat`]; nothing here panics.

use crate::{Activation, Bundle};
use thiserror::Error;

/// Input channels of the network: 4 latents x 3 (RGB).
pub const INPUT_CHANNELS: usize = 12;
/// Latents the network consumes.
pub const LATENT_COUNT: usize = 4;
/// Most output channels (4 textures x RGB).
pub const MAX_OUTPUT_CHANNELS: usize = 12;
/// Widest hidden layer.
const MAX_HIDDEN: usize = 64;

/// Why a bundle cannot be decoded.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DecodeError {
    /// A valid but not supported shape or value (strict reading, R0.1).
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// The bundle does not fit the network the shader evaluates.
    #[error("invalid format: {0}")]
    InvalidFormat(&'static str),
}

/// A bundle checked for decoding. Holds copies of the three layers in a fixed shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoder {
    activation: Activation,
    hidden0: usize,
    hidden1: usize,
    outputs: usize,
    layers: [LayerData; 3],
}

#[derive(Clone, Debug, PartialEq)]
struct LayerData {
    outputs: usize,
    inputs: usize,
    /// Column-major, `weights[col * outputs + row]`, unpadded.
    weights: Vec<f32>,
    bias: Vec<f32>,
}

fn hidden_size(n: u32) -> Option<usize> {
    matches!(n, 16 | 32 | 64).then_some(n as usize)
}

impl Bundle {
    /// Checks the bundle against the network the donor shader evaluates and returns a decoder.
    pub fn decoder(&self) -> Result<Decoder, DecodeError> {
        let layers = &self.network.layers;
        if layers.len() != 3 {
            return Err(DecodeError::InvalidFormat("the network must have exactly 3 layers"));
        }
        if self.latents.len() != LATENT_COUNT {
            return Err(DecodeError::Unsupported("the network consumes exactly 4 latents"));
        }
        if self.latents.iter().any(|l| l.shift_x != 0 || l.shift_y != 0) {
            return Err(DecodeError::Unsupported("a non-zero latent UV shift has no documented meaning"));
        }
        for l in layers {
            let expect_weights = (l.width as u64).checked_mul(l.height as u64);
            if Some(l.weight_count as u64) != expect_weights || l.bias_count != l.width {
                return Err(DecodeError::Unsupported("padded weights or biases are not decoded"));
            }
            if l.weights.len() as u64 != l.weight_count as u64 || l.bias.len() != l.bias_count as usize {
                return Err(DecodeError::InvalidFormat("stored value counts disagree with the layer counts"));
            }
        }
        let (l0, l1, l2) = (&layers[0], &layers[1], &layers[2]);
        if l0.height as usize != INPUT_CHANNELS {
            return Err(DecodeError::InvalidFormat("layer 0 must take 12 inputs"));
        }
        let hidden0 = hidden_size(l0.width).ok_or(DecodeError::InvalidFormat("layer 0 width must be 16, 32 or 64"))?;
        let hidden1 = hidden_size(l1.width).ok_or(DecodeError::InvalidFormat("layer 1 width must be 16, 32 or 64"))?;
        if l1.height as usize != hidden0 || l2.height as usize != hidden1 {
            return Err(DecodeError::InvalidFormat("the layers do not chain (input of a layer is the output of the previous)"));
        }
        let outputs = match l2.width {
            9 => 9,
            12 => 12,
            6 => return Err(DecodeError::Unsupported("6 output channels: the donor code allows it, its document does not")),
            _ => return Err(DecodeError::InvalidFormat("the output layer must have 9 or 12 outputs")),
        };
        let copy = |l: &crate::Layer| LayerData { outputs: l.width as usize, inputs: l.height as usize, weights: l.weights.clone(), bias: l.bias.clone() };
        Ok(Decoder { activation: self.network.activation, hidden0, hidden1, outputs, layers: [copy(l0), copy(l1), copy(l2)] })
    }
}

impl Decoder {
    /// Output channels per texel (9 or 12).
    pub fn output_channels(&self) -> usize {
        self.outputs
    }

    /// Output textures (3 channels each).
    pub fn texture_count(&self) -> usize {
        self.outputs / 3
    }

    /// Decodes one texel. `latents[i]` is the RGB of latent `i` (0..1). Returns the output
    /// channels in a 12-slot array; slots at and beyond [`Decoder::output_channels`] are 0.
    /// Non-finite inputs give non-finite outputs, never a panic.
    pub fn decode(&self, latents: &[[f32; 3]; LATENT_COUNT]) -> [f32; MAX_OUTPUT_CHANNELS] {
        let mut input = [0.0f32; MAX_HIDDEN];
        for (i, rgb) in latents.iter().enumerate() {
            for (c, v) in rgb.iter().enumerate() {
                if let Some(slot) = input.get_mut(i * 3 + c) {
                    *slot = *v;
                }
            }
        }
        let mut a = [0.0f32; MAX_HIDDEN];
        let mut b = [0.0f32; MAX_HIDDEN];
        layer(&self.layers[0], &input, &mut a, Some(self.activation));
        layer(&self.layers[1], &a, &mut b, Some(self.activation));
        let mut out = [0.0f32; MAX_HIDDEN];
        layer(&self.layers[2], &b, &mut out, None);
        let mut result = [0.0f32; MAX_OUTPUT_CHANNELS];
        for (dst, src) in result.iter_mut().zip(out.iter()).take(self.outputs) {
            *dst = *src;
        }
        result
    }

    /// Sizes of the hidden layers (for diagnostics and tests).
    pub fn hidden_sizes(&self) -> (usize, usize) {
        (self.hidden0, self.hidden1)
    }
}

/// `out[r] = act(bias[r] + sum over c of w[c * outputs + r] * input[c])`, inputs in order.
fn layer(l: &LayerData, input: &[f32; MAX_HIDDEN], out: &mut [f32; MAX_HIDDEN], activation: Option<Activation>) {
    for r in 0..l.outputs.min(MAX_HIDDEN) {
        let mut acc = l.bias.get(r).copied().unwrap_or(0.0);
        for c in 0..l.inputs.min(MAX_HIDDEN) {
            let w = l.weights.get(c * l.outputs + r).copied().unwrap_or(0.0);
            acc += w * input.get(c).copied().unwrap_or(0.0);
        }
        if let (Some(slot), v) = (out.get_mut(r), activation.map_or(acc, |a| a.apply(acc))) {
            *slot = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Latent, Layer, Network, ValueType};
    use proptest::prelude::*;

    fn layer_of(width: u32, height: u32, w: impl Fn(u32, u32) -> f32, b: impl Fn(u32) -> f32) -> Layer {
        let mut weights = Vec::new();
        for c in 0..height {
            for r in 0..width {
                weights.push(w(r, c));
            }
        }
        Layer { width, height, weight_count: width * height, bias_count: width, weights, bias: (0..width).map(b).collect() }
    }

    fn latent(shift: u32) -> Latent {
        Latent { width: 4, height: 4, mip_count: 1, shift_x: shift, shift_y: 0, sampler: 0, data: vec![0; 8] }
    }

    /// 12 -> 16 -> 16 -> `out`: layers 0 and 1 copy their inputs (identity), layer 2 copies the
    /// first `out` values plus `bias2(r)`.
    fn identity_bundle(activation: Activation, out: u32, bias2: impl Fn(u32) -> f32) -> Bundle {
        let id = |r: u32, c: u32| if r == c { 1.0 } else { 0.0 };
        Bundle {
            version: 2,
            hash: 0,
            network: Network {
                values_type: ValueType::Float32,
                activation,
                layers: vec![layer_of(16, 12, id, |_| 0.0), layer_of(16, 16, id, |_| 0.0), layer_of(out, 16, id, bias2)],
            },
            latents: vec![latent(0), latent(0), latent(0), latent(0)],
        }
    }

    const INPUT: [[f32; 3]; 4] = [[0.25, -0.5, 0.75], [1.0, -2.0, 0.0], [0.5, 0.5, -0.5], [0.125, -1.0, 2.0]];

    fn flat() -> [f32; 12] {
        let mut v = [0.0; 12];
        for (i, x) in INPUT.iter().flatten().enumerate() {
            v[i] = *x;
        }
        v
    }

    #[test]
    fn relu_identity_network_gives_relu_of_the_inputs_plus_the_output_bias() {
        let d = identity_bundle(Activation::Relu, 9, |r| r as f32 * 0.5).decoder().unwrap();
        let out = d.decode(&INPUT);
        let x = flat();
        for r in 0..9 {
            assert_eq!(out[r], x[r].max(0.0) + r as f32 * 0.5, "channel {r}");
        }
        assert_eq!(&out[9..], &[0.0; 3]);
        assert_eq!((d.output_channels(), d.texture_count(), d.hidden_sizes()), (9, 3, (16, 16)));
    }

    #[test]
    fn silu_and_gelu_are_applied_twice_by_the_hidden_layers_and_not_by_the_output_layer() {
        // x -> act(act(x)); values computed by hand from the formulas of the donor header.
        let silu = |x: f32| x * (1.0 / (1.0 + (-x).exp()));
        let gelu = |x: f32| 0.5 * x * (1.0 + x / (0.544_790 + x * x).sqrt());
        let x = flat();
        let s = identity_bundle(Activation::Silu, 12, |_| 0.0).decoder().unwrap().decode(&INPUT);
        let g = identity_bundle(Activation::Gelu, 12, |_| 0.0).decoder().unwrap().decode(&INPUT);
        for r in 0..12 {
            assert!((s[r] - silu(silu(x[r]))).abs() < 1e-6, "silu {r}");
            assert!((g[r] - gelu(gelu(x[r]))).abs() < 1e-6, "gelu {r}");
        }
        // Hand-computed reference points: silu(1) = 0.7310586, gelu(1) = 0.9022863.
        assert!((silu(1.0) - 0.731_058_6).abs() < 1e-6);
        assert!((gelu(1.0) - 0.902_286_3).abs() < 1e-6);
    }

    #[test]
    fn a_summing_row_with_bias_matches_the_hand_calculation() {
        // layer 0 row 0 = sum of all 12 inputs + 0.5; layer 1 and 2 pass it on; output 0 = 2 * h - 1.
        let mut b = identity_bundle(Activation::Relu, 9, |_| 0.0);
        b.network.layers[0] = layer_of(16, 12, |r, _| if r == 0 { 1.0 } else { 0.0 }, |r| if r == 0 { 0.5 } else { 0.0 });
        b.network.layers[2] = layer_of(9, 16, |r, c| if r == 0 && c == 0 { 2.0 } else { 0.0 }, |r| if r == 0 { -1.0 } else { 0.0 });
        let d = b.decoder().unwrap();
        let mut input = [[0.0f32; 3]; 4];
        for (i, v) in input.iter_mut().flatten().enumerate() {
            *v = i as f32 * 0.1; // 0.0 ... 1.1, sum 6.6
        }
        let out = d.decode(&input);
        // 2 * relu(6.6 + 0.5) - 1 = 13.2 (f32 sums, so a small tolerance)
        assert!((out[0] - 13.2).abs() < 1e-4, "{}", out[0]);
        assert_eq!(&out[1..9], &[0.0; 8]);
    }

    #[test]
    fn the_weight_matrix_is_read_column_major() {
        // layer 2: output 1 takes hidden input 3 with weight 5 (stored at 3 * width + 1).
        let mut b = identity_bundle(Activation::Relu, 9, |_| 0.0);
        b.network.layers[2] = layer_of(9, 16, |r, c| if r == 1 && c == 3 { 5.0 } else { 0.0 }, |_| 0.0);
        assert_eq!(b.network.layers[2].weights[3 * 9 + 1], 5.0);
        let out = b.decoder().unwrap().decode(&INPUT);
        assert_eq!(out[1], 5.0 * flat()[3].max(0.0));
        assert_eq!(out[0], 0.0);
    }

    #[test]
    fn wide_hidden_layers_work() {
        let id = |r: u32, c: u32| if r == c { 1.0 } else { 0.0 };
        let mut b = identity_bundle(Activation::Relu, 9, |_| 0.0);
        b.network.layers[0] = layer_of(64, 12, id, |_| 0.0);
        b.network.layers[1] = layer_of(32, 64, id, |_| 0.0);
        b.network.layers[2] = layer_of(9, 32, id, |_| 0.0);
        let d = b.decoder().unwrap();
        assert_eq!(d.hidden_sizes(), (64, 32));
        assert_eq!(d.decode(&INPUT)[0], 0.25);
    }

    #[test]
    fn strict_readings_are_refused_with_a_reason() {
        let ok = identity_bundle(Activation::Relu, 9, |_| 0.0);
        let mut b = ok.clone();
        b.latents[2].shift_x = 1;
        assert!(matches!(b.decoder(), Err(DecodeError::Unsupported(_))), "shift");
        let mut b = ok.clone();
        b.latents.pop();
        assert!(matches!(b.decoder(), Err(DecodeError::Unsupported(_))), "3 latents");
        let mut b = ok.clone();
        b.network.layers[2].weight_count += 9; // padded
        assert!(matches!(b.decoder(), Err(DecodeError::Unsupported(_))), "padded weights");
        let mut b = ok.clone();
        b.network.layers[0].bias_count += 4;
        assert!(matches!(b.decoder(), Err(DecodeError::Unsupported(_))), "padded bias");
        assert!(matches!(identity_bundle(Activation::Relu, 6, |_| 0.0).decoder(), Err(DecodeError::Unsupported(_))), "OUT 6");
        assert!(matches!(identity_bundle(Activation::Relu, 10, |_| 0.0).decoder(), Err(DecodeError::InvalidFormat(_))), "OUT 10");
        let mut b = ok.clone();
        b.network.layers.pop();
        assert!(matches!(b.decoder(), Err(DecodeError::InvalidFormat(_))), "2 layers");
        let mut b = ok.clone();
        b.network.layers[0] = layer_of(16, 11, |_, _| 0.0, |_| 0.0);
        assert!(matches!(b.decoder(), Err(DecodeError::InvalidFormat(_))), "layer 0 inputs");
        let mut b = ok.clone();
        b.network.layers[0] = layer_of(24, 12, |_, _| 0.0, |_| 0.0);
        assert!(matches!(b.decoder(), Err(DecodeError::InvalidFormat(_))), "hidden width 24");
        let mut b = ok.clone();
        b.network.layers[1] = layer_of(16, 32, |_, _| 0.0, |_| 0.0);
        assert!(matches!(b.decoder(), Err(DecodeError::InvalidFormat(_))), "chain");
        let mut b = ok;
        b.network.layers[1].weights.pop();
        assert!(matches!(b.decoder(), Err(DecodeError::InvalidFormat(_))), "value count");
    }

    #[test]
    fn non_finite_inputs_never_panic() {
        let d = identity_bundle(Activation::Silu, 12, |_| 0.0).decoder().unwrap();
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::MIN] {
            let _ = d.decode(&[[v; 3]; 4]);
        }
    }

    proptest! {
        #[test]
        fn arbitrary_layer_shapes_never_panic(
            dims in proptest::collection::vec((0u32..70, 0u32..70, 0u32..5000, 0u32..80), 0..5),
            shift in 0u32..2,
            nl in 0usize..6,
        ) {
            let layers = dims.iter().map(|&(w, h, wc, bc)| Layer { width: w, height: h, weight_count: wc, bias_count: bc, weights: vec![0.5; (wc % 64) as usize], bias: vec![0.25; (bc % 16) as usize] }).collect();
            let b = Bundle { version: 2, hash: 0, network: Network { values_type: ValueType::Float32, activation: Activation::Gelu, layers }, latents: (0..nl).map(|_| latent(shift)).collect() };
            if let Ok(d) = b.decoder() {
                let _ = d.decode(&INPUT);
            }
        }

        #[test]
        fn valid_networks_give_finite_outputs_for_finite_inputs(vals in proptest::collection::vec(-4.0f32..4.0, 12), act in 0u8..3) {
            let activation = [Activation::Relu, Activation::Silu, Activation::Gelu][act as usize];
            let d = identity_bundle(activation, 12, |_| 0.0).decoder().unwrap();
            let mut input = [[0.0f32; 3]; 4];
            for (i, v) in input.iter_mut().flatten().enumerate() {
                *v = vals[i];
            }
            prop_assert!(d.decode(&input).iter().all(|v| v.is_finite()));
        }
    }
}
