# cfa4-face

Face detection for CFA4 (layer L2): Auto Reframe's **Face** subject and the Quick Clip split screen
(CFA4-CFA3-CREATIVE-001 0.4 §3 and §5a; gaps.md G12).

- **Model:** YuNet (`yunet_n_dynamic.onnx`, about 320 KB) from
  [libfacedetection.train](https://github.com/ShiqiYu/libfacedetection.train), BSD-3-Clause,
  © Shiqi Yu. It is **never bundled or committed**: the user downloads it once after accepting its
  licence (`face.model`, `face.downloadModel {licenseAccepted: true}`), into
  `<data dir>/models/yunet/` (`$CFA4_MODELS_DIR/yunet/` when set; on the owner's test machine `/opt/AI-modells/CFA4/yunet/`), pinned to commit `dca340aa…` and checked against its SHA-256 before
  every load. A licence note (`yunet.attribution`) is written next to it.
- **Inference:** feature `yunet`, on the CPU through `tract` (pure Rust, MIT OR Apache-2.0); any
  picture size (padded to a multiple of 32). No GPU and no GPU vendor needed.
- **Without the model** (or the feature) nothing fails: Auto Reframe keeps the saliency centroid.
- `decode`, `nms` and `pick` are pure functions, tested without the model; the end-to-end test runs the real model when it finds it in `$CFA4_MODELS_DIR/yunet/` (default
  `/opt/AI-modells/CFA4`) or at `CFA4_YUNET_MODEL=/path/yunet_n_dynamic.onnx`.
- `examples/probe.rs`: faces in a raw RGB file (`ffmpeg -i in.jpg -f rawvideo -pix_fmt rgb24 in.rgb`).
