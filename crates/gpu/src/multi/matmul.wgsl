// One block of rows of `output = input * weights` (square weights), row major.
struct Params {
    n: u32,
    first_row: u32,
    rows: u32,
    pad: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> input: array<f32>;
@group(0) @binding(2) var<storage, read> weights: array<f32>;
@group(0) @binding(3) var<storage, read_write> output: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = params.n;
    let index = id.x;
    if (index >= params.rows * n) {
        return;
    }
    let row = params.first_row + index / n;
    let column = index % n;
    var sum = 0.0;
    for (var k = 0u; k < n; k++) {
        sum += input[row * n + k] * weights[k * n + column];
    }
    output[row * n + column] = sum;
}
