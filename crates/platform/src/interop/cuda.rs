//! CUDA side of the CUDA ↔ Vulkan interop (CFA4-GPU-INTEROP-001): the devices' UUIDs, and Vulkan
//! memory imported as external memory (CUDA Driver API, "External Resource Interoperability";
//! `libcuda.so.1` loaded at run time, no toolkit needed).
use std::ffi::{c_char, c_int, c_void};
use std::os::fd::{IntoRawFd, OwnedFd};
use std::ptr;

use crate::nvdec::ffi::*;

fn status(code: c_int, operation: &str) -> Result<(), String> {
    if code == 0 { Ok(()) } else { Err(format!("{operation} failed ({code})")) }
}

/// The driver functions the interop uses. Plain function pointers: copy them into a closure.
#[derive(Clone, Copy)]
pub struct Cuda {
    count: DeviceGetCount,
    name: DeviceGetName,
    uuid: DeviceGetUuid,
    import: ImportExternalMemory,
    mapped_buffer: ExternalMemoryGetMappedBuffer,
    mapped_array: Option<ExternalMemoryGetMappedMipmappedArray>,
    array_destroy: Option<MipmappedArrayDestroy>,
    destroy: DestroyExternalMemory,
    free: MemFree,
    copy: Memcpy2D,
    sync: CtxSynchronize,
}

/// One CUDA device as the driver lists it.
pub struct CudaDevice {
    pub ordinal: i32,
    pub name: String,
    pub uuid: [u8; 16],
}

impl Cuda {
    /// The functions and the library that must outlive them (keep it alive as long as `Self`).
    pub fn load() -> Result<(Self, libloading::Library), String> {
        // SAFETY: the signatures are NVIDIA's public CUDA Driver API (`dynlink_cuda.h`); the
        // pointers are copied out while `library` is alive, and the caller keeps it alive.
        unsafe {
            let library = libloading::Library::new("libcuda.so.1").map_err(|e| format!("no NVIDIA CUDA driver: {e}"))?;
            let init: libloading::Symbol<'_, unsafe extern "C" fn(u32) -> c_int> = library.get(b"cuInit\0").map_err(|e| e.to_string())?;
            status(init(0), "cuInit")?;
            let uuid = match library.get::<DeviceGetUuid>(b"cuDeviceGetUuid_v2\0") {
                Ok(f) => *f,
                Err(_) => *library.get::<DeviceGetUuid>(b"cuDeviceGetUuid\0").map_err(|e| e.to_string())?,
            };
            let cuda = Self {
                count: *library.get(b"cuDeviceGetCount\0").map_err(|e| e.to_string())?,
                name: *library.get(b"cuDeviceGetName\0").map_err(|e| e.to_string())?,
                uuid,
                import: *library.get(b"cuImportExternalMemory\0").map_err(|e| e.to_string())?,
                mapped_buffer: *library.get(b"cuExternalMemoryGetMappedBuffer\0").map_err(|e| e.to_string())?,
                mapped_array: library.get(b"cuExternalMemoryGetMappedMipmappedArray\0").ok().map(|f| *f),
                array_destroy: library.get(b"cuMipmappedArrayDestroy\0").ok().map(|f| *f),
                destroy: *library.get(b"cuDestroyExternalMemory\0").map_err(|e| e.to_string())?,
                free: *library.get(b"cuMemFree_v2\0").map_err(|e| e.to_string())?,
                copy: *library.get(b"cuMemcpy2D_v2\0").map_err(|e| e.to_string())?,
                sync: *library.get(b"cuCtxSynchronize\0").map_err(|e| e.to_string())?,
            };
            Ok((cuda, library))
        }
    }

    /// Every CUDA device with its name and UUID (no context needed).
    pub fn devices(&self) -> Result<Vec<CudaDevice>, String> {
        let mut count = 0;
        // SAFETY: the out-pointer is live; cuInit has run (load).
        status(unsafe { (self.count)(&mut count) }, "cuDeviceGetCount")?;
        let mut out = Vec::new();
        for ordinal in 0..count.clamp(0, 64) {
            let mut name = [0 as c_char; 256];
            // SAFETY: the buffer holds `len` bytes; the driver writes a NUL-terminated name.
            status(unsafe { (self.name)(name.as_mut_ptr(), name.len() as c_int, ordinal) }, "cuDeviceGetName")?;
            let mut uuid = CUuuid { bytes: [0; 16] };
            // SAFETY: the out-pointer is a live 16-byte struct.
            status(unsafe { (self.uuid)(&mut uuid, ordinal) }, "cuDeviceGetUuid")?;
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            let name = String::from_utf8_lossy(&name[..end].iter().map(|&c| c as u8).collect::<Vec<_>>()).into_owned();
            out.push(CudaDevice { ordinal, name, uuid: uuid.bytes });
        }
        Ok(out)
    }

    /// Import Vulkan memory exported as an opaque file descriptor (`size`: the allocation's size).
    /// The CUDA context must be current. On success the driver owns the descriptor.
    pub fn import(&self, fd: OwnedFd, size: u64) -> Result<External, String> {
        // SAFETY: plain C data; zero is valid for every field (the union's fd is set below).
        let mut desc: CUDA_EXTERNAL_MEMORY_HANDLE_DESC = unsafe { std::mem::zeroed() };
        desc.type_ = CU_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD;
        let raw = fd.into_raw_fd();
        desc.handle.fd = raw;
        desc.size = size;
        let mut handle = ptr::null_mut();
        // SAFETY: desc and the out-pointer are live; the context is current (caller).
        let st = unsafe { (self.import)(&mut handle, &desc) };
        if st != 0 || handle.is_null() {
            // the descriptor stays ours when the import fails: close it
            // SAFETY: `raw` came from `into_raw_fd` above and was not taken by the driver.
            drop(unsafe { <OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(raw) });
            return Err(format!("cuImportExternalMemory failed ({st})"));
        }
        Ok(External { cuda: *self, handle, size })
    }

    /// `cuMemcpy2D` between two device addresses (the context must be current).
    pub fn copy_device(&self, src: u64, src_pitch: usize, dst: u64, dst_pitch: usize, width: usize, rows: usize) -> Result<(), String> {
        // SAFETY: plain C data (integers and nullable pointers) permits an all-zero value.
        let mut copy: CUDA_MEMCPY2D = unsafe { std::mem::zeroed() };
        copy.srcMemoryType = CU_MEMORYTYPE_DEVICE;
        copy.srcDevice = src;
        copy.srcPitch = src_pitch;
        copy.dstMemoryType = CU_MEMORYTYPE_DEVICE;
        copy.dstDevice = dst;
        copy.dstPitch = dst_pitch;
        copy.WidthInBytes = width;
        copy.Height = rows;
        // SAFETY: the caller passes device ranges of at least `pitch * rows` bytes that stay
        // valid for this synchronous call, with the context current.
        status(unsafe { (self.copy)(&copy) }, "cuMemcpy2D (device to device)")
    }

    /// `cuMemcpy2D` from a device address into `host` (rows of `width` bytes, packed).
    pub fn copy_to_host(&self, src: u64, src_pitch: usize, host: &mut [u8], width: usize, rows: usize) -> Result<(), String> {
        if width.checked_mul(rows) != Some(host.len()) {
            return Err("CUDA host copy does not fit its buffer".into());
        }
        // SAFETY: plain C data (integers and nullable pointers) permits an all-zero value.
        let mut copy: CUDA_MEMCPY2D = unsafe { std::mem::zeroed() };
        copy.srcMemoryType = CU_MEMORYTYPE_DEVICE;
        copy.srcDevice = src;
        copy.srcPitch = src_pitch;
        copy.dstMemoryType = CU_MEMORYTYPE_HOST;
        copy.dstHost = host.as_mut_ptr().cast::<c_void>();
        copy.dstPitch = width;
        copy.WidthInBytes = width;
        copy.Height = rows;
        // SAFETY: `host` holds exactly `width * rows` bytes (checked above); the source range is
        // valid for this synchronous call, with the context current (caller).
        status(unsafe { (self.copy)(&copy) }, "cuMemcpy2D (device to host)")
    }

    /// Wait for all work of the current context.
    pub fn synchronize(&self) -> Result<(), String> {
        // SAFETY: no arguments; the context is current (caller).
        status(unsafe { (self.sync)() }, "cuCtxSynchronize")
    }
}

/// Imported external memory; destroyed on drop (the context must be current then).
pub struct External {
    cuda: Cuda,
    handle: *mut c_void,
    size: u64,
}

impl External {
    /// The first `size` bytes as one device address (`cuExternalMemoryGetMappedBuffer`); drop the
    /// [`MappedBuffer`] before this memory.
    pub fn mapped_buffer(&self, size: u64) -> Result<MappedBuffer, String> {
        if size > self.size {
            return Err("the mapped buffer is larger than the imported memory".into());
        }
        // SAFETY: plain C data; zero is valid for every field.
        let mut desc: CUDA_EXTERNAL_MEMORY_BUFFER_DESC = unsafe { std::mem::zeroed() };
        desc.size = size;
        let mut address = 0u64;
        // SAFETY: the handle is live (self), desc and out-pointer are live, context current.
        status(unsafe { (self.cuda.mapped_buffer)(&mut address, self.handle, &desc) }, "cuExternalMemoryGetMappedBuffer")?;
        if address == 0 {
            return Err("cuExternalMemoryGetMappedBuffer returned a null address".into());
        }
        Ok(MappedBuffer { cuda: self.cuda, address })
    }

    /// Whether the driver maps this memory as a mipmapped CUDA array with `desc` (the B2 probe:
    /// the decoder's surfaces need `CUDA_ARRAY3D_VIDEO_ENCODE_DECODE`). The array is destroyed again.
    pub fn try_mapped_array(&self, desc: CUDA_ARRAY3D_DESCRIPTOR) -> Result<(), String> {
        let (Some(map), Some(destroy)) = (self.cuda.mapped_array, self.cuda.array_destroy) else {
            return Err("the driver has no cuExternalMemoryGetMappedMipmappedArray".into());
        };
        // SAFETY: plain C data; zero is valid for every field.
        let mut d: CUDA_EXTERNAL_MEMORY_MIPMAPPED_ARRAY_DESC = unsafe { std::mem::zeroed() };
        d.arrayDesc = desc;
        d.numLevels = 1;
        let mut array = ptr::null_mut();
        // SAFETY: the handle is live (self), desc and out-pointer are live, context current.
        status(unsafe { map(&mut array, self.handle, &d) }, "cuExternalMemoryGetMappedMipmappedArray")?;
        if !array.is_null() {
            // SAFETY: the array was just created from this memory and is not used anywhere else.
            status(unsafe { destroy(array) }, "cuMipmappedArrayDestroy")?;
        }
        Ok(())
    }
}

impl Drop for External {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful import; the owner drops its mapped buffers
        // first and keeps the context current.
        if let Err(e) = status(unsafe { (self.cuda.destroy)(self.handle) }, "cuDestroyExternalMemory") {
            log::warn!("{e}");
        }
    }
}

/// A device address over imported memory; freed on drop (the context must be current then).
pub struct MappedBuffer {
    cuda: Cuda,
    pub address: u64,
}

impl Drop for MappedBuffer {
    fn drop(&mut self) {
        // SAFETY: the address came from cuExternalMemoryGetMappedBuffer and is freed once, with
        // cuMemFree as the Driver API requires, before its external memory is destroyed.
        if let Err(e) = status(unsafe { (self.cuda.free)(self.address) }, "cuMemFree") {
            log::warn!("{e}");
        }
    }
}
