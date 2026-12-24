//! R3.0 spike: Whisper encoder in Burn 0.22 vs candle CPU.
use std::time::Instant;

use burn::tensor::ops::ConvOptions;
use burn::tensor::{activation, module, Device, Tensor, TensorData};
use safetensors::SafeTensors;

#[derive(serde::Deserialize)]
struct Cfg { num_mel_bins: usize, d_model: usize, encoder_layers: usize, encoder_attention_heads: usize, max_source_positions: usize }

fn lcg(n: usize) -> Vec<f32> {
    let mut s: u64 = 0x1234_5678_9abc_def0;
    (0..n).map(|_| { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (((s >> 33) as f32) / (1u64 << 31) as f32 - 0.5) * 2.0 }).collect()
}

fn f32s(st: &SafeTensors, name: &str) -> (Vec<f32>, Vec<usize>) {
    let t = st.tensor(name).unwrap_or_else(|_| panic!("missing {name}"));
    let v: Vec<f32> = t.data().chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    (v, t.shape().to_vec())
}

// ---------- Burn ----------
struct Lin { wt: Tensor<3>, b: Option<Tensor<3>> }
struct Ln { w: Tensor<3>, b: Tensor<3> }
struct Layer { q: Lin, k: Lin, v: Lin, o: Lin, ln1: Ln, fc1: Lin, fc2: Lin, ln2: Ln }
struct Enc { c1w: Tensor<3>, c1b: Tensor<1>, c2w: Tensor<3>, c2b: Tensor<1>, pos: Tensor<3>, layers: Vec<Layer>, ln: Ln, heads: usize }

fn t1(st: &SafeTensors, n: &str, dev: &Device) -> Tensor<1> { let (v, s) = f32s(st, n); Tensor::from_data(TensorData::new(v, s), dev) }
fn t3(st: &SafeTensors, n: &str, dev: &Device) -> Tensor<3> { let (v, s) = f32s(st, n); Tensor::from_data(TensorData::new(v, s), dev) }
fn lin(st: &SafeTensors, p: &str, bias: bool, dev: &Device) -> Lin {
    let (v, s) = f32s(st, &format!("{p}.weight"));
    let w: Tensor<2> = Tensor::from_data(TensorData::new(v, s), dev);
    let b = bias.then(|| t1(st, &format!("{p}.bias"), dev).reshape([1, 1, -1]));
    Lin { wt: w.transpose().unsqueeze::<3>(), b }
}
fn ln(st: &SafeTensors, p: &str, dev: &Device) -> Ln {
    Ln { w: t1(st, &format!("{p}.weight"), dev).reshape([1, 1, -1]), b: t1(st, &format!("{p}.bias"), dev).reshape([1, 1, -1]) }
}
impl Lin { fn f(&self, x: Tensor<3>) -> Tensor<3> { let y = x.matmul(self.wt.clone()); match &self.b { Some(b) => y + b.clone(), None => y } } }
impl Ln { fn f(&self, x: Tensor<3>) -> Tensor<3> {
    let mu = x.clone().mean_dim(2); let xc = x - mu; let var = xc.clone().powi_scalar(2).mean_dim(2);
    xc / (var + 1e-5f32).sqrt() * self.w.clone() + self.b.clone() } }

impl Enc {
    fn load(cfg: &Cfg, st: &SafeTensors, dev: &Device) -> Self {
        let p = "model.encoder";
        let layers = (0..cfg.encoder_layers).map(|i| { let l = format!("{p}.layers.{i}");
            Layer { q: lin(st, &format!("{l}.self_attn.q_proj"), true, dev), k: lin(st, &format!("{l}.self_attn.k_proj"), false, dev), v: lin(st, &format!("{l}.self_attn.v_proj"), true, dev), o: lin(st, &format!("{l}.self_attn.out_proj"), true, dev),
                ln1: ln(st, &format!("{l}.self_attn_layer_norm"), dev), fc1: lin(st, &format!("{l}.fc1"), true, dev), fc2: lin(st, &format!("{l}.fc2"), true, dev), ln2: ln(st, &format!("{l}.final_layer_norm"), dev) } }).collect();
        let (pv, ps) = f32s(st, &format!("{p}.embed_positions.weight"));
        let pos: Tensor<2> = Tensor::from_data(TensorData::new(pv, ps), dev);
        Enc { c1w: t3(st, &format!("{p}.conv1.weight"), dev), c1b: t1(st, &format!("{p}.conv1.bias"), dev), c2w: t3(st, &format!("{p}.conv2.weight"), dev), c2b: t1(st, &format!("{p}.conv2.bias"), dev),
            pos: pos.narrow(0, 0, cfg.max_source_positions).unsqueeze::<3>(), layers, ln: ln(st, &format!("{p}.layer_norm"), dev), heads: cfg.encoder_attention_heads }
    }
    fn forward(&self, mel: Tensor<3>) -> Tensor<3> {
        let x = activation::gelu(module::conv1d(mel, self.c1w.clone(), Some(self.c1b.clone()), ConvOptions::new([1], [1], [1], 1)));
        let x = activation::gelu(module::conv1d(x, self.c2w.clone(), Some(self.c2b.clone()), ConvOptions::new([2], [1], [1], 1)));
        let mut x = x.swap_dims(1, 2) + self.pos.clone();
        let [_, t, d] = x.dims(); let h = self.heads; let dh = d / h;
        for l in &self.layers {
            let y = l.ln1.f(x.clone());
            let sp = |z: Tensor<3>| z.reshape([1, t, h, dh]).swap_dims(1, 2);
            let q = sp(l.q.f(y.clone())).mul_scalar((dh as f32).powf(-0.5));
            let k = sp(l.k.f(y.clone())); let v = sp(l.v.f(y));
            let w = activation::softmax(q.matmul(k.swap_dims(2, 3)), 3);
            let a = w.matmul(v).swap_dims(1, 2).reshape([1, t, d]);
            x = x + l.o.f(a);
            let m = l.fc2.f(activation::gelu(l.fc1.f(l.ln2.f(x.clone()))));
            x = x + m;
        }
        self.ln.f(x)
    }
}

// ---------- candle ----------
fn candle_encode(cfg: &Cfg, path: &str, mel: &[f32]) -> Vec<f32> {
    use candle_core::{DType, Device as CD, Module, Tensor as CT};
    use candle_nn::{Conv1dConfig, VarBuilder};
    let dev = CD::Cpu; let d = cfg.d_model;
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[path], DType::F32, &dev).unwrap() }.pp("model.encoder");
    let c1 = candle_nn::conv1d(cfg.num_mel_bins, d, 3, Conv1dConfig { padding: 1, stride: 1, ..Default::default() }, vb.pp("conv1")).unwrap();
    let c2 = candle_nn::conv1d(d, d, 3, Conv1dConfig { padding: 1, stride: 2, ..Default::default() }, vb.pp("conv2")).unwrap();
    let pos = vb.get((cfg.max_source_positions, d), "embed_positions.weight").unwrap();
    let x = CT::from_vec(mel.to_vec(), (1, cfg.num_mel_bins, 3000), &dev).unwrap();
    let x = c1.forward(&x).unwrap().gelu_erf().unwrap(); let x = c2.forward(&x).unwrap().gelu_erf().unwrap();
    let mut x = x.transpose(1, 2).unwrap().broadcast_add(&pos).unwrap();
    let h = cfg.encoder_attention_heads; let dh = d / h; let t = 1500;
    for i in 0..cfg.encoder_layers {
        let vb = vb.pp(format!("layers.{i}"));
        let ln1 = candle_nn::layer_norm(d, 1e-5, vb.pp("self_attn_layer_norm")).unwrap();
        let sa = vb.pp("self_attn");
        let (q, k, v, o) = (candle_nn::linear(d, d, sa.pp("q_proj")).unwrap(), candle_nn::linear_no_bias(d, d, sa.pp("k_proj")).unwrap(), candle_nn::linear(d, d, sa.pp("v_proj")).unwrap(), candle_nn::linear(d, d, sa.pp("out_proj")).unwrap());
        let y = ln1.forward(&x).unwrap();
        let sp = |z: CT| z.reshape((1, t, h, dh)).unwrap().transpose(1, 2).unwrap().contiguous().unwrap();
        let qq = (sp(q.forward(&y).unwrap()) * (dh as f64).powf(-0.5)).unwrap(); let kk = sp(k.forward(&y).unwrap()); let vv = sp(v.forward(&y).unwrap());
        let w = candle_nn::ops::softmax_last_dim(&qq.matmul(&kk.transpose(2, 3).unwrap().contiguous().unwrap()).unwrap()).unwrap();
        let a = w.matmul(&vv).unwrap().transpose(1, 2).unwrap().contiguous().unwrap().reshape((1, t, d)).unwrap();
        x = (&x + o.forward(&a).unwrap()).unwrap();
        let ln2 = candle_nn::layer_norm(d, 1e-5, vb.pp("final_layer_norm")).unwrap();
        let (f1, f2) = (candle_nn::linear(d, 4 * d, vb.pp("fc1")).unwrap(), candle_nn::linear(4 * d, d, vb.pp("fc2")).unwrap());
        let m = f2.forward(&f1.forward(&ln2.forward(&x).unwrap()).unwrap().gelu_erf().unwrap()).unwrap();
        x = (&x + m).unwrap();
    }
    let ln = candle_nn::layer_norm(d, 1e-5, vb.pp("layer_norm")).unwrap();
    ln.forward(&x).unwrap().flatten_all().unwrap().to_vec1().unwrap()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = &a[1]; let which = a[2].as_str(); let runs: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(3);
    let cfg: Cfg = serde_json::from_slice(&std::fs::read(format!("{dir}/config.json")).unwrap()).unwrap();
    let mel = lcg(cfg.num_mel_bins * 3000);
    let path = format!("{dir}/model.safetensors");
    let out: Vec<f32>;
    if which == "candle" {
        let t = Instant::now(); out = candle_encode(&cfg, &path, &mel); eprintln!("candle-cpu first run {:.2}s", t.elapsed().as_secs_f64());
        for _ in 1..runs { let t = Instant::now(); let _ = candle_encode(&cfg, &path, &mel); eprintln!("candle-cpu run {:.2}s", t.elapsed().as_secs_f64()); }
    } else {
        let dev = match which { "flex" => Device::flex(), "vulkan" => Device::vulkan(Default::default()), #[cfg(feature = "cuda")] "cuda" => Device::cuda(0), o => panic!("backend {o}") };
        let bytes = std::fs::read(&path).unwrap(); let st = SafeTensors::deserialize(&bytes).unwrap();
        let t = Instant::now(); let enc = Enc::load(&cfg, &st, &dev); eprintln!("{which} load {:.2}s", t.elapsed().as_secs_f64());
        let run = || { let m: Tensor<3> = Tensor::from_data(TensorData::new(mel.clone(), [1, cfg.num_mel_bins, 3000]), &dev); enc.forward(m).into_data().to_vec::<f32>().unwrap() };
        let t = Instant::now(); out = run(); eprintln!("{which} first run {:.2}s (incl. kernel compile)", t.elapsed().as_secs_f64());
        for _ in 1..runs { let t = Instant::now(); let _ = run(); eprintln!("{which} run {:.2}s", t.elapsed().as_secs_f64()); }
    }
    let bytes: Vec<u8> = out.iter().flat_map(|f| f.to_le_bytes()).collect();
    std::fs::write(format!("/tmp/out-{which}.f32"), bytes).unwrap();
    eprintln!("wrote {} floats, first {:?}", out.len(), &out[..3]);
}
