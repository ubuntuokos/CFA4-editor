# cfa4-gpu

The wgpu (Vulkan) compositor and export renderer. `unsafe` is forbidden here (`unsafe_code = "forbid"`);
everything that touches raw CUDA or Vulkan handles lives in `crates/platform`.

## Shared device and decoded pictures on the GPU (CFA4-GPU-INTEROP-001)

- `register_adapter_selector` / `shared_adapter`: the platform picks the adapter, so the compositor runs on the
  GPU NVDEC decodes on (matched by device UUID); the fallback is wgpu's default adapter.
- `shared_device`: the compositor's device, opened with `VULKAN_EXTERNAL_MEMORY_FD` where the adapter has it.
- `shared::SharedBiplanar` holds an NV12 / P016 picture in a wgpu buffer; `shared::Unpacker` turns it into the
  planar textures the compositor samples, bit for bit equal to uploading the host copy (tested on lavapipe).
- Off by default: the `playback.gpuInterop` setting, or `CFA4_GPU_INTEROP=1` for processes that do not apply
  settings. `perf.stats` `decode.hardware.gpuInterop` shows `enabled`, `frames`, `fallbacks` and `devices`.
