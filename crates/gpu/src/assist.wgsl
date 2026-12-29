// The monitor assist views on the monitor's RGBA8 frame, the same math as
// `cfa4_render::assist::apply_rgba8`. Pixels are packed RGBA8, red in the low byte.

struct Params {
    count: u32,
    width: u32,
    // 1: false colour, 2: zebra, 4: monitoring LUT
    flags: u32,
    shaper_size: u32,
    cube_size: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    shaper_min: vec4<f32>,
    shaper_max: vec4<f32>,
    cube_min: vec4<f32>,
    cube_max: vec4<f32>,
    false_color: array<vec4<f32>, 2>,
    // x: low, y: high
    zebra: vec4<f32>,
    // rgb 0..255; w = 0 for a grey zone
    zones: array<vec4<u32>, 9>,
};

const STRIPE: u32 = 4u;

@group(0) @binding(0) var<uniform> params: Params;
// the 1D table (`shaper_size` entries), then the cube
@group(0) @binding(1) var<storage, read> lut: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> src: array<u32>;
@group(0) @binding(3) var<storage, read_write> dst: array<u32>;

fn luma709(c: vec3<f32>) -> f32 {
    return 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z;
}

fn to_byte(v: f32) -> u32 {
    return u32(floor(clamp(v, 0.0, 1.0) * 255.0 + 0.5));
}

fn shaper(c: vec3<f32>) -> vec3<f32> {
    let n = params.shaper_size - 1u;
    let t = clamp((c - params.shaper_min.xyz) / (params.shaper_max.xyz - params.shaper_min.xyz), vec3(0.0), vec3(1.0)) * f32(n);
    let i = min(vec3<u32>(t), vec3(max(n, 1u) - 1u));
    let f = t - vec3<f32>(i);
    let j = min(i + vec3(1u), vec3(n));
    let a = vec3(lut[i.x].x, lut[i.y].y, lut[i.z].z);
    let b = vec3(lut[j.x].x, lut[j.y].y, lut[j.z].z);
    return a + (b - a) * f;
}

fn at(r: u32, g: u32, b: u32) -> vec3<f32> {
    let n = params.cube_size;
    return lut[params.shaper_size + r + g * n + b * n * n].xyz;
}

fn tetra(c: vec3<f32>) -> vec3<f32> {
    let n = params.cube_size;
    let t = clamp((c - params.cube_min.xyz) / (params.cube_max.xyz - params.cube_min.xyz), vec3(0.0), vec3(1.0)) * f32(n - 1u);
    let i = min(vec3<u32>(t), vec3(n - 2u));
    let f = t - vec3<f32>(i);
    let fr = f.x;
    let fg = f.y;
    let fb = f.z;
    let c000 = at(i.x, i.y, i.z);
    let c111 = at(i.x + 1u, i.y + 1u, i.z + 1u);
    var ca: vec3<f32>;
    var cb: vec3<f32>;
    var w: vec4<f32>;
    if (fr > fg) {
        if (fg > fb) {
            ca = at(i.x + 1u, i.y, i.z); cb = at(i.x + 1u, i.y + 1u, i.z); w = vec4(1.0 - fr, fr - fg, fg - fb, fb);
        } else if (fr > fb) {
            ca = at(i.x + 1u, i.y, i.z); cb = at(i.x + 1u, i.y, i.z + 1u); w = vec4(1.0 - fr, fr - fb, fb - fg, fg);
        } else {
            ca = at(i.x, i.y, i.z + 1u); cb = at(i.x + 1u, i.y, i.z + 1u); w = vec4(1.0 - fb, fb - fr, fr - fg, fg);
        }
    } else if (fb > fg) {
        ca = at(i.x, i.y, i.z + 1u); cb = at(i.x, i.y + 1u, i.z + 1u); w = vec4(1.0 - fb, fb - fg, fg - fr, fr);
    } else if (fb > fr) {
        ca = at(i.x, i.y + 1u, i.z); cb = at(i.x, i.y + 1u, i.z + 1u); w = vec4(1.0 - fg, fg - fb, fb - fr, fr);
    } else {
        ca = at(i.x, i.y + 1u, i.z); cb = at(i.x + 1u, i.y + 1u, i.z); w = vec4(1.0 - fg, fg - fr, fr - fb, fb);
    }
    return w.x * c000 + w.y * ca + w.z * cb + w.w * c111;
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.x + id.y * 65535u * 64u;
    if (k >= params.count) {
        return;
    }
    let p = src[k];
    let code = vec3<u32>(p & 0xffu, (p >> 8u) & 0xffu, (p >> 16u) & 0xffu);
    let signal = vec3<f32>(code) / 255.0;
    let level = luma709(signal) * 100.0;
    var rgb = code;
    if ((params.flags & 1u) != 0u) {
        var zone = 0u;
        for (var i = 0u; i < 8u; i++) {
            if (level >= params.false_color[i / 4u][i % 4u]) {
                zone++;
            }
        }
        let z = params.zones[zone];
        if (z.w != 0u) {
            rgb = z.xyz;
        } else {
            rgb = vec3(to_byte(luma709(signal)));
        }
    } else if ((params.flags & 4u) != 0u) {
        var c = signal;
        if (params.shaper_size > 0u) {
            c = shaper(c);
        }
        if (params.cube_size > 0u) {
            c = tetra(c);
        }
        rgb = vec3(to_byte(c.x), to_byte(c.y), to_byte(c.z));
    }
    let x = k % params.width;
    let y = k / params.width;
    if ((params.flags & 2u) != 0u && ((x + y) / STRIPE) % 2u == 0u) {
        if (level >= params.zebra.y) {
            rgb = vec3(0u);
        } else if (level <= params.zebra.x) {
            rgb = vec3(0u, 200u, 255u);
        }
    }
    dst[k] = rgb.x | (rgb.y << 8u) | (rgb.z << 16u) | (p & 0xff000000u);
}
