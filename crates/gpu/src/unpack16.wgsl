// Biplanar 4:2:0 (NV12, P010/P016) → the planar textures the compositor samples
// (CFA4-GPU-INTEROP-001). The staging textures hold the shared buffer's rows as they are (a buffer
// → texture copy); these passes only deinterleave chroma and, for 10 bits, turn codes into the
// half floats `code / 2^bits` the planar upload uses. Every value is exact (integer → float, times
// a power of two; an unorm sample written back as unorm), so the textures equal a planar upload of
// the downloaded host copy bit for bit.

struct Unpack {
    // 16 - bits: P010/P016 keep the code in the high bits
    shift: u32,
    // 2^-bits
    scale: f32,
    _pad0: u32,
    _pad1: u32,
};


@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // one triangle covering the target
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

struct Two {
    @location(0) a: vec4<f32>,
    @location(1) b: vec4<f32>,
};

// 10 bits: luma codes (R16Uint) → R16Float; interleaved chroma codes (Rg16Uint) → two R16Float
@group(0) @binding(0) var codes: texture_2d<u32>;
@group(0) @binding(1) var<uniform> u: Unpack;

@fragment
fn fs_luma16(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(codes, vec2<i32>(pos.xy), 0).r >> u.shift;
    return vec4<f32>(f32(c) * u.scale, 0.0, 0.0, 1.0);
}

@fragment
fn fs_split16(@builtin(position) pos: vec4<f32>) -> Two {
    let c = textureLoad(codes, vec2<i32>(pos.xy), 0).rg >> vec2<u32>(u.shift);
    var o: Two;
    o.a = vec4<f32>(f32(c.x) * u.scale, 0.0, 0.0, 1.0);
    o.b = vec4<f32>(f32(c.y) * u.scale, 0.0, 0.0, 1.0);
    return o;
}
