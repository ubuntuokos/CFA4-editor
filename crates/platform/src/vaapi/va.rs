//! libva itself (Linux): `libva.so.2` and `libva-drm.so.2` are loaded at run time (a system without
//! them simply has no hardware decoder), a display is opened on a DRM render node, and a [`Session`]
//! (decode configuration, context and surfaces for one stream) decodes pictures and reads them back
//! as NV12 images.
//!
//! FFI module (docs/adr/0001-platform-ffi.md): every `unsafe` block has a `// SAFETY:` comment, the
//! public API is safe, and the one callback into Rust (libva's error messages) runs under
//! `catch_unwind`.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use cfa4_frame::VideoFrame;
use libloading::Library;

use super::Accel;
use super::encode_caps::{self, EncodeCaps};
use super::ffi::{self, VAConfigAttrib, VAImage, VAImageFormat, VASurfaceID};
use crate::biplanar::{self, Biplanar, Geometry};

/// The libva entry points (the libraries stay loaded for the life of the process).
struct Api {
    _va: Library,
    _drm: Library,
    initialize: ffi::vaInitialize,
    terminate: ffi::vaTerminate,
    error_str: ffi::vaErrorStr,
    vendor_string: ffi::vaQueryVendorString,
    set_info_callback: ffi::vaSetInfoCallback,
    set_error_callback: ffi::vaSetErrorCallback,
    get_config_attributes: ffi::vaGetConfigAttributes,
    query_config_entrypoints: ffi::vaQueryConfigEntrypoints,
    max_num_entrypoints: ffi::vaMaxNumEntrypoints,
    create_config: ffi::vaCreateConfig,
    destroy_config: ffi::vaDestroyConfig,
    create_surfaces: ffi::vaCreateSurfaces,
    destroy_surfaces: ffi::vaDestroySurfaces,
    create_context: ffi::vaCreateContext,
    destroy_context: ffi::vaDestroyContext,
    create_buffer: ffi::vaCreateBuffer,
    destroy_buffer: ffi::vaDestroyBuffer,
    begin_picture: ffi::vaBeginPicture,
    render_picture: ffi::vaRenderPicture,
    end_picture: ffi::vaEndPicture,
    sync_surface: ffi::vaSyncSurface,
    create_image: ffi::vaCreateImage,
    destroy_image: ffi::vaDestroyImage,
    get_image: ffi::vaGetImage,
    put_image: ffi::vaPutImage,
    map_buffer: ffi::vaMapBuffer,
    unmap_buffer: ffi::vaUnmapBuffer,
    get_display_drm: ffi::vaGetDisplayDRM,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn api() -> Result<&'static Api, String> {
    API.get_or_init(load).as_ref().map_err(Clone::clone)
}

fn load() -> Result<Api, String> {
    // SAFETY: loading libva runs its library initialisers, which only set up libva's own state;
    // it is the system's VA-API runtime, loaded the way every VA-API client loads it.
    let va = unsafe { Library::new("libva.so.2") }.map_err(|e| format!("libva.so.2: {e}"))?;
    // SAFETY: as above, for libva's DRM display library.
    let drm = unsafe { Library::new("libva-drm.so.2") }.map_err(|e| format!("libva-drm.so.2: {e}"))?;
    macro_rules! sym {
        ($lib:expr, $name:ident) => {{
            // SAFETY: `ffi::$name` is the C signature of the libva function of that name,
            // transcribed from va.h and checked against it (abi_tests.rs). The pointer is copied
            // out; the library it points into is kept loaded in `Api` for the life of the process.
            let s = unsafe { $lib.get::<ffi::$name>(concat!(stringify!($name), "\0").as_bytes()) };
            *s.map_err(|e| format!("{}: {e}", stringify!($name)))?
        }};
    }
    Ok(Api {
        initialize: sym!(va, vaInitialize),
        terminate: sym!(va, vaTerminate),
        error_str: sym!(va, vaErrorStr),
        vendor_string: sym!(va, vaQueryVendorString),
        set_info_callback: sym!(va, vaSetInfoCallback),
        set_error_callback: sym!(va, vaSetErrorCallback),
        get_config_attributes: sym!(va, vaGetConfigAttributes),
        query_config_entrypoints: sym!(va, vaQueryConfigEntrypoints),
        max_num_entrypoints: sym!(va, vaMaxNumEntrypoints),
        create_config: sym!(va, vaCreateConfig),
        destroy_config: sym!(va, vaDestroyConfig),
        create_surfaces: sym!(va, vaCreateSurfaces),
        destroy_surfaces: sym!(va, vaDestroySurfaces),
        create_context: sym!(va, vaCreateContext),
        destroy_context: sym!(va, vaDestroyContext),
        create_buffer: sym!(va, vaCreateBuffer),
        destroy_buffer: sym!(va, vaDestroyBuffer),
        begin_picture: sym!(va, vaBeginPicture),
        render_picture: sym!(va, vaRenderPicture),
        end_picture: sym!(va, vaEndPicture),
        sync_surface: sym!(va, vaSyncSurface),
        create_image: sym!(va, vaCreateImage),
        destroy_image: sym!(va, vaDestroyImage),
        get_image: sym!(va, vaGetImage),
        put_image: sym!(va, vaPutImage),
        map_buffer: sym!(va, vaMapBuffer),
        unmap_buffer: sym!(va, vaUnmapBuffer),
        get_display_drm: sym!(drm, vaGetDisplayDRM),
        _va: va,
        _drm: drm,
    })
}

/// libva's error messages, into our log (instead of stderr).
extern "C" fn on_error(_user: *mut c_void, message: *const c_char) {
    let _ = std::panic::catch_unwind(|| {
        if message.is_null() {
            return;
        }
        // SAFETY: libva passes a NUL-terminated message that is valid for the duration of the call.
        let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
        log::warn!("libva: {}", text.trim_end());
    });
}

/// An initialised VA display on a DRM render node.
pub struct Display {
    api: &'static Api,
    dpy: ffi::VADisplay,
    vendor: String,
    /// The path of the render node (`/dev/dri/renderD128`); empty for a display not opened by
    /// [`Display::open`].
    node: String,
    /// The render node; open for as long as the display uses it.
    _device: File,
}

// SAFETY: a VA display is not tied to the thread that opened it.
unsafe impl Send for Display {}
// SAFETY: libva's functions are thread-safe and so must its drivers' be (va.h, "Multithreading
// Guide"): one display may be used from several threads at once, as long as each VA object
// (context, surfaces, buffers, images) is used by one thread at a time. Every `Session` on a
// shared display has its own configuration, context, surfaces and image, used only through that
// session (`&mut` or `&` of one owner); the display itself is only read (`api`, `dpy`, `vendor`).
unsafe impl Sync for Display {}

/// The display every [`Session`] decodes on. Opening a display takes a few milliseconds with
/// Intel's and Mesa's drivers but 0.2-0.3 s with NVIDIA's (a CUDA context each, about 100 MB of
/// video memory), and terminating one 60-70 ms, on the thread that creates or drops the decoder: a
/// frame worker at every clip on the timeline, the UI thread when media is removed. So one display
/// is opened (by [`probe`] at startup) and kept for the life of the process, like the libraries,
/// and sessions only make and destroy their own configuration, context and surfaces.
static SHARED: Mutex<Option<Arc<Display>>> = Mutex::new(None);
/// Displays opened so far (diagnostics and tests).
static OPENED: AtomicUsize = AtomicUsize::new(0);

/// The number of VA displays this process has opened (one, unless the shared one stopped working).
pub fn displays_opened() -> usize {
    OPENED.load(Ordering::Relaxed)
}

/// The shared display, opened on first use.
fn shared() -> Result<Arc<Display>, String> {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(d) = shared.as_ref() {
        return Ok(d.clone());
    }
    let d = Arc::new(Display::open()?);
    *shared = Some(d.clone());
    Ok(d)
}

/// Share `new` from now on instead of `old` (if `old` is still the shared one). Sessions on `old`
/// keep it until they end.
fn replace_shared(old: &Arc<Display>, new: Arc<Display>) {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    if shared.as_ref().is_none_or(|d| Arc::ptr_eq(d, old)) {
        *shared = Some(new);
    }
}

impl Display {
    /// The first DRM render node with a working VA-API driver.
    pub fn open() -> Result<Self, String> {
        let api = api()?;
        let mut why = "no DRM render node (/dev/dri/renderD*)".to_string();
        for n in 128..144 {
            let path = format!("/dev/dri/renderD{n}");
            let Ok(file) = OpenOptions::new().read(true).write(true).open(&path) else { continue };
            match Self::init(api, file) {
                Ok(mut d) => {
                    d.node = path;
                    return Ok(d);
                }
                Err(e) => why = format!("{path}: {e}"),
            }
        }
        Err(why)
    }

    fn init(api: &'static Api, device: File) -> Result<Self, String> {
        // SAFETY: the descriptor is an open render node, kept open by `device` (moved into the
        // returned display) for as long as the display exists.
        let dpy = unsafe { (api.get_display_drm)(device.as_raw_fd()) };
        if dpy.is_null() {
            return Err("vaGetDisplayDRM failed".into());
        }
        // From here on `Drop` terminates the display.
        let mut d = Self { api, dpy, vendor: String::new(), node: String::new(), _device: device };
        // SAFETY: `dpy` is a display from vaGetDisplayDRM; a null info callback turns libva's info
        // messages off, and `on_error` matches `VAMessageCallback` and never unwinds.
        unsafe {
            (api.set_info_callback)(dpy, None, std::ptr::null_mut());
            (api.set_error_callback)(dpy, Some(on_error), std::ptr::null_mut());
        }
        let (mut major, mut minor): (c_int, c_int) = (0, 0);
        // SAFETY: `dpy` is valid; the version outputs point to live locals.
        let st = unsafe { (api.initialize)(dpy, &mut major, &mut minor) };
        d.check(st, "vaInitialize")?;
        OPENED.fetch_add(1, Ordering::Relaxed);
        // SAFETY: `dpy` is an initialised display; the vendor string is NUL-terminated and owned by
        // the driver for the life of the display (copied out here).
        let vendor = unsafe { (api.vendor_string)(dpy) };
        if !vendor.is_null() {
            // SAFETY: non-null, NUL-terminated (see above).
            d.vendor = unsafe { CStr::from_ptr(vendor) }.to_string_lossy().into_owned();
        }
        Ok(d)
    }

    /// The driver's description ("Intel iHD driver …").
    pub fn vendor(&self) -> &str {
        &self.vendor
    }

    /// What the driver encodes for `profile` (ADR 0004 phase 3): the encode entry point, rate
    /// control, packed headers and limits, or why it cannot.
    pub fn encode_caps(&self, profile: ffi::VAProfile) -> Result<EncodeCaps, String> {
        // SAFETY: `dpy` is an initialised display.
        let max = unsafe { (self.api.max_num_entrypoints)(self.dpy) };
        let max = usize::try_from(max).ok().filter(|n| (1..=64).contains(n)).ok_or_else(|| format!("vaMaxNumEntrypoints: {max}"))?;
        let mut entrypoints = vec![0 as ffi::VAEntrypoint; max];
        let mut n: c_int = 0;
        // SAFETY: `entrypoints` has room for the `max` entry points libva may write, `n` is a live local.
        let st = unsafe { (self.api.query_config_entrypoints)(self.dpy, profile, entrypoints.as_mut_ptr(), &mut n) };
        if st == ffi::VA_STATUS_ERROR_UNSUPPORTED_PROFILE {
            return Err("the driver does not know this profile".into());
        }
        self.check(st, "vaQueryConfigEntrypoints")?;
        entrypoints.truncate(usize::try_from(n).unwrap_or(0).min(max));
        EncodeCaps::from_driver(&entrypoints, |entry| {
            let mut attribs: Vec<VAConfigAttrib> = encode_caps::ASKED.iter().map(|&type_| VAConfigAttrib { type_, value: 0 }).collect();
            let count = c_int::try_from(attribs.len()).unwrap_or(0);
            // SAFETY: `attribs` holds `count` initialised attributes that libva fills in.
            let st = unsafe { (self.api.get_config_attributes)(self.dpy, profile, entry, attribs.as_mut_ptr(), count) };
            self.check(st, "vaGetConfigAttributes")?;
            Ok(attribs)
        })
    }

    /// Whether the driver decodes `profile` (a VLD entry point exists for it), or why it cannot.
    /// `Ok(false)` is a driver that does not know the profile (VVC-TEST-013, a plan VVC-05 probe).
    pub fn decodes(&self, profile: ffi::VAProfile) -> Result<bool, String> {
        // SAFETY: `dpy` is an initialised display.
        let max = unsafe { (self.api.max_num_entrypoints)(self.dpy) };
        let max = usize::try_from(max).ok().filter(|n| (1..=64).contains(n)).ok_or_else(|| format!("vaMaxNumEntrypoints: {max}"))?;
        let mut entrypoints = vec![0 as ffi::VAEntrypoint; max];
        let mut n: c_int = 0;
        // SAFETY: `entrypoints` has room for the `max` entry points libva may write, `n` is a live local.
        let st = unsafe { (self.api.query_config_entrypoints)(self.dpy, profile, entrypoints.as_mut_ptr(), &mut n) };
        if st == ffi::VA_STATUS_ERROR_UNSUPPORTED_PROFILE {
            return Ok(false);
        }
        self.check(st, "vaQueryConfigEntrypoints")?;
        entrypoints.truncate(usize::try_from(n).unwrap_or(0).min(max));
        Ok(has_vld(&entrypoints))
    }

    fn check(&self, st: ffi::VAStatus, what: &str) -> Result<(), String> {
        if st == ffi::VA_STATUS_SUCCESS {
            return Ok(());
        }
        // SAFETY: vaErrorStr takes any status and returns a static NUL-terminated string.
        let text = unsafe { (self.api.error_str)(st) };
        let text = if text.is_null() {
            String::new()
        } else {
            // SAFETY: non-null static NUL-terminated string (see above).
            unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
        };
        Err(format!("{what}: {text} ({st:#x})"))
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        // SAFETY: `dpy` came from vaGetDisplayDRM and is terminated exactly once, here, after
        // every session object made on it was destroyed (`Session` drops its objects first).
        unsafe { (self.api.terminate)(self.dpy) };
    }
}

/// One stream's decoder: a VLD configuration of a profile, its surfaces and context, and the image
/// pictures are read back through.
pub struct Session {
    /// The shared display (see [`SHARED`]), or the one that replaced it.
    display: Arc<Display>,
    config: ffi::VAConfigID,
    context: ffi::VAContextID,
    surfaces: Vec<VASurfaceID>,
    image: Option<VAImage>,
    /// Coded size of the surfaces (luma samples).
    size: (u32, u32),
    geometry: Geometry,
}

/// The surface and image formats of 8-bit (NV12) or 10-bit (P010) 4:2:0 pictures:
/// (render-target format, image fourcc, bits per pixel of the image).
fn formats(bits: u32) -> Result<(c_uint, u32, u32), String> {
    match bits {
        8 => Ok((ffi::VA_RT_FORMAT_YUV420, ffi::VA_FOURCC_NV12, 12)),
        10 => Ok((ffi::VA_RT_FORMAT_YUV420_10, ffi::VA_FOURCC_P010, 24)),
        _ => Err(format!("{bits}-bit pictures are not decoded through VA-API")),
    }
}

impl Session {
    /// A decoder for the first of `profiles` the driver decodes (VLD, 4:2:0 of `geometry.bits`:
    /// 8 or 10), with `count` surfaces of `size` (coded luma samples); pictures read back are cut
    /// to `geometry`.
    pub fn new(profiles: &[ffi::VAProfile], size: (u32, u32), count: usize, geometry: Geometry) -> Result<Self, String> {
        let display = shared()?;
        match Self::on(display.clone(), profiles, size, count, geometry) {
            Ok(s) => Ok(s),
            Err(first) => {
                // The shared display may have stopped working (a GPU reset): try a new one, and
                // share that one from now on if it works. (A stream the driver does not take
                // fails on both and costs the one extra display opening.)
                let fresh = Arc::new(Display::open().map_err(|e| format!("{first}; a new display: {e}"))?);
                let s = Self::on(fresh.clone(), profiles, size, count, geometry).map_err(|_| first)?;
                replace_shared(&display, fresh);
                Ok(s)
            }
        }
    }

    fn on(display: Arc<Display>, profiles: &[ffi::VAProfile], size: (u32, u32), count: usize, geometry: Geometry) -> Result<Self, String> {
        let (rt_format, _, _) = formats(geometry.bits)?;
        let api = display.api;
        let dpy = display.dpy;
        let mut config = None;
        let mut why = "no VA-API profile for the stream".to_string();
        for &profile in profiles {
            let mut attr = VAConfigAttrib { type_: ffi::VAConfigAttribRTFormat, value: 0 };
            // SAFETY: `dpy` is initialised; `attr` is one live attribute (count 1).
            let st = unsafe { (api.get_config_attributes)(dpy, profile, ffi::VAEntrypointVLD, &mut attr, 1) };
            if let Err(e) = display.check(st, "vaGetConfigAttributes") {
                why = e;
                continue;
            }
            if attr.value & rt_format == 0 {
                why = format!("profile {profile} does not decode to {}-bit 4:2:0", geometry.bits);
                continue;
            }
            attr.value = rt_format;
            let mut id = ffi::VA_INVALID_ID;
            // SAFETY: as above; `id` is a live output.
            let st = unsafe { (api.create_config)(dpy, profile, ffi::VAEntrypointVLD, &mut attr, 1, &mut id) };
            match display.check(st, "vaCreateConfig") {
                Ok(()) => {
                    config = Some(id);
                    break;
                }
                Err(e) => why = e,
            }
        }
        let config = config.ok_or(why)?;
        // From here on `Drop` releases what was made.
        let mut s = Self { display, config, context: ffi::VA_INVALID_ID, surfaces: Vec::new(), image: None, size, geometry };
        let count_c = c_uint::try_from(count).map_err(|_| "too many surfaces")?;
        let mut surfaces = vec![ffi::VA_INVALID_SURFACE; count];
        // SAFETY: `surfaces` has room for `count` ids; no attributes are passed (null, 0).
        let st = unsafe { (api.create_surfaces)(dpy, rt_format, size.0, size.1, surfaces.as_mut_ptr(), count_c, std::ptr::null_mut(), 0) };
        s.display.check(st, "vaCreateSurfaces")?;
        s.surfaces = surfaces;
        let (w, h) = (c_int::try_from(size.0).map_err(|_| "picture too wide")?, c_int::try_from(size.1).map_err(|_| "picture too tall")?);
        let n = c_int::try_from(count).map_err(|_| "too many surfaces")?;
        let mut context = ffi::VA_INVALID_ID;
        // SAFETY: `config` and the `count` surfaces were made on this display; `context` is a live output.
        let st = unsafe { (api.create_context)(dpy, s.config, w, h, ffi::VA_PROGRESSIVE, s.surfaces.as_mut_ptr(), n, &mut context) };
        s.display.check(st, "vaCreateContext")?;
        s.context = context;
        Ok(s)
    }

    pub fn vendor(&self) -> &str {
        self.display.vendor()
    }

    /// A buffer of `ty` holding a copy of `len` bytes at `data`.
    fn buffer(&self, ty: ffi::VABufferType, data: *const c_void, len: usize) -> Result<ffi::VABufferID, String> {
        let size = c_uint::try_from(len).map_err(|_| "buffer too large")?;
        let mut id = ffi::VA_INVALID_ID;
        // SAFETY: `data` points to `len` readable bytes (the callers pass a live value or slice);
        // libva copies them into the new buffer and never writes through the pointer.
        let st = unsafe { (self.display.api.create_buffer)(self.display.dpy, self.context, ty, size, 1, data.cast_mut(), &mut id) };
        self.display.check(st, "vaCreateBuffer")?;
        Ok(id)
    }

    fn value_buffer<T>(&self, ty: ffi::VABufferType, value: &T) -> Result<ffi::VABufferID, String> {
        self.buffer(ty, (value as *const T).cast(), std::mem::size_of::<T>())
    }

    fn render(&self, buffers: &mut [ffi::VABufferID]) -> Result<(), String> {
        let n = c_int::try_from(buffers.len()).map_err(|_| "too many buffers")?;
        // SAFETY: `buffers` are live buffer ids made on this context, `n` of them.
        let st = unsafe { (self.display.api.render_picture)(self.display.dpy, self.context, buffers.as_mut_ptr(), n) };
        self.display.check(st, "vaRenderPicture")
    }

    /// Decode one picture into `surface`: the picture parameters `pic`, the scaling matrices `iq`
    /// when given, and a parameter + data buffer per slice; the buffers made go into `buffers`.
    fn decode_into<P, Q, S>(
        &self,
        surface: VASurfaceID,
        buffers: &mut Vec<ffi::VABufferID>,
        pic: &P,
        iq: Option<&Q>,
        slices: &[(S, Vec<u8>)],
    ) -> Result<(), String> {
        buffers.push(self.value_buffer(ffi::VAPictureParameterBufferType, pic)?);
        if let Some(iq) = iq {
            buffers.push(self.value_buffer(ffi::VAIQMatrixBufferType, iq)?);
        }
        let head = buffers.len();
        for (params, data) in slices {
            buffers.push(self.value_buffer(ffi::VASliceParameterBufferType, params)?);
            buffers.push(self.buffer(ffi::VASliceDataBufferType, data.as_ptr().cast(), data.len())?);
        }
        let api = self.display.api;
        // SAFETY: `surface` is one of this context's render targets.
        let st = unsafe { (api.begin_picture)(self.display.dpy, self.context, surface) };
        self.display.check(st, "vaBeginPicture")?;
        let (picture, slice_buffers) = buffers.split_at_mut(head);
        let mut rendered = self.render(picture);
        for pair in slice_buffers.chunks_mut(2) {
            if rendered.is_err() {
                break;
            }
            rendered = self.render(pair);
        }
        // a begun picture is always ended, so the context stays usable
        // SAFETY: the picture was begun on this context above.
        let st = unsafe { (api.end_picture)(self.display.dpy, self.context) };
        rendered?;
        self.display.check(st, "vaEndPicture")
    }

    fn image(&mut self) -> Result<VAImage, String> {
        if let Some(image) = self.image {
            return Ok(image);
        }
        let (_, fourcc, bits_per_pixel) = formats(self.geometry.bits)?;
        let mut format = VAImageFormat { fourcc, byte_order: 1, bits_per_pixel, ..Default::default() };
        let mut image = VAImage { image_id: ffi::VA_INVALID_ID, buf: ffi::VA_INVALID_ID, ..Default::default() };
        let (w, h) = (c_int::try_from(self.size.0).map_err(|_| "picture too wide")?, c_int::try_from(self.size.1).map_err(|_| "picture too tall")?);
        // SAFETY: `format` and `image` are live; the driver fills `image` in.
        let st = unsafe { (self.display.api.create_image)(self.display.dpy, &mut format, w, h, &mut image) };
        self.display.check(st, "vaCreateImage")?;
        self.image = Some(image);
        Ok(image)
    }

    /// The picture in surface `index`, copied into the session's image once decoded.
    fn get_image(&mut self, index: usize) -> Result<VAImage, String> {
        let surface = *self.surfaces.get(index).ok_or("surface out of range")?;
        let image = self.image()?;
        let api = self.display.api;
        // SAFETY: `surface` is one of this session's surfaces.
        let st = unsafe { (api.sync_surface)(self.display.dpy, surface) };
        self.display.check(st, "vaSyncSurface")?;
        // SAFETY: the image and the surface were made on this display, with the same size.
        let st = unsafe { (api.get_image)(self.display.dpy, surface, 0, 0, self.size.0, self.size.1, image.image_id) };
        self.display.check(st, "vaGetImage")?;
        Ok(image)
    }

    /// Every sample of `image` set to mid-gray: 128 in NV12, 512 (0x8000 in the high bits of
    /// little-endian 16-bit words) in P010.
    fn write_gray(&self, image: &VAImage) -> Result<(), String> {
        let api = self.display.api;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        // SAFETY: `image.buf` is the data buffer of an image made on this display; `ptr` is a live output.
        let st = unsafe { (api.map_buffer)(self.display.dpy, image.buf, &mut ptr) };
        self.display.check(st, "vaMapBuffer")?;
        if !ptr.is_null() {
            // SAFETY: a mapped image buffer holds `data_size` writable bytes at `ptr` until it is
            // unmapped below; the slice does not outlive this block.
            let data = unsafe { std::slice::from_raw_parts_mut(ptr.cast::<u8>(), image.data_size as usize) };
            if self.geometry.bits > 8 {
                for w in data.as_chunks_mut::<2>().0 {
                    w.copy_from_slice(&0x8000u16.to_le_bytes());
                }
            } else {
                data.fill(128);
            }
        }
        // SAFETY: the buffer was mapped above.
        let st = unsafe { (api.unmap_buffer)(self.display.dpy, image.buf) };
        self.display.check(st, "vaUnmapBuffer")?;
        if ptr.is_null() { Err("vaMapBuffer returned no data".into()) } else { Ok(()) }
    }

    fn decode_picture<P, Q, S>(&mut self, target: usize, pic: &P, iq: Option<&Q>, slices: &[(S, Vec<u8>)]) -> Result<(), String> {
        let surface = *self.surfaces.get(target).ok_or("surface out of range")?;
        let mut buffers = Vec::with_capacity(2 + 2 * slices.len());
        let decoded = self.decode_into(surface, &mut buffers, pic, iq, slices);
        for id in buffers {
            // SAFETY: each id is a buffer made above on this display, destroyed once; vaEndPicture
            // has returned, so the driver no longer reads it.
            unsafe { (self.display.api.destroy_buffer)(self.display.dpy, id) };
        }
        decoded
    }

    fn read_image(&self, image: &VAImage) -> Result<VideoFrame, String> {
        let api = self.display.api;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        // SAFETY: `image.buf` is the data buffer of an image made on this display; `ptr` is a live output.
        let st = unsafe { (api.map_buffer)(self.display.dpy, image.buf, &mut ptr) };
        self.display.check(st, "vaMapBuffer")?;
        let result = if ptr.is_null() {
            Err("vaMapBuffer returned no data".to_string())
        } else {
            // SAFETY: a mapped image buffer holds `data_size` bytes at `ptr` until it is unmapped
            // below; the slice does not outlive this block.
            let data = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>().cast_const(), image.data_size as usize) };
            biplanar_view(image, data).and_then(|b| biplanar::to_frame(&b, &self.geometry))
        };
        // SAFETY: the buffer was mapped above; `data` is no longer used.
        let st = unsafe { (api.unmap_buffer)(self.display.dpy, image.buf) };
        let frame = result?;
        self.display.check(st, "vaUnmapBuffer")?;
        Ok(frame)
    }
}

/// The two planes of a mapped NV12 / P010 image.
fn biplanar_view<'a>(image: &VAImage, data: &'a [u8]) -> Result<Biplanar<'a>, String> {
    if !matches!(image.format.fourcc, ffi::VA_FOURCC_NV12 | ffi::VA_FOURCC_P010) || image.num_planes < 2 {
        return Err(format!("the read-back image is not NV12 / P010 (fourcc {:#x}, {} planes)", image.format.fourcc, image.num_planes));
    }
    let [p0, p1, _] = image.pitches;
    if p0 != p1 {
        return Err(format!("NV12 planes with different pitches ({p0}, {p1})"));
    }
    let luma = data.get(image.offsets[0] as usize..).ok_or("NV12 luma offset out of range")?;
    let chroma = data.get(image.offsets[1] as usize..).ok_or("NV12 chroma offset out of range")?;
    Ok(Biplanar { luma, chroma, stride: p0 as usize, rows: usize::from(image.height) })
}

impl Accel for Session {
    fn surfaces(&self) -> &[VASurfaceID] {
        &self.surfaces
    }

    fn decode_h264(
        &mut self,
        target: usize,
        pic: &ffi::VAPictureParameterBufferH264,
        iq: &ffi::VAIQMatrixBufferH264,
        slices: &[(ffi::VASliceParameterBufferH264, Vec<u8>)],
    ) -> Result<(), String> {
        self.decode_picture(target, pic, Some(iq), slices)
    }

    fn decode_hevc(
        &mut self,
        target: usize,
        pic: &ffi::VAPictureParameterBufferHEVC,
        iq: Option<&ffi::VAIQMatrixBufferHEVC>,
        slices: &[(ffi::VASliceParameterBufferHEVC, Vec<u8>)],
    ) -> Result<(), String> {
        self.decode_picture(target, pic, iq, slices)
    }

    fn read(&mut self, index: usize) -> Result<VideoFrame, String> {
        let image = self.get_image(index)?;
        self.read_image(&image)
    }

    fn fill(&mut self, index: usize, from: Option<usize>) -> Result<(), String> {
        let surface = *self.surfaces.get(index).ok_or("surface out of range")?;
        let image = match from {
            Some(from) => self.get_image(from)?,
            None => {
                let image = self.image()?;
                self.write_gray(&image)?;
                image
            }
        };
        let (w, h) = self.size;
        // SAFETY: the image and the surface were made on this display, with the same size.
        let st = unsafe { (self.display.api.put_image)(self.display.dpy, surface, image.image_id, 0, 0, w, h, 0, 0, w, h) };
        self.display.check(st, "vaPutImage")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let (api, dpy) = (self.display.api, self.display.dpy);
        // SAFETY: each object below was made on this display and is destroyed once, by this
        // session only; the display itself is terminated when its last user lets it go (the
        // shared one never is).
        unsafe {
            if let Some(image) = self.image.take() {
                (api.destroy_image)(dpy, image.image_id);
            }
            if self.context != ffi::VA_INVALID_ID {
                (api.destroy_context)(dpy, self.context);
            }
            if !self.surfaces.is_empty() {
                let n = c_int::try_from(self.surfaces.len()).unwrap_or(0);
                (api.destroy_surfaces)(dpy, self.surfaces.as_mut_ptr(), n);
            }
            if self.config != ffi::VA_INVALID_ID {
                (api.destroy_config)(dpy, self.config);
            }
        }
    }
}

/// Whether this system has a working VA-API driver on a DRM render node (checked once), with the
/// driver's description, or why not.
pub fn probe() -> &'static Result<String, String> {
    static PROBE: OnceLock<Result<String, String>> = OnceLock::new();
    // the display opened to answer is the one sessions share
    PROBE.get_or_init(|| shared().map(|d| d.vendor().to_string()))
}

/// What the shared display's driver encodes for `profile` (a `VAProfile*` constant), or why it
/// cannot; opens the display on first use like [`probe`].
pub fn encode_capabilities(profile: ffi::VAProfile) -> Result<EncodeCaps, String> {
    shared()?.encode_caps(profile)
}

/// Whether one of a profile's entry points is the decoder's (VLD).
fn has_vld(entrypoints: &[ffi::VAEntrypoint]) -> bool {
    entrypoints.contains(&ffi::VAEntrypointVLD)
}

/// What the shared display's driver decodes and encodes, and which render node it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Support {
    pub node: String,
    pub vendor: String,
    /// Codec name and whether the driver has a decode (VLD) entry point for it.
    pub decode: Vec<(&'static str, bool)>,
    /// Codec name and whether CFA4 can encode it here ([`EncodeCaps`] accepted).
    pub encode: Vec<(&'static str, bool)>,
}

/// See [`Support`]; opens the display on first use like [`probe`].
pub fn support() -> Result<Support, String> {
    let d = shared()?;
    let mut decode = Vec::new();
    for (name, profile) in
        [("h264", ffi::VAProfileH264High), ("hevc", ffi::VAProfileHEVCMain), ("hevc-10bit", ffi::VAProfileHEVCMain10), ("vvc-10bit", ffi::VAProfileVVCMain10)]
    {
        decode.push((name, d.decodes(profile)?));
    }
    let encode = [("h264", ffi::VAProfileH264High), ("hevc", ffi::VAProfileHEVCMain), ("hevc-10bit", ffi::VAProfileHEVCMain10)]
        .into_iter()
        .map(|(name, profile)| (name, d.encode_caps(profile).is_ok()))
        .collect();
    Ok(Support { node: d.node.clone(), vendor: d.vendor().to_string(), decode, encode })
}

/// What the shared display's driver says about decoding H.266/VVC Main 10 in hardware (plan
/// VVC-05, VVC-TEST-013 and 014). A report only: no CFA4 path decodes VVC on a GPU yet, so the
/// router keeps VVdeC and FFmpeg; an answer of `Ok(true)` is the cue to add a VA-API row after a
/// runtime test on that device. `Ok(false)` is NOT SUPPORTED (an NVIDIA or Battlemage machine); `Err`
/// is no working VA-API driver at all. Opens the display on first use like [`probe`].
pub fn vvc_hardware_decode() -> Result<bool, String> {
    shared()?.decodes(ffi::VAProfileVVCMain10)
}

/// `VAEncMiscParameterBuffer` with the parameter structure that follows it in the buffer.
#[repr(C)]
struct MiscBuffer<T> {
    head: ffi::VAEncMiscParameterBuffer,
    body: T,
}

/// An H.264 encoder: an encode configuration of a profile, an input surface, two reconstruction
/// surfaces, a context and the coded buffer (CFA4-ACCEL-G5-REMAINING-001 R2.3). The host side
/// (headers, pictures, rate control) is `encode::H264Encoder`; this only moves the pictures and
/// the buffers.
pub struct EncodeSession {
    display: Arc<Display>,
    config: ffi::VAConfigID,
    context: ffi::VAContextID,
    /// The input surface, then the two reconstruction surfaces.
    surfaces: [VASurfaceID; 3],
    coded: ffi::VABufferID,
    coded_capacity: usize,
    image: Option<VAImage>,
    /// Coded (macroblock aligned) size of the surfaces.
    size: (u32, u32),
}

impl EncodeSession {
    /// An encoder of `profile` for pictures of `size` (macroblock aligned luma samples) on the
    /// shared display, with the entry point the driver has for it; `cbr` asks for constant bit
    /// rate, otherwise variable. `Err` says why the driver does not do it.
    pub fn new(profile: ffi::VAProfile, size: (u32, u32), cbr: bool) -> Result<Self, String> {
        let display = shared()?;
        let caps = display.encode_caps(profile)?;
        super::encode::check_caps(&caps, size, cbr)?;
        let (api, dpy) = (display.api, display.dpy);
        let mut attribs = [
            VAConfigAttrib { type_: ffi::VAConfigAttribRTFormat, value: ffi::VA_RT_FORMAT_YUV420 },
            VAConfigAttrib { type_: ffi::VAConfigAttribRateControl, value: if cbr { ffi::VA_RC_CBR } else { ffi::VA_RC_VBR } },
            VAConfigAttrib { type_: ffi::VAConfigAttribEncPackedHeaders, value: encode_caps::PACKED_HEADERS },
        ];
        let count = c_int::try_from(attribs.len()).map_err(|_| "attributes")?;
        let mut config = ffi::VA_INVALID_ID;
        // SAFETY: `attribs` holds `count` initialised attributes; `config` is a live output.
        let st = unsafe { (api.create_config)(dpy, profile, caps.entrypoint, attribs.as_mut_ptr(), count, &mut config) };
        display.check(st, "vaCreateConfig")?;
        // from here on `Drop` releases what was made
        let mut s = Self {
            display,
            config,
            context: ffi::VA_INVALID_ID,
            surfaces: [ffi::VA_INVALID_SURFACE; 3],
            coded: ffi::VA_INVALID_ID,
            coded_capacity: 0,
            image: None,
            size,
        };
        let mut surfaces = [ffi::VA_INVALID_SURFACE; 3];
        // SAFETY: `surfaces` has room for 3 ids; no attributes are passed (null, 0).
        let st = unsafe { (api.create_surfaces)(dpy, ffi::VA_RT_FORMAT_YUV420, size.0, size.1, surfaces.as_mut_ptr(), 3, std::ptr::null_mut(), 0) };
        s.display.check(st, "vaCreateSurfaces")?;
        s.surfaces = surfaces;
        let (w, h) = (c_int::try_from(size.0).map_err(|_| "picture too wide")?, c_int::try_from(size.1).map_err(|_| "picture too tall")?);
        let mut context = ffi::VA_INVALID_ID;
        // SAFETY: `config` and the 3 surfaces were made on this display; `context` is a live output.
        let st = unsafe { (api.create_context)(dpy, s.config, w, h, ffi::VA_PROGRESSIVE, s.surfaces.as_mut_ptr(), 3, &mut context) };
        s.display.check(st, "vaCreateContext")?;
        s.context = context;
        let capacity = super::encode::coded_buffer_size(size.0, size.1);
        let mut coded = ffi::VA_INVALID_ID;
        // SAFETY: a coded buffer takes no initial data (null); `coded` is a live output.
        let st = unsafe {
            (api.create_buffer)(
                dpy,
                s.context,
                ffi::VAEncCodedBufferType,
                c_uint::try_from(capacity).map_err(|_| "coded buffer")?,
                1,
                std::ptr::null_mut(),
                &mut coded,
            )
        };
        s.display.check(st, "vaCreateBuffer (coded)")?;
        s.coded = coded;
        s.coded_capacity = capacity;
        Ok(s)
    }

    pub fn vendor(&self) -> &str {
        self.display.vendor()
    }

    fn buffer(&self, ty: ffi::VABufferType, data: *const c_void, len: usize) -> Result<ffi::VABufferID, String> {
        let size = c_uint::try_from(len).map_err(|_| "buffer too large")?;
        let mut id = ffi::VA_INVALID_ID;
        // SAFETY: `data` points to `len` readable bytes (the callers pass a live value or slice);
        // libva copies them into the new buffer and never writes through the pointer.
        let st = unsafe { (self.display.api.create_buffer)(self.display.dpy, self.context, ty, size, 1, data.cast_mut(), &mut id) };
        self.display.check(st, "vaCreateBuffer")?;
        Ok(id)
    }

    fn value_buffer<T>(&self, ty: ffi::VABufferType, value: &T) -> Result<ffi::VABufferID, String> {
        self.buffer(ty, (value as *const T).cast(), std::mem::size_of::<T>())
    }

    fn render(&self, buffers: &mut [ffi::VABufferID]) -> Result<(), String> {
        let n = c_int::try_from(buffers.len()).map_err(|_| "too many buffers")?;
        // SAFETY: `buffers` are live buffer ids made on this context, `n` of them.
        let st = unsafe { (self.display.api.render_picture)(self.display.dpy, self.context, buffers.as_mut_ptr(), n) };
        self.display.check(st, "vaRenderPicture")
    }

    fn image(&mut self) -> Result<VAImage, String> {
        if let Some(image) = self.image {
            return Ok(image);
        }
        let mut format = VAImageFormat { fourcc: ffi::VA_FOURCC_NV12, byte_order: 1, bits_per_pixel: 12, ..Default::default() };
        let mut image = VAImage { image_id: ffi::VA_INVALID_ID, buf: ffi::VA_INVALID_ID, ..Default::default() };
        let (w, h) = (c_int::try_from(self.size.0).map_err(|_| "picture too wide")?, c_int::try_from(self.size.1).map_err(|_| "picture too tall")?);
        // SAFETY: `format` and `image` are live; the driver fills `image` in.
        let st = unsafe { (self.display.api.create_image)(self.display.dpy, &mut format, w, h, &mut image) };
        self.display.check(st, "vaCreateImage")?;
        self.image = Some(image);
        Ok(image)
    }

    /// The planes into the input surface as NV12.
    fn upload(&mut self, planes: &super::encode::Planes<'_>) -> Result<(), String> {
        if (planes.width, planes.height) != self.size {
            return Err(format!("a {}x{} picture for a {}x{} encoder", planes.width, planes.height, self.size.0, self.size.1));
        }
        let image = self.image()?;
        if image.format.fourcc != ffi::VA_FOURCC_NV12 || image.num_planes < 2 {
            return Err(format!("the driver's image is not NV12 (fourcc {:#x}, {} planes)", image.format.fourcc, image.num_planes));
        }
        let api = self.display.api;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        // SAFETY: `image.buf` is the data buffer of an image made on this display; `ptr` is a live output.
        let st = unsafe { (api.map_buffer)(self.display.dpy, image.buf, &mut ptr) };
        self.display.check(st, "vaMapBuffer")?;
        let filled = if ptr.is_null() {
            Err("vaMapBuffer returned no data".to_string())
        } else {
            // SAFETY: a mapped image buffer holds `data_size` writable bytes at `ptr` until it is
            // unmapped below; the slice does not outlive this block.
            let data = unsafe { std::slice::from_raw_parts_mut(ptr.cast::<u8>(), image.data_size as usize) };
            super::encode::fill_nv12(data, planes, image.pitches[0] as usize, image.offsets[0] as usize, image.pitches[1] as usize, image.offsets[1] as usize)
        };
        // SAFETY: the buffer was mapped above; `data` is no longer used.
        let st = unsafe { (api.unmap_buffer)(self.display.dpy, image.buf) };
        filled?;
        self.display.check(st, "vaUnmapBuffer")?;
        let (w, h) = self.size;
        // SAFETY: the image and the surface were made on this display, with the same size.
        let st = unsafe { (api.put_image)(self.display.dpy, self.surfaces[0], image.image_id, 0, 0, w, h, 0, 0, w, h) };
        self.display.check(st, "vaPutImage")
    }

    /// Make and render the buffers of one picture; the ids made go into `buffers`.
    fn issue<C: super::encode::VaCodec>(&self, buffers: &mut Vec<ffi::VABufferID>, job: &super::encode::Job<'_, C>, recon: usize) -> Result<(), String> {
        use super::encode::Misc;
        let mut pic = *job.pic;
        let recon_id = *self.surfaces.get(1 + recon).ok_or("reconstruction surface out of range")?;
        C::target(&mut pic, self.coded, recon_id);
        let api = self.display.api;
        // SAFETY: the input surface is one of this context's render targets.
        let st = unsafe { (api.begin_picture)(self.display.dpy, self.context, self.surfaces[0]) };
        self.display.check(st, "vaBeginPicture")?;
        let mut result = Ok(());
        let mut step = |buffers: &mut Vec<ffi::VABufferID>, made: Result<Vec<ffi::VABufferID>, String>| {
            if result.is_err() {
                return;
            }
            result = made.and_then(|mut ids| {
                buffers.extend_from_slice(&ids);
                self.render(&mut ids)
            });
        };
        step(buffers, self.value_buffer(ffi::VAEncSequenceParameterBufferType, job.seq).map(|b| vec![b]));
        for m in job.misc {
            let made = match m {
                Misc::RateControl(v) => self.value_buffer(
                    ffi::VAEncMiscParameterBufferType,
                    &MiscBuffer { head: ffi::VAEncMiscParameterBuffer { type_: ffi::VAEncMiscParameterTypeRateControl }, body: *v },
                ),
                Misc::FrameRate(v) => self.value_buffer(
                    ffi::VAEncMiscParameterBufferType,
                    &MiscBuffer { head: ffi::VAEncMiscParameterBuffer { type_: ffi::VAEncMiscParameterTypeFrameRate }, body: *v },
                ),
                Misc::Hrd(v) => self.value_buffer(
                    ffi::VAEncMiscParameterBufferType,
                    &MiscBuffer { head: ffi::VAEncMiscParameterBuffer { type_: ffi::VAEncMiscParameterTypeHRD }, body: *v },
                ),
            };
            step(buffers, made.map(|b| vec![b]));
        }
        // the packed headers go in front of what they belong to: sequence, picture, slice
        let packed_pair = |p: &super::encode::Packed| -> Result<Vec<ffi::VABufferID>, String> {
            let head = ffi::VAEncPackedHeaderParameterBuffer {
                type_: p.ty,
                bit_length: p.bit_length,
                has_emulation_bytes: u8::from(p.emulation),
                va_reserved: [0; ffi::VA_PADDING_LOW],
            };
            let a = self.value_buffer(ffi::VAEncPackedHeaderParameterBufferType, &head)?;
            let b = self.buffer(ffi::VAEncPackedHeaderDataBufferType, p.data.as_ptr().cast(), p.data.len());
            match b {
                Ok(b) => Ok(vec![a, b]),
                Err(e) => {
                    // SAFETY: `a` was made above on this display and is destroyed once.
                    unsafe { (api.destroy_buffer)(self.display.dpy, a) };
                    Err(e)
                }
            }
        };
        for ty in [ffi::VAEncPackedHeaderSequence, ffi::VAEncPackedHeaderPicture] {
            for p in job.packed.iter().filter(|p| p.ty == ty) {
                step(buffers, packed_pair(p));
            }
            if ty == ffi::VAEncPackedHeaderSequence {
                step(buffers, self.value_buffer(ffi::VAEncPictureParameterBufferType, &pic).map(|b| vec![b]));
            }
        }
        for p in job.packed.iter().filter(|p| p.ty == ffi::VAEncPackedHeaderSlice) {
            step(buffers, packed_pair(p));
        }
        step(buffers, self.value_buffer(ffi::VAEncSliceParameterBufferType, job.slice).map(|b| vec![b]));
        // a begun picture is always ended, so the context stays usable
        // SAFETY: the picture was begun on this context above.
        let st = unsafe { (api.end_picture)(self.display.dpy, self.context) };
        result?;
        self.display.check(st, "vaEndPicture")
    }

    /// The bytes of the coded buffer once the picture is done.
    fn read_coded(&self) -> Result<Vec<u8>, String> {
        let api = self.display.api;
        // SAFETY: the input surface is this session's.
        let st = unsafe { (api.sync_surface)(self.display.dpy, self.surfaces[0]) };
        self.display.check(st, "vaSyncSurface")?;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        // SAFETY: `self.coded` is a coded buffer made on this display; `ptr` is a live output.
        let st = unsafe { (api.map_buffer)(self.display.dpy, self.coded, &mut ptr) };
        self.display.check(st, "vaMapBuffer (coded)")?;
        let mut out = Vec::new();
        let result = (|| {
            let mut segment = ptr.cast::<ffi::VACodedBufferSegment>().cast_const();
            // a driver's list is one segment, a few at most
            for _ in 0..16 {
                if segment.is_null() {
                    return Ok(());
                }
                // SAFETY: a mapped coded buffer is a list of `VACodedBufferSegment`, valid until it
                // is unmapped; each `next` is null or the next element.
                let seg = unsafe { *segment };
                if seg.status
                    & (ffi::VA_CODED_BUF_STATUS_SLICE_OVERFLOW_MASK | ffi::VA_CODED_BUF_STATUS_FRAME_SIZE_OVERFLOW | ffi::VA_CODED_BUF_STATUS_BAD_BITSTREAM)
                    != 0
                {
                    return Err(format!("the driver flagged the coded picture (status {:#x})", seg.status));
                }
                let len = seg.size as usize;
                if len > self.coded_capacity || out.len().saturating_add(len) > self.coded_capacity {
                    return Err(format!("the coded picture ({} bytes) is larger than its buffer ({})", out.len().saturating_add(len), self.coded_capacity));
                }
                if len > 0 {
                    if seg.buf.is_null() {
                        return Err("a coded segment without data".into());
                    }
                    // SAFETY: the segment's `buf` holds `size` readable bytes while the buffer is mapped.
                    out.extend_from_slice(unsafe { std::slice::from_raw_parts(seg.buf.cast::<u8>().cast_const(), len) });
                }
                segment = seg.next.cast::<ffi::VACodedBufferSegment>().cast_const();
            }
            Err("the driver's coded buffer list is too long".to_string())
        })();
        // SAFETY: the buffer was mapped above; no pointer into it is used after this.
        let st = unsafe { (api.unmap_buffer)(self.display.dpy, self.coded) };
        result?;
        self.display.check(st, "vaUnmapBuffer (coded)")?;
        Ok(out)
    }
}

impl<C: super::encode::VaCodec> super::encode::EncAccel<C> for EncodeSession {
    fn recon_ids(&self) -> [VASurfaceID; 2] {
        [self.surfaces[1], self.surfaces[2]]
    }

    fn encode(&mut self, planes: &super::encode::Planes<'_>, recon: usize, job: &super::encode::Job<'_, C>) -> Result<Vec<u8>, String> {
        self.upload(planes)?;
        let mut buffers = Vec::with_capacity(12);
        let issued = self.issue(&mut buffers, job, recon);
        for id in buffers {
            // SAFETY: each id is a buffer made above on this display, destroyed once; vaEndPicture
            // has returned, so the driver no longer reads it.
            unsafe { (self.display.api.destroy_buffer)(self.display.dpy, id) };
        }
        issued?;
        self.read_coded()
    }
}

impl Drop for EncodeSession {
    fn drop(&mut self) {
        let (api, dpy) = (self.display.api, self.display.dpy);
        // SAFETY: each object below was made on this display and is destroyed once, by this
        // session only (see `Session`).
        unsafe {
            if self.coded != ffi::VA_INVALID_ID {
                (api.destroy_buffer)(dpy, self.coded);
            }
            if let Some(image) = self.image.take() {
                (api.destroy_image)(dpy, image.image_id);
            }
            if self.context != ffi::VA_INVALID_ID {
                (api.destroy_context)(dpy, self.context);
            }
            if self.surfaces[0] != ffi::VA_INVALID_SURFACE {
                (api.destroy_surfaces)(dpy, self.surfaces.as_mut_ptr(), 3);
            }
            if self.config != ffi::VA_INVALID_ID {
                (api.destroy_config)(dpy, self.config);
            }
        }
    }
}

#[cfg(test)]
mod vvc_probe_tests {
    use super::*;

    #[test]
    fn only_a_vld_entry_point_means_decoding() {
        assert!(has_vld(&[ffi::VAEntrypointVLD]));
        assert!(has_vld(&[6, ffi::VAEntrypointVLD]));
        // an encode-only entry point (VAEntrypointEncSlice = 6) is no decoder
        assert!(!has_vld(&[6, 8]));
        assert!(!has_vld(&[]));
    }

    /// VVC-TEST-013/014 on whatever machine runs the tests: the question is answered without a
    /// panic, with or without a VA-API driver, and the shared display is not opened more than once.
    #[test]
    fn the_hardware_question_is_always_answered() {
        let first = vvc_hardware_decode();
        let second = vvc_hardware_decode();
        assert_eq!(first.is_ok(), second.is_ok());
        if let (Ok(a), Ok(b)) = (&first, &second) {
            assert_eq!(a, b);
        }
        assert!(displays_opened() <= 1);
    }
}
