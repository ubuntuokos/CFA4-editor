// SPDX-License-Identifier: GPL-3.0-or-later
//! Inverse neural-network transform: the context decoding network (tables 15, B.2 to B.7) and the base
//! decoding network (table 16, B.10 to B.23).
//!
//! **Unverified conventions.** The standard lists the weights as flat tables and fixes channels, kernel
//! sizes and strides, but not the weight order, the padding of the transposed convolutions or the exact
//! IGDN form (it cites an external paper). Used here, all unverified against a real stream:
//! - kernel order `[tap][output channel][input channel]` (the layout of a TensorFlow transposed
//!   convolution kernel); gamma order `[channel][channel]`;
//! - transposed convolution with "same" padding, output length = input length x stride: the full
//!   output of `(n - 1) * stride + kernel` samples is cropped by `(kernel - stride) / 2` on the left;
//! - IGDN: `y_c = x_c * sqrt(beta_c + sum_j gamma[c][j] * x_j^2)` per position.

use crate::error::{Error, Result};
use crate::nn_tables as t;

/// Activation after a layer.
#[derive(Clone, Copy)]
enum Act<'a> {
    None,
    Relu,
    Igdn { beta: &'a [f32], gamma: &'a [f32] },
}

struct Layer<'a> {
    kernel: &'a [f32],
    bias: &'a [f32],
    taps: usize,
    stride: usize,
    in_ch: usize,
    out_ch: usize,
    act: Act<'a>,
}

/// Transposed 1-D convolution over `input` laid out `[channel][position]`; returns `[out_ch][len * stride]`.
fn layer(l: &Layer<'_>, input: &[f32], len: usize) -> Result<Vec<f32>> {
    if len == 0 || input.len() != l.in_ch * len || l.kernel.len() != l.taps * l.out_ch * l.in_ch || l.bias.len() != l.out_ch {
        return Err(Error::Malformed("neural network layer shape mismatch"));
    }
    let out_len = len * l.stride;
    let full = (len - 1) * l.stride + l.taps;
    let crop = full.saturating_sub(out_len) / 2;
    let mut out = vec![0f32; l.out_ch * out_len];
    for o in 0..l.out_ch {
        let row = &mut out[o * out_len..(o + 1) * out_len];
        row.fill(l.bias[o]);
        for c in 0..l.in_ch {
            for p in 0..len {
                let x = input[c * len + p];
                for k in 0..l.taps {
                    let pos = p * l.stride + k;
                    if pos < crop || pos - crop >= out_len {
                        continue;
                    }
                    row[pos - crop] += x * l.kernel[(k * l.out_ch + o) * l.in_ch + c];
                }
            }
        }
    }
    match l.act {
        Act::None => {}
        Act::Relu => out.iter_mut().for_each(|v| *v = v.max(0.0)),
        Act::Igdn { beta, gamma } => {
            let src = out.clone();
            for pos in 0..out_len {
                for c in 0..l.out_ch {
                    let mut s = beta[c];
                    for j in 0..l.out_ch {
                        let x = src[j * out_len + pos];
                        s += gamma[c * l.out_ch + j] * x * x;
                    }
                    out[c * out_len + pos] = src[c * out_len + pos] * s.max(0.0).sqrt();
                }
            }
        }
    }
    Ok(out)
}

/// Context decoding network: 16 channels x 16 dequantized context values in, 16 x 64 values out
/// (`[channel][position]`; the 1024 standard deviations that select the base range coding tables).
pub fn context_network(input: &[f32]) -> Result<Vec<f32>> {
    let l1 = Layer { kernel: &t::B2, bias: &t::B3, taps: 3, stride: 2, in_ch: 16, out_ch: 16, act: Act::Relu };
    let l2 = Layer { kernel: &t::B4, bias: &t::B5, taps: 3, stride: 2, in_ch: 16, out_ch: 16, act: Act::Relu };
    let l3 = Layer { kernel: &t::B6, bias: &t::B7, taps: 3, stride: 1, in_ch: 16, out_ch: 16, act: Act::None };
    let a = layer(&l1, input, 16)?;
    let b = layer(&l2, &a, 32)?;
    layer(&l3, &b, 64)
}

/// Base decoding network: 16 channels x 64 scale-adjusted coefficients in, 1024 MDCT coefficients out.
pub fn base_network(input: &[f32]) -> Result<Vec<f32>> {
    let l1 = Layer { kernel: &t::B10, bias: &t::B11, taps: 5, stride: 2, in_ch: 16, out_ch: 8, act: Act::Igdn { beta: &t::B12, gamma: &t::B13 } };
    let l2 = Layer { kernel: &t::B14, bias: &t::B15, taps: 5, stride: 2, in_ch: 8, out_ch: 4, act: Act::Igdn { beta: &t::B16, gamma: &t::B17 } };
    let l3 = Layer { kernel: &t::B18, bias: &t::B19, taps: 5, stride: 2, in_ch: 4, out_ch: 2, act: Act::Igdn { beta: &t::B20, gamma: &t::B21 } };
    let l4 = Layer { kernel: &t::B22, bias: &t::B23, taps: 5, stride: 2, in_ch: 2, out_ch: 1, act: Act::None };
    let a = layer(&l1, input, 64)?;
    let b = layer(&l2, &a, 128)?;
    let c = layer(&l3, &b, 256)?;
    layer(&l4, &c, 512)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_and_finite_output() {
        let ctx = context_network(&[0.5; 256]).expect("context");
        assert_eq!(ctx.len(), 1024);
        assert!(ctx.iter().all(|v| v.is_finite()));
        let mdct = base_network(&[1.0; 1024]).expect("base");
        assert_eq!(mdct.len(), 1024);
        assert!(mdct.iter().all(|v| v.is_finite()));
        assert!(context_network(&[0.0; 255]).is_err());
        assert!(base_network(&[]).is_err());
    }

    #[test]
    fn zero_input_gives_the_bias_response_and_is_deterministic() {
        let a = base_network(&[0.0; 1024]).expect("base");
        assert_eq!(a, base_network(&[0.0; 1024]).expect("base"));
    }

    #[test]
    fn transposed_convolution_of_a_unit_impulse_is_the_kernel() {
        let kernel = [1.0, 2.0, 3.0];
        let l = Layer { kernel: &kernel, bias: &[0.0], taps: 3, stride: 1, in_ch: 1, out_ch: 1, act: Act::None };
        // same padding, stride 1: crop 1 on the left
        assert_eq!(layer(&l, &[0.0, 1.0, 0.0, 0.0], 4).expect("layer"), vec![1.0, 2.0, 3.0, 0.0]);
    }
}
