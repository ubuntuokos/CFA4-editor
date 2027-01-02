// SPDX-License-Identifier: GPL-3.0-or-later
// CFA4 TSNC decoder, FMA path (plan CFA4-TECH-INTEL-TSNC-001, phase P6-2, step R10).
//
// Written from the facts recorded in the R8 report (`TSNC-R8-donor-tenyek.md`); no donor shader text is copied.
// One invocation decodes one texel: 12 input channels (4 latents x RGB, 0..1) through the three-layer network,
//   out = W * in + bias, ReLU / SiLU / GELU on the two hidden layers, none on the output layer, no clamp.
// `f32` throughout. The weights are the file's own layout (column-major, `w[col * outputs + row]`), so the host uploads
// them unconverted; the donor's 8-output tile conversion is only a re-ordering and is not needed here.
//
// Buffer layout (`weights`, f32): layer 0 weights (12 x hidden0), bias (hidden0), layer 1 weights (hidden0 x hidden1),
// bias (hidden1), layer 2 weights (hidden1 x outputs), bias (outputs); `p.w0 ... p.b2` are the element offsets.
// `inputs` holds 12 values per texel, `outputs` receives 12 values per texel (slots from `p.outputs` on are 0).

struct Params {
    texels: u32,
    hidden0: u32,
    hidden1: u32,
    outputs: u32,
    activation: u32, // 0 ReLU, 1 SiLU, 2 GELU
    w0: u32,
    b0: u32,
    w1: u32,
    b1: u32,
    w2: u32,
    b2: u32,
    pad: u32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> weights: array<f32>;
@group(0) @binding(2) var<storage, read> inputs: array<f32>;
@group(0) @binding(3) var<storage, read_write> outputs: array<f32>;

const MAX_HIDDEN: u32 = 64u;
const INPUTS: u32 = 12u;

var<private> a: array<f32, 64>;
var<private> b: array<f32, 64>;

fn activate(x: f32) -> f32 {
    if (p.activation == 1u) {
        return x * (1.0 / (1.0 + exp(-x)));
    }
    if (p.activation == 2u) {
        return 0.5 * x * (1.0 + x / sqrt(0.54479 + x * x));
    }
    return max(x, 0.0);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let t = id.x;
    if (t >= p.texels) {
        return;
    }
    let h0 = min(p.hidden0, MAX_HIDDEN);
    let h1 = min(p.hidden1, MAX_HIDDEN);
    let out_n = min(p.outputs, INPUTS);
    for (var r = 0u; r < h0; r = r + 1u) {
        var acc = weights[p.b0 + r];
        for (var c = 0u; c < INPUTS; c = c + 1u) {
            acc = fma(weights[p.w0 + c * h0 + r], inputs[t * INPUTS + c], acc);
        }
        a[r] = activate(acc);
    }
    for (var r = 0u; r < h1; r = r + 1u) {
        var acc = weights[p.b1 + r];
        for (var c = 0u; c < h0; c = c + 1u) {
            acc = fma(weights[p.w1 + c * h1 + r], a[c], acc);
        }
        b[r] = activate(acc);
    }
    for (var r = 0u; r < INPUTS; r = r + 1u) {
        var acc = 0.0;
        if (r < out_n) {
            acc = weights[p.b2 + r];
            for (var c = 0u; c < h1; c = c + 1u) {
                acc = fma(weights[p.w2 + c * out_n + r], b[c], acc);
            }
        }
        outputs[t * INPUTS + r] = acc;
    }
}
