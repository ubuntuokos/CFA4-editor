# GPU interop probe (CFA4-GPU-INTEROP-001 M0)

- Date (UTC): 2026-11-29T06:04Z; CFA4 f4334bbe0
- GPU: NVIDIA RTX A4000 (nvidia-smi index 0, CUDA_VISIBLE_DEVICES=GPU-1f15693b-27aa-d23b-220d-04aa3bab492f); driver 615.71.09
- Kernel module: `NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  615.71.09  Release Build  (dvs-builder@U22-I3-F05-2-4)  Fri Sep  4 22:33:33 UTC 2026`
- Method: `cfa4-cli gpu-interop-probe <file> --frames 8` per file

## Summary

| File | B1 (GPU-internal copy into a wgpu buffer, bit-identical) | B2 (imported memory as a decoder CUDA array) |
|------|------|------|
| h264_1080p.mp4 | B1 works | accepted |
| h264_2160p.mp4 | B1 works | accepted |
| hevc10_1080p.mp4 | B1 works | accepted |
| hevc10_2160p.mp4 | B1 works | accepted |

## h264_1080p.mp4


- File: `target/fixtures/nvdec-cuarray/ffmpeg-9.1/h264_1080p.mp4`; pictures checked: 8

### CUDA devices

| Ordinal | Name | UUID |
|---|---|---|
| 0 | NVIDIA RTX A4000 | `GPU-1f15693b-27aa-d23b-220d-04aa3bab492f` |

### Vulkan adapters

| Name | UUID | External memory (fd) | CUDA device 0 |
|---|---|---|---|
| NVIDIA RTX A1000 | `GPU-f17bc7a0-573c-48d2-5463-6d9474db2333` | yes | no |
| NVIDIA RTX A4000 | `GPU-1f15693b-27aa-d23b-220d-04aa3bab492f` | yes | yes |
| llvmpipe (LLVM 21.1.8, 256 bits) | `GPU-6d657361-3236-2e33-2e31-202d206b6900` | yes | no |

### Steps

1. Vulkan device on CUDA device 0's GPU (NVIDIA RTX A4000) with `VULKAN_EXTERNAL_MEMORY_FD`: ok
2. NVDEC decoder: ok (1920x1088 coded, 8 bits; 3342336 bytes per picture slot)
3. Exportable Vulkan buffer: ok (26738688 bytes, allocation 26738688)
4. CUDA import of the Vulkan memory (`cuImportExternalMemory`, mapped buffer): ok
5. Decoded 10 pictures; 8 copied device → device into the shared buffer
   (mapped surface 1088 rows of 1920 sample bytes; shared buffer rows padded to 2048 bytes)
6. wgpu reads the shared buffer back: 8 of 8 pictures bit-identical with the host copy
7. Copy time per picture: device → device 0.029 ms, device → host (today's readback) 1.225 ms
8. B2: the driver maps the imported memory as an NV12 / P016 CUDA array with `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE`: yes

**B1: works.** **B2 (array mapping): accepted.**

## h264_2160p.mp4


- File: `target/fixtures/nvdec-cuarray/ffmpeg-9.1/h264_2160p.mp4`; pictures checked: 8

### CUDA devices

| Ordinal | Name | UUID |
|---|---|---|
| 0 | NVIDIA RTX A4000 | `GPU-1f15693b-27aa-d23b-220d-04aa3bab492f` |

### Vulkan adapters

| Name | UUID | External memory (fd) | CUDA device 0 |
|---|---|---|---|
| NVIDIA RTX A1000 | `GPU-f17bc7a0-573c-48d2-5463-6d9474db2333` | yes | no |
| NVIDIA RTX A4000 | `GPU-1f15693b-27aa-d23b-220d-04aa3bab492f` | yes | yes |
| llvmpipe (LLVM 21.1.8, 256 bits) | `GPU-6d657361-3236-2e33-2e31-202d206b6900` | yes | no |

### Steps

1. Vulkan device on CUDA device 0's GPU (NVIDIA RTX A4000) with `VULKAN_EXTERNAL_MEMORY_FD`: ok
2. NVDEC decoder: ok (3840x2160 coded, 8 bits; 12533760 bytes per picture slot)
3. Exportable Vulkan buffer: ok (100270080 bytes, allocation 100270080)
4. CUDA import of the Vulkan memory (`cuImportExternalMemory`, mapped buffer): ok
5. Decoded 10 pictures; 8 copied device → device into the shared buffer
   (mapped surface 2160 rows of 3840 sample bytes; shared buffer rows padded to 3840 bytes)
6. wgpu reads the shared buffer back: 8 of 8 pictures bit-identical with the host copy
7. Copy time per picture: device → device 0.062 ms, device → host (today's readback) 3.573 ms
8. B2: the driver maps the imported memory as an NV12 / P016 CUDA array with `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE`: yes

**B1: works.** **B2 (array mapping): accepted.**

## hevc10_1080p.mp4


- File: `target/fixtures/nvdec-cuarray/ffmpeg-9.1/hevc10_1080p.mp4`; pictures checked: 8

### CUDA devices

| Ordinal | Name | UUID |
|---|---|---|
| 0 | NVIDIA RTX A4000 | `GPU-1f15693b-27aa-d23b-220d-04aa3bab492f` |

### Vulkan adapters

| Name | UUID | External memory (fd) | CUDA device 0 |
|---|---|---|---|
| NVIDIA RTX A1000 | `GPU-f17bc7a0-573c-48d2-5463-6d9474db2333` | yes | no |
| NVIDIA RTX A4000 | `GPU-1f15693b-27aa-d23b-220d-04aa3bab492f` | yes | yes |
| llvmpipe (LLVM 21.1.8, 256 bits) | `GPU-6d657361-3236-2e33-2e31-202d206b6900` | yes | no |

### Steps

1. Vulkan device on CUDA device 0's GPU (NVIDIA RTX A4000) with `VULKAN_EXTERNAL_MEMORY_FD`: ok
2. NVDEC decoder: ok (1920x1088 coded, 10 bits; 6266880 bytes per picture slot)
3. Exportable Vulkan buffer: ok (50135040 bytes, allocation 50135040)
4. CUDA import of the Vulkan memory (`cuImportExternalMemory`, mapped buffer): ok
5. Decoded 12 pictures; 8 copied device → device into the shared buffer
   (mapped surface 1088 rows of 3840 sample bytes; shared buffer rows padded to 3840 bytes)
6. wgpu reads the shared buffer back: 8 of 8 pictures bit-identical with the host copy
7. Copy time per picture: device → device 0.044 ms, device → host (today's readback) 1.914 ms
8. B2: the driver maps the imported memory as an NV12 / P016 CUDA array with `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE`: yes

**B1: works.** **B2 (array mapping): accepted.**

## hevc10_2160p.mp4


- File: `target/fixtures/nvdec-cuarray/ffmpeg-9.1/hevc10_2160p.mp4`; pictures checked: 8

### CUDA devices

| Ordinal | Name | UUID |
|---|---|---|
| 0 | NVIDIA RTX A4000 | `GPU-1f15693b-27aa-d23b-220d-04aa3bab492f` |

### Vulkan adapters

| Name | UUID | External memory (fd) | CUDA device 0 |
|---|---|---|---|
| NVIDIA RTX A1000 | `GPU-f17bc7a0-573c-48d2-5463-6d9474db2333` | yes | no |
| NVIDIA RTX A4000 | `GPU-1f15693b-27aa-d23b-220d-04aa3bab492f` | yes | yes |
| llvmpipe (LLVM 21.1.8, 256 bits) | `GPU-6d657361-3236-2e33-2e31-202d206b6900` | yes | no |

### Steps

1. Vulkan device on CUDA device 0's GPU (NVIDIA RTX A4000) with `VULKAN_EXTERNAL_MEMORY_FD`: ok
2. NVDEC decoder: ok (3840x2176 coded, 10 bits; 25067520 bytes per picture slot)
3. Exportable Vulkan buffer: ok (200540160 bytes, allocation 200540160)
4. CUDA import of the Vulkan memory (`cuImportExternalMemory`, mapped buffer): ok
5. Decoded 12 pictures; 8 copied device → device into the shared buffer
   (mapped surface 2176 rows of 7680 sample bytes; shared buffer rows padded to 7680 bytes)
6. wgpu reads the shared buffer back: 8 of 8 pictures bit-identical with the host copy
7. Copy time per picture: device → device 0.134 ms, device → host (today's readback) 7.963 ms
8. B2: the driver maps the imported memory as an NV12 / P016 CUDA array with `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE`: yes

**B1: works.** **B2 (array mapping): accepted.**

## Összegzés (M0)

- **B1 működik** mind a négy fájlon: a dekódolt NVDEC-kép GPU-n belüli másolással jut a wgpu-pufferbe, és
  8/8 kép bitre azonos a mai host-másolattal. A CUDA 0. eszköze (A4000) és a Vulkan-adapter UUID alapján
  egyezett; mindkét NVIDIA-adapter tud exportálható memóriát.
- Másolási idő képenként: eszköz → eszköz 0,029–0,134 ms, eszköz → host (a mai visszaolvasás)
  1,225–7,963 ms – a GPU-n belüli másolás 40–60-szor gyorsabb, és a CPU-n nem kell átrendezni.
- **B2:** a meghajtó az importált memóriát `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE` jelzővel NV12 / P016
  CUDA-tömbként leképezi; hogy a dekóder be is regisztrálja-e (`cuvidRegisterDecodeSurfaces`), azt a
  próba nem nézte. A terv szerint a fejlesztés a B1-en halad (G2), a B2 későbbi lehetőség.
- A 2160p HEVC Main 10 kódolt mérete 3840x2176: a felület 16 sorral magasabb a megjelenítettnél, a
  vágást (crop) a GPU-s úton is alkalmazni kell.
- Döntés a terv szerint: az M0 sikeres, az M1–M5 folytatódik.

