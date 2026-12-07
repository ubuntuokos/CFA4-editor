// Biplanar 4:2:0 (NV12, P010/P016) → the planar textures the compositor samples
// (CFA4-GPU-INTEROP-001). The staging textures hold the shared buffer's rows as they are (a buffer
// → texture copy); these passes only deinterleave chroma and, for 10 bits, turn codes into the
// half floats `code / 2^bits` the planar upload uses. Every value is exact (integer → float, times
// a power of two; an unorm sample written back as unorm), so the textures equal a planar upload of
// the downloaded host copy bit for bit.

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

// 8 bits: interleaved Cb Cr (Rg8Unorm) → Cb and Cr (R8Unorm each)
@group(0) @binding(0) var chroma8: texture_2d<f32>;

@fragment
fn fs_split8(@builtin(position) pos: vec4<f32>) -> Two {
    let c = textureLoad(chroma8, vec2<i32>(pos.xy), 0);
    var o: Two;
    o.a = vec4<f32>(c.r, 0.0, 0.0, 1.0);
    o.b = vec4<f32>(c.g, 0.0, 0.0, 1.0);
    return o;
}

