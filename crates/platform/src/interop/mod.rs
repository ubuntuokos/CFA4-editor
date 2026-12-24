//! CUDA ↔ Vulkan interop (CFA4-GPU-INTEROP-001): a decoded NVDEC picture handed to wgpu through
//! GPU memory both APIs share, instead of through the host. M0: the feasibility probe
//! ([`probe::run`], `cfa4-cli gpu-interop-probe`).
#[allow(unsafe_code)]
pub mod cuda;
#[allow(unsafe_code)]
pub mod dmabuf;
pub mod pool;
pub mod probe;
#[allow(unsafe_code)]
pub mod vulkan;
