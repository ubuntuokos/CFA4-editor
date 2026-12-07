// Object-mask coverage (same math as cfa4_render::mask::object_coverage; see its docs).
// Three passes: resample the binary mask (nearest cell centre, integer maths so it matches the
// CPU exactly), a column pass and a row pass of an exact squared-distance transform to the nearest
// cell of the opposite state, limited to `radius` (the coverage saturates beyond the band).

struct Params {
    width: u32,
    height: u32,
    src_w: u32,
    src_h: u32,
    radius: u32,
    inverted: u32,
    feather: f32,
    expansion: f32,
    opacity: f32,
    _p0: u32,
    _p1: u32,
    _p2: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> src: array<u32>;          // 4 mask bytes per word
@group(0) @binding(2) var<storage, read_write> inside: array<u32>;  // 0 or 1 per working pixel
@group(0) @binding(3) var<storage, read_write> col_to_out: array<f32>; // dy² to the nearest outside cell of the column
@group(0) @binding(4) var<storage, read_write> col_to_in: array<f32>;  // dy² to the nearest inside cell of the column
@group(0) @binding(5) var<storage, read_write> out_cov: array<f32>;

const FAR: f32 = 1.0e12;

fn falloff(s: f32, feather: f32) -> f32 {
    let w = max(feather, 1.0);
    let u = clamp(s / w + 0.5, 0.0, 1.0);
    let smooth_u = u * u * (3.0 - 2.0 * u);
    return u + (smooth_u - u) * min(feather, 1.0);
}

fn src_byte(i: u32) -> u32 {
    return (src[i >> 2u] >> ((i & 3u) * 8u)) & 255u;
}

@compute @workgroup_size(8, 8, 1)
fn resample(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= params.width || id.y >= params.height) { return; }
    let sx = min(((2u * id.x + 1u) * params.src_w) / (2u * params.width), params.src_w - 1u);
    let sy = min(((2u * id.y + 1u) * params.src_h) / (2u * params.height), params.src_h - 1u);
    var v = 0u;
    if (src_byte(sy * params.src_w + sx) != 0u) { v = 1u; }
    inside[id.y * params.width + id.x] = v;
}

@compute @workgroup_size(8, 8, 1)
fn column(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= params.width || id.y >= params.height) { return; }
    var to_out = FAR;
    var to_in = FAR;
    let r = i32(params.radius);
    for (var d = 0; d <= r; d = d + 1) {
        let dd = f32(d * d);
        if (dd >= to_out && dd >= to_in) { break; }
        for (var s = 0; s < 2; s = s + 1) {
            if (d == 0 && s == 1) { continue; }
            let y = i32(id.y) + select(d, -d, s == 1);
            if (y < 0 || y >= i32(params.height)) { continue; }
            if (inside[u32(y) * params.width + id.x] == 0u) { to_out = min(to_out, dd); } else { to_in = min(to_in, dd); }
        }
    }
    let i = id.y * params.width + id.x;
    col_to_out[i] = to_out;
    col_to_in[i] = to_in;
}

@compute @workgroup_size(8, 8, 1)
fn row(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= params.width || id.y >= params.height) { return; }
    let i = id.y * params.width + id.x;
    let ins = inside[i] != 0u;
    var best = FAR;
    let r = i32(params.radius);
    for (var d = 0; d <= r; d = d + 1) {
        let dd = f32(d * d);
        if (dd >= best) { break; }
        for (var s = 0; s < 2; s = s + 1) {
            if (d == 0 && s == 1) { continue; }
            let x = i32(id.x) + select(d, -d, s == 1);
            if (x < 0 || x >= i32(params.width)) { continue; }
            let j = id.y * params.width + u32(x);
            var g = col_to_in[j];
            if (ins) { g = col_to_out[j]; }
            best = min(best, dd + g);
        }
    }
    let band = abs(params.expansion) + max(params.feather, 1.0) * 0.5 + 1.0;
    var sd = -(sqrt(best) - 0.5);
    if (ins) { sd = sqrt(best) - 0.5; }
    var c = falloff(clamp(sd, -band - 1.0, band + 1.0) + params.expansion, params.feather);
    if (params.inverted != 0u) { c = 1.0 - c; }
    out_cov[i] = params.opacity * c;
}
