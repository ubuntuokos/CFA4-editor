//! R3.0 spike, Kokoro-style layers: ConvTranspose1d + snake + Conv1d, and a bidirectional LSTM.
use std::time::Instant;
use burn::tensor::ops::{ConvOptions, ConvTransposeOptions};
use burn::tensor::{activation, module, Device, Tensor, TensorData};

fn rnd(n: usize, seed: u64, scale: f32) -> Vec<f32> {
    let mut s = seed;
    (0..n).map(|_| { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (((s >> 33) as f32) / (1u64 << 31) as f32 - 0.5) * 2.0 * scale }).collect()
}
fn rel(a: &[f32], b: &[f32]) -> (f32, f32) {
    let (mut n, mut d, mut m) = (0f64, 0f64, 0f32);
    for (x, y) in a.iter().zip(b) { n += ((x - y) as f64).powi(2); d += (*y as f64).powi(2); m = m.max((x - y).abs()); }
    ((n / d).sqrt() as f32, m)
}

fn main() {
    let which = std::env::args().nth(1).unwrap_or("flex".into());
    let dev = match which.as_str() { "flex" => Device::flex(), "vulkan" => Device::vulkan(Default::default()), #[cfg(feature = "cuda")] "cuda" => Device::cuda(0), o => panic!("{o}") };
    // ---- decoder-like block: snake -> convT(stride 10, k 20, pad 5) -> snake -> conv k7 ----
    let (cin, cmid, t) = (256usize, 128usize, 400usize);
    let x = rnd(cin * t, 1, 1.0); let w1 = rnd(cin * cmid * 20, 2, 0.05); let b1 = rnd(cmid, 3, 0.1);
    let w2 = rnd(cmid * cmid * 7, 4, 0.05); let b2 = rnd(cmid, 5, 0.1); let alpha = rnd(cmid, 6, 0.5).iter().map(|a| a.abs() + 0.5).collect::<Vec<_>>();
    // candle reference
    let cref = {
        use candle_core::{Device as CD, Tensor as CT};
        let d = CD::Cpu;
        let x = CT::from_vec(x.clone(), (1, cin, t), &d).unwrap();
        let al = CT::from_vec(alpha.clone(), (1, cmid, 1), &d).unwrap();
        let snake = |z: &CT, a: &CT| { let s = z.broadcast_mul(a).unwrap().sin().unwrap(); (z + s.sqr().unwrap().broadcast_div(a).unwrap()).unwrap() };
        let y = x.conv_transpose1d(&CT::from_vec(w1.clone(), (cin, cmid, 20), &d).unwrap(), 5, 0, 10, 1, 1).unwrap();
        let y = y.broadcast_add(&CT::from_vec(b1.clone(), (1, cmid, 1), &d).unwrap()).unwrap();
        let y = snake(&y, &al);
        let y = y.conv1d(&CT::from_vec(w2.clone(), (cmid, cmid, 7), &d).unwrap(), 3, 1, 1, 1).unwrap();
        y.broadcast_add(&CT::from_vec(b2.clone(), (1, cmid, 1), &d).unwrap()).unwrap().flatten_all().unwrap().to_vec1::<f32>().unwrap()
    };
    let run = || {
        let x: Tensor<3> = Tensor::from_data(TensorData::new(x.clone(), [1, cin, t]), &dev);
        let al: Tensor<3> = Tensor::from_data(TensorData::new(alpha.clone(), [1, cmid, 1]), &dev);
        let b1t: Tensor<1> = Tensor::from_data(TensorData::new(b1.clone(), [cmid]), &dev);
        let b2t: Tensor<1> = Tensor::from_data(TensorData::new(b2.clone(), [cmid]), &dev);
        let w1t: Tensor<3> = Tensor::from_data(TensorData::new(w1.clone(), [cin, cmid, 20]), &dev);
        let w2t: Tensor<3> = Tensor::from_data(TensorData::new(w2.clone(), [cmid, cmid, 7]), &dev);
        let y = module::conv_transpose1d(x, w1t, Some(b1t), ConvTransposeOptions::new([10], [5], [0], [1], 1));
        let s = (y.clone() * al.clone()).sin();
        let y = y + s.powi_scalar(2) / al;
        module::conv1d(y, w2t, Some(b2t), ConvOptions::new([1], [3], [1], 1)).into_data().to_vec::<f32>().unwrap()
    };
    let t0 = Instant::now(); let out = run(); eprintln!("{which} convT-block first {:.2}s", t0.elapsed().as_secs_f64());
    let t0 = Instant::now(); let _ = run(); eprintln!("{which} convT-block second {:.3}s", t0.elapsed().as_secs_f64());
    let (r, m) = rel(&out, &cref); println!("convT-block {which}: len {} rel-L2 {r:e} max-abs {m:e}", out.len());

    // ---- LSTM (one direction, hidden 512, input 512, T=200), gate order i f g o ----
    let (h, inp, tl) = (512usize, 512usize, 200usize);
    let xs = rnd(tl * inp, 11, 1.0); let wih = rnd(4 * h * inp, 12, 0.05); let whh = rnd(4 * h * h, 13, 0.05); let bias = rnd(4 * h, 14, 0.1);
    let sig = |v: f32| 1.0 / (1.0 + (-v).exp());
    let lref = {
        let (mut hs, mut cs) = (vec![0f32; h], vec![0f32; h]); let mut out = vec![0f32; tl * h];
        for t in 0..tl { let mut g = bias.clone();
            for r in 0..4 * h { let mut a = 0f32; for k in 0..inp { a += wih[r * inp + k] * xs[t * inp + k]; } for k in 0..h { a += whh[r * h + k] * hs[k]; } g[r] += a; }
            for j in 0..h { let c = sig(g[h + j]) * cs[j] + sig(g[j]) * g[2 * h + j].tanh(); cs[j] = c; hs[j] = sig(g[3 * h + j]) * c.tanh(); out[t * h + j] = hs[j]; } }
        out };
    let lrun = || {
        let xt: Tensor<2> = Tensor::from_data(TensorData::new(xs.clone(), [tl, inp]), &dev);
        let wih_t: Tensor<2> = Tensor::<2>::from_data(TensorData::new(wih.clone(), [4 * h, inp]), &dev).transpose();
        let whh_t: Tensor<2> = Tensor::<2>::from_data(TensorData::new(whh.clone(), [4 * h, h]), &dev).transpose();
        let b: Tensor<2> = Tensor::from_data(TensorData::new(bias.clone(), [1, 4 * h]), &dev);
        let pre = xt.matmul(wih_t) + b;
        let mut hs: Tensor<2> = Tensor::zeros([1, h], &dev); let mut cs: Tensor<2> = Tensor::zeros([1, h], &dev);
        let mut outs = Vec::with_capacity(tl);
        for t in 0..tl {
            let g = pre.clone().narrow(0, t, 1) + hs.clone().matmul(whh_t.clone());
            let i = activation::sigmoid(g.clone().narrow(1, 0, h)); let f = activation::sigmoid(g.clone().narrow(1, h, h));
            let gg = g.clone().narrow(1, 2 * h, h).tanh(); let o = activation::sigmoid(g.narrow(1, 3 * h, h));
            cs = f * cs + i * gg; hs = o * cs.clone().tanh(); outs.push(hs.clone());
        }
        Tensor::cat(outs, 0).into_data().to_vec::<f32>().unwrap()
    };
    let t0 = Instant::now(); let lo = lrun(); eprintln!("{which} lstm first {:.2}s", t0.elapsed().as_secs_f64());
    let t0 = Instant::now(); let _ = lrun(); eprintln!("{which} lstm second {:.2}s ({} steps)", t0.elapsed().as_secs_f64(), tl);
    let (r, m) = rel(&lo, &lref); println!("lstm {which}: rel-L2 {r:e} max-abs {m:e}");
}
