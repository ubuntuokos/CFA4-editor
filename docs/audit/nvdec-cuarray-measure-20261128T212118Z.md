# NVDEC: pitch-linear surfaces vs CUDA-array output (CFA4-NVDEC-CUARRAY-001)

- Date (UTC): 2026-11-28T21:27Z; CFA4 fffacc3dd
- GPU: NVIDIA RTX A4000 (nvidia-smi index 0, CUDA_VISIBLE_DEVICES=GPU-1f15693b-27aa-d23b-220d-04aa3bab492f); driver 615.71.09
- Kernel module: `NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  615.71.09  Release Build  (dvs-builder@U22-I3-F05-2-4)  Fri Sep  4 22:33:33 UTC 2026`
- Method: `cfa4-cli bench-decode --frames 240`; CPU times and peak RSS from `/usr/bin/time`.

## N3 – bit identity (`bench-decode --hash`, 240 pictures, SHA-256 of the decoded samples)

| File | pitch-linear | CUDA array | Result |
|------|--------------|------------|--------|
| h264_1080p.mp4 | `50aef25445e700ae` | `50aef25445e700ae` | identical |
| h264_2160p.mp4 | `f14eb03c5d283b7f` | `f14eb03c5d283b7f` | identical |
| hevc10_1080p.mp4 | `59d78b28a68dbfc3` | `59d78b28a68dbfc3` | identical |
| hevc10_2160p.mp4 | `d79570b4ed2c8e66` | `d79570b4ed2c8e66` | identical |

## N4 – speed (3 runs per file and mode, the order alternating run by run)

| File | Output | Run | Order | fps | user s | sys s | peak MiB | Path | Decoder counters of the run |
|------|--------|-----|-------|-----|--------|-------|----------|------|-----------------------------|
| h264_1080p.mp4 | pitch | 1 | 1 of 2 | 125.0 | 0.85 | 3.47 | 1201 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| h264_1080p.mp4 | array | 1 | 2 of 2 | 114.4 | 1.01 | 3.61 | 1204 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| h264_1080p.mp4 | array | 2 | 1 of 2 | 118.5 | 1.00 | 3.50 | 1206 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| h264_1080p.mp4 | pitch | 2 | 2 of 2 | 128.1 | 0.85 | 3.38 | 1203 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| h264_1080p.mp4 | pitch | 3 | 1 of 2 | 131.0 | 0.86 | 3.38 | 1206 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| h264_1080p.mp4 | array | 3 | 2 of 2 | 116.6 | 0.97 | 3.48 | 1202 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| h264_2160p.mp4 | pitch | 1 | 1 of 2 | 63.2 | 3.48 | 3.67 | 1441 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| h264_2160p.mp4 | array | 1 | 2 of 2 | 53.4 | 4.47 | 4.76 | 1452 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| h264_2160p.mp4 | array | 2 | 1 of 2 | 54.1 | 4.27 | 4.84 | 1448 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| h264_2160p.mp4 | pitch | 2 | 2 of 2 | 62.1 | 3.62 | 3.63 | 1463 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| h264_2160p.mp4 | pitch | 3 | 1 of 2 | 63.4 | 3.53 | 3.65 | 1439 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| h264_2160p.mp4 | array | 3 | 2 of 2 | 54.3 | 4.34 | 4.85 | 1452 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| hevc10_1080p.mp4 | pitch | 1 | 1 of 2 | 117.0 | 1.51 | 3.40 | 1228 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| hevc10_1080p.mp4 | array | 1 | 2 of 2 | 113.0 | 1.61 | 3.53 | 1222 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| hevc10_1080p.mp4 | array | 2 | 1 of 2 | 111.4 | 1.57 | 3.57 | 1224 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| hevc10_1080p.mp4 | pitch | 2 | 2 of 2 | 115.8 | 1.51 | 3.60 | 1243 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| hevc10_1080p.mp4 | pitch | 3 | 1 of 2 | 116.1 | 1.56 | 3.47 | 1223 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| hevc10_1080p.mp4 | array | 3 | 2 of 2 | 107.1 | 1.61 | 3.69 | 1221 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| hevc10_2160p.mp4 | pitch | 1 | 1 of 2 | 61.4 | 4.73 | 3.81 | 1497 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| hevc10_2160p.mp4 | array | 1 | 2 of 2 | 53.5 | 5.32 | 4.19 | 1516 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| hevc10_2160p.mp4 | array | 2 | 1 of 2 | 53.1 | 5.15 | 4.12 | 1495 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |
| hevc10_2160p.mp4 | pitch | 2 | 2 of 2 | 60.1 | 4.76 | 3.70 | 1493 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| hevc10_2160p.mp4 | pitch | 3 | 1 of 2 | 60.5 | 4.65 | 3.69 | 1492 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: off (0 pictures) |
| hevc10_2160p.mp4 | array | 3 | 2 of 2 | 53.7 | 5.05 | 4.07 | 1495 | ok | NVDEC (240 hardware pictures, 0 fallbacks to software, 0 declined); NVDEC CUDA-array output: on (240 pictures) |

## Összegzés és döntés (E2)

Átlag fps (3 futás):

| Fájl | pitch-linear | CUDA array | Eltérés |
|------|--------------|------------|---------|
| h264_1080p.mp4 | 128,0 | 116,5 | −9,0 % |
| h264_2160p.mp4 | 62,9 | 53,9 | −14,3 % |
| hevc10_1080p.mp4 | 116,3 | 110,5 | −5,0 % |
| hevc10_2160p.mp4 | 60,7 | 53,4 | −11,9 % |

- N3: mind a négy fájlon bitre azonos; minden kép hardverben, a várt úton készült.
- N4: a CUDA-tömbös kimenet minden fájlon és minden futásban lassabb (5–14 %), több CPU-időt
  (user és sys) használ, a csúcsmemória gyakorlatilag azonos.
- Döntés az E2 szerint (tulajdonos, 2026-11-28: „igen”): a `playback.nvdecCudaArray` alapból
  **kikapcsolva marad**; a GPU-interop (CUDA ↔ Vulkan, visszamásolás nélkül) külön tervbe kerül.

