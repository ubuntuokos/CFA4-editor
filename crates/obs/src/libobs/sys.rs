//! The only module of `cfa4-obs` with `unsafe` code: loading libobs (and the display library it
//! needs) at run time and calling it. Everything here is wrapped in safe functions taking and
//! returning Rust types; raw pointers stay inside the handle types of this module
//! (ADR 0001 addendum, 2026-11-07: `unsafe` in the binding module, `// SAFETY:` on every block,
//! safe `Result` API, no panic across the FFI boundary).
//!
//! This code runs only in the `cfa4-studio-host` process.

#![allow(unsafe_code)]

use super::ffi;
use crate::sources::{AudioFilter, AudioKind, AudioMix, CameraSpec, Device, FilterKind, MAX_FILTERS, ScreenSpec, ScreenTarget};
use crate::{Frame, PixelFormat, Result, StudioError};
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// The capture and filter modules the build installs (`scripts/dev/libobs-modules.cmake`).
pub const CAPTURE_MODULES: &[&str] = &["linux-v4l2", "linux-pulseaudio", "linux-pipewire", "obs-filters"];

/// Sample rate of the audio mix (S2).
pub const AUDIO_SAMPLE_RATE: u32 = 48_000;

fn unavailable(what: impl std::fmt::Display) -> StudioError {
    StudioError::Unavailable(what.to_string())
}

/// Copies one function pointer out of `lib`.
///
/// # Safety
/// `T` must be the exact C signature of the symbol `name` in `lib`.
unsafe fn symbol<T: Copy>(lib: &Library, name: &[u8]) -> Result<T> {
    // SAFETY: the caller guarantees `T` matches the symbol's C signature; the pointer is used
    // only while `lib` stays loaded (it is kept next to the pointers in the same struct).
    let s = unsafe { lib.get::<T>(name) }.map_err(|e| unavailable(format!("libobs symbol {} missing: {e}", String::from_utf8_lossy(name))))?;
    Ok(*s)
}

/// The libobs entry points the binding uses, with the library that holds them.
pub struct Api {
    get_version_string: ffi::FnGetVersionString,
    set_nix_platform: ffi::FnSetNixPlatform,
    set_nix_platform_display: ffi::FnSetNixPlatformDisplay,
    startup: ffi::FnStartup,
    shutdown: ffi::FnShutdown,
    add_data_path: ffi::FnAddDataPath,
    reset_video: ffi::FnResetVideo,
    reset_audio: ffi::FnResetAudio,
    open_module: ffi::FnOpenModule,
    init_module: ffi::FnInitModule,
    post_load_modules: ffi::FnPostLoadModules,
    enum_input_types: ffi::FnEnumInputTypes,
    /// `obs_scene_create_private`: CFA4's scenes are private. A public scene belongs to libobs's
    /// main canvas, which keeps it (and its sources) alive until `obs_shutdown`, so a replaced
    /// scene would never be freed.
    scene_create: ffi::FnSceneCreate,
    scene_get_source: ffi::FnSceneGetSource,
    scene_release: ffi::FnSceneRelease,
    set_output_source: ffi::FnSetOutputSource,
    add_raw_video_callback: ffi::FnAddRawVideoCallback,
    remove_raw_video_callback: ffi::FnRemoveRawVideoCallback,
    register_source: ffi::FnRegisterSource,
    source_create_private: ffi::FnSourceCreatePrivate,
    source_release: ffi::FnSourceRelease,
    source_set_volume: ffi::FnSourceSetVolume,
    source_set_muted: ffi::FnSourceSetMuted,
    source_set_sync_offset: ffi::FnSourceSetSyncOffset,
    source_output_video: ffi::FnSourceOutputVideo,
    source_set_async_unbuffered: ffi::FnSourceSetAsyncUnbuffered,
    scene_add: ffi::FnSceneAdd,
    sceneitem_set_pos: ffi::FnSceneitemSetVec2,
    sceneitem_set_scale: ffi::FnSceneitemSetVec2,
    sceneitem_set_rot: ffi::FnSceneitemSetRot,
    sceneitem_set_crop: ffi::FnSceneitemSetCrop,
    data_create: ffi::FnDataCreate,
    data_set_string: ffi::FnDataSetString,
    data_set_int: ffi::FnDataSetInt,
    data_set_double: ffi::FnDataSetDouble,
    source_filter_add: ffi::FnSourceFilter,
    source_filter_remove: ffi::FnSourceFilter,
    get_source_output_flags: ffi::FnGetSourceOutputFlags,
    source_update: ffi::FnSourceUpdate,
    data_set_bool: ffi::FnDataSetBool,
    data_get_string: ffi::FnDataGetString,
    source_get_settings: ffi::FnSourceGetSettings,
    source_get_width: ffi::FnSourceGetWidth,
    data_release: ffi::FnDataRelease,
    volmeter_create: ffi::FnVolmeterCreate,
    volmeter_destroy: ffi::FnVolmeterDestroy,
    volmeter_attach: ffi::FnVolmeterAttach,
    volmeter_detach: ffi::FnVolmeterDetach,
    volmeter_add_callback: ffi::FnVolmeterCallback,
    volmeter_remove_callback: ffi::FnVolmeterCallback,
    get_source_properties: ffi::FnGetSourceProperties,
    properties_destroy: ffi::FnPropertiesDestroy,
    properties_get: ffi::FnPropertiesGet,
    list_item_count: ffi::FnListItemCount,
    list_item_name: ffi::FnListItemText,
    list_item_string: ffi::FnListItemText,
    // last: dropped after nothing can call the pointers above any more
    _lib: Library,
}

// SAFETY: `Api` holds a loaded library and plain C function pointers; libobs's API functions may be
// called from any thread (libobs takes its own locks), and the host calls them from one thread.
unsafe impl Send for Api {}

impl Api {
    /// Loads libobs from `path`.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(unavailable(format!("{} not found (build it with scripts/dev/build-libobs-33.0.1.sh)", path.display())));
        }
        // SAFETY: loading libobs runs its ELF constructors, which only initialise libobs's own
        // static state; the path is the CFA4 libobs build, not an arbitrary library.
        let lib = unsafe { Library::new(path) }.map_err(|e| unavailable(format!("cannot load {}: {e}", path.display())))?;
        // SAFETY: for every symbol below, the requested type is the C signature transcribed in
        // `ffi` from the libobs 33.0.1 headers (checked by `ffi::abi_tests`).
        unsafe {
            Ok(Self {
                get_version_string: symbol(&lib, b"obs_get_version_string\0")?,
                set_nix_platform: symbol(&lib, b"obs_set_nix_platform\0")?,
                set_nix_platform_display: symbol(&lib, b"obs_set_nix_platform_display\0")?,
                startup: symbol(&lib, b"obs_startup\0")?,
                shutdown: symbol(&lib, b"obs_shutdown\0")?,
                add_data_path: symbol(&lib, b"obs_add_data_path\0")?,
                reset_video: symbol(&lib, b"obs_reset_video\0")?,
                reset_audio: symbol(&lib, b"obs_reset_audio\0")?,
                open_module: symbol(&lib, b"obs_open_module\0")?,
                init_module: symbol(&lib, b"obs_init_module\0")?,
                post_load_modules: symbol(&lib, b"obs_post_load_modules\0")?,
                enum_input_types: symbol(&lib, b"obs_enum_input_types\0")?,
                scene_create: symbol(&lib, b"obs_scene_create_private\0")?,
                scene_get_source: symbol(&lib, b"obs_scene_get_source\0")?,
                scene_release: symbol(&lib, b"obs_scene_release\0")?,
                set_output_source: symbol(&lib, b"obs_set_output_source\0")?,
                add_raw_video_callback: symbol(&lib, b"obs_add_raw_video_callback\0")?,
                remove_raw_video_callback: symbol(&lib, b"obs_remove_raw_video_callback\0")?,
                register_source: symbol(&lib, b"obs_register_source_s\0")?,
                source_create_private: symbol(&lib, b"obs_source_create_private\0")?,
                source_release: symbol(&lib, b"obs_source_release\0")?,
                source_set_volume: symbol(&lib, b"obs_source_set_volume\0")?,
                source_set_muted: symbol(&lib, b"obs_source_set_muted\0")?,
                source_set_sync_offset: symbol(&lib, b"obs_source_set_sync_offset\0")?,
                source_output_video: symbol(&lib, b"obs_source_output_video\0")?,
                source_set_async_unbuffered: symbol(&lib, b"obs_source_set_async_unbuffered\0")?,
                scene_add: symbol(&lib, b"obs_scene_add\0")?,
                sceneitem_set_pos: symbol(&lib, b"obs_sceneitem_set_pos\0")?,
                sceneitem_set_scale: symbol(&lib, b"obs_sceneitem_set_scale\0")?,
                sceneitem_set_rot: symbol(&lib, b"obs_sceneitem_set_rot\0")?,
                sceneitem_set_crop: symbol(&lib, b"obs_sceneitem_set_crop\0")?,
                data_create: symbol(&lib, b"obs_data_create\0")?,
                data_set_string: symbol(&lib, b"obs_data_set_string\0")?,
                data_set_int: symbol(&lib, b"obs_data_set_int\0")?,
                data_set_double: symbol(&lib, b"obs_data_set_double\0")?,
                source_filter_add: symbol(&lib, b"obs_source_filter_add\0")?,
                source_filter_remove: symbol(&lib, b"obs_source_filter_remove\0")?,
                get_source_output_flags: symbol(&lib, b"obs_get_source_output_flags\0")?,
                source_update: symbol(&lib, b"obs_source_update\0")?,
                data_set_bool: symbol(&lib, b"obs_data_set_bool\0")?,
                data_get_string: symbol(&lib, b"obs_data_get_string\0")?,
                source_get_settings: symbol(&lib, b"obs_source_get_settings\0")?,
                source_get_width: symbol(&lib, b"obs_source_get_width\0")?,
                data_release: symbol(&lib, b"obs_data_release\0")?,
                volmeter_create: symbol(&lib, b"obs_volmeter_create\0")?,
                volmeter_destroy: symbol(&lib, b"obs_volmeter_destroy\0")?,
                volmeter_attach: symbol(&lib, b"obs_volmeter_attach_source\0")?,
                volmeter_detach: symbol(&lib, b"obs_volmeter_detach_source\0")?,
                volmeter_add_callback: symbol(&lib, b"obs_volmeter_add_callback\0")?,
                volmeter_remove_callback: symbol(&lib, b"obs_volmeter_remove_callback\0")?,
                get_source_properties: symbol(&lib, b"obs_get_source_properties\0")?,
                properties_destroy: symbol(&lib, b"obs_properties_destroy\0")?,
                properties_get: symbol(&lib, b"obs_properties_get\0")?,
                list_item_count: symbol(&lib, b"obs_property_list_item_count\0")?,
                list_item_name: symbol(&lib, b"obs_property_list_item_name\0")?,
                list_item_string: symbol(&lib, b"obs_property_list_item_string\0")?,
                _lib: lib,
            })
        }
    }

    /// `obs_get_version_string()`.
    pub fn version(&self) -> String {
        // SAFETY: takes no arguments; returns a pointer to a static NUL-terminated string (or null).
        let p = unsafe { (self.get_version_string)() };
        if p.is_null() {
            return String::new();
        }
        // SAFETY: non-null and points to libobs's static version string, valid while loaded.
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }

    /// Selects the display platform; must precede [`Api::startup`]. `display` must outlive libobs.
    pub fn set_platform(&self, display: &Display) {
        // SAFETY: plain enum argument; libobs stores it.
        unsafe { (self.set_nix_platform)(display.platform) };
        // SAFETY: the display connection is open and stays open until after `obs_shutdown`
        // (the backend drops `Display` after `Api::shutdown`).
        unsafe { (self.set_nix_platform_display)(display.ptr) };
    }

    /// `obs_startup("en-US", NULL, NULL)`.
    pub fn startup(&self) -> Result<()> {
        // SAFETY: a literal NUL-terminated locale; NULL module config path and profiler store
        // are documented as allowed.
        let ok = unsafe { (self.startup)(c"en-US".as_ptr(), std::ptr::null(), std::ptr::null_mut()) };
        if ok { Ok(()) } else { Err(StudioError::Backend("obs_startup failed".into())) }
    }

    /// `obs_add_data_path`: where libobs and its graphics module look for their data files (the `*.effect`
    /// shaders). libobs knows only the paths compiled into it (its build prefix, `../share/obs` of the running
    /// program), so an installed or relocated bundle has to name its own.
    pub fn add_data_path(&self, dir: &Path) -> Result<()> {
        let path =
            CString::new(libobs_data_dir(dir).to_string_lossy().into_owned()).map_err(|_| StudioError::Invalid("libobs directory contains NUL".into()))?;
        // SAFETY: a NUL-terminated path, copied by libobs; valid before `obs_startup` and after.
        unsafe { (self.add_data_path)(path.as_ptr()) };
        Ok(())
    }

    /// `obs_shutdown()`.
    pub fn shutdown(&self) {
        // SAFETY: valid after a successful or failed `obs_startup`; libobs frees its own state.
        unsafe { (self.shutdown)() };
    }

    /// `obs_reset_video` with `video`, output BGRA, sRGB full range.
    pub fn reset_video(&self, graphics_module: &CStr, video: &crate::VideoSettings) -> Result<()> {
        let mut ovi = ffi::obs_video_info {
            graphics_module: graphics_module.as_ptr(),
            fps_num: video.fps_num,
            fps_den: video.fps_den,
            base_width: video.width,
            base_height: video.height,
            output_width: video.width,
            output_height: video.height,
            output_format: ffi::VIDEO_FORMAT_BGRA,
            adapter: 0,
            gpu_conversion: false,
            colorspace: ffi::VIDEO_CS_SRGB,
            range: ffi::VIDEO_RANGE_FULL,
            scale_type: ffi::OBS_SCALE_BICUBIC,
        };
        // SAFETY: `ovi` is a fully initialised `obs_video_info` living across the call; the
        // module name outlives it (libobs copies what it keeps).
        let code = unsafe { (self.reset_video)(&mut ovi) };
        if code == ffi::OBS_VIDEO_SUCCESS { Ok(()) } else { Err(StudioError::Backend(format!("obs_reset_video: {} ({code})", ffi::reset_video_error(code)))) }
    }

    /// `obs_reset_audio`: 48 kHz stereo, the audio mix the capture sources feed (S2; the tracks,
    /// the speaker layout and the mixer are S3).
    pub fn reset_audio(&self) -> Result<()> {
        let oai = ffi::obs_audio_info { samples_per_sec: AUDIO_SAMPLE_RATE, speakers: ffi::SPEAKERS_STEREO };
        // SAFETY: `oai` is a fully initialised `obs_audio_info` living across the call; libobs copies it.
        if unsafe { (self.reset_audio)(&oai) } { Ok(()) } else { Err(StudioError::Backend("obs_reset_audio failed".into())) }
    }

    /// Loads the capture modules ([`CAPTURE_MODULES`]) installed under `dir` (`lib/obs-modules/core`,
    /// data in `share/obs/obs-modules/core/<module>`), one by one with `obs_open_module` and
    /// `obs_init_module`: OBS 33's own core-module loader looks next to the running executable and
    /// stops at the first module it cannot find, which would let one missing module (no PipeWire)
    /// hide the others. Call after [`Api::startup`] and after the video and audio are reset.
    /// Returns the modules that did not load; their source types are then missing from
    /// [`Api::input_types`], and the caller reports that.
    pub fn load_modules(&self, dir: &Path) -> Vec<String> {
        let mut failed = Vec::new();
        for name in CAPTURE_MODULES {
            let bin = dir.join("lib/obs-modules/core").join(format!("{name}.so"));
            let data = dir.join("share/obs/obs-modules/core").join(name);
            let (Ok(bin_c), Ok(data_c)) = (CString::new(bin.to_string_lossy().into_owned()), CString::new(data.to_string_lossy().into_owned())) else {
                failed.push((*name).to_string());
                continue;
            };
            let mut module: *mut ffi::obs_module_t = std::ptr::null_mut();
            // SAFETY: NUL-terminated paths (copied by libobs); `module` is a valid out-pointer.
            let code = unsafe { (self.open_module)(&mut module, bin_c.as_ptr(), data_c.as_ptr()) };
            // SAFETY: `module` was returned by a successful `obs_open_module`; libobs owns it and
            // frees it at `obs_shutdown`. A module that crashes in its load function takes only the
            // host down (D2).
            if code != ffi::MODULE_SUCCESS || module.is_null() || !unsafe { (self.init_module)(module) } {
                failed.push((*name).to_string());
            }
        }
        // SAFETY: no arguments; finishes the loading of the opened modules.
        unsafe { (self.post_load_modules)() };
        failed
    }

    /// The ids of the registered input source types (`obs_enum_input_types`).
    pub fn input_types(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut idx = 0usize;
        loop {
            let mut id: *const c_char = std::ptr::null();
            // SAFETY: `id` is a valid out-pointer; libobs sets it to a static NUL-terminated id.
            if !unsafe { (self.enum_input_types)(idx, &mut id) } || id.is_null() {
                break;
            }
            // SAFETY: non-null, NUL-terminated, valid while the source type stays registered.
            out.push(unsafe { CStr::from_ptr(id) }.to_string_lossy().into_owned());
            idx += 1;
        }
        out
    }

    /// Creates an empty scene and puts it on output channel 0.
    pub fn show_empty_scene(&self, name: &str) -> Result<Scene> {
        let name = CString::new(name).map_err(|_| StudioError::Invalid("scene name contains NUL".into()))?;
        // SAFETY: NUL-terminated name, copied by libobs.
        let scene = unsafe { (self.scene_create)(name.as_ptr()) };
        if scene.is_null() {
            return Err(StudioError::Backend("obs_scene_create_private failed".into()));
        }
        // SAFETY: `scene` is a live scene we own a reference to; the source is borrowed from it.
        let source = unsafe { (self.scene_get_source)(scene) };
        if source.is_null() {
            // SAFETY: releasing the reference `obs_scene_create_private` gave us.
            unsafe { (self.scene_release)(scene) };
            return Err(StudioError::Backend("obs_scene_get_source failed".into()));
        }
        // SAFETY: the source is alive (the scene holds it); channel 0 is a valid channel. libobs
        // takes its own reference.
        unsafe { (self.set_output_source)(0, source) };
        Ok(Scene { ptr: scene, sources: Vec::new() })
    }

    /// Registers the CFA4 picture source type ([`PICTURE_SOURCE_ID`]): an asynchronous video
    /// source that shows the frame CFA4 gives it, with no settings, properties or plugin. Call
    /// after [`Api::startup`]; libobs keeps the type until `obs_shutdown`.
    pub fn register_picture_source(&self) {
        let info = ffi::obs_source_info {
            id: PICTURE_SOURCE_ID.as_ptr(),
            type_: ffi::OBS_SOURCE_TYPE_INPUT,
            // private to CFA4: not offered in source lists, never duplicated
            output_flags: ffi::OBS_SOURCE_ASYNC_VIDEO | ffi::OBS_SOURCE_DO_NOT_DUPLICATE | ffi::OBS_SOURCE_CAP_DISABLED,
            get_name: Some(picture_get_name),
            create: Some(picture_create),
            destroy: Some(picture_destroy),
            get_width: None,
            get_height: None,
            get_defaults: None,
            get_properties: None,
            update: None,
            activate: None,
            deactivate: None,
            show: None,
            hide: None,
            video_tick: None,
            video_render: None,
            filter_video: None,
            filter_audio: None,
            enum_active_sources: None,
            save: None,
            load: None,
            mouse_click: None,
            mouse_move: None,
            mouse_wheel: None,
            focus: None,
            key_click: None,
            filter_remove: None,
            type_data: std::ptr::null_mut(),
            free_type_data: None,
            audio_render: None,
            enum_all_sources: None,
            transition_start: None,
            transition_stop: None,
            get_defaults2: None,
            get_properties2: None,
            audio_mix: None,
            icon_type: 0,
            media_play_pause: None,
            media_restart: None,
            media_stop: None,
            media_next: None,
            media_previous: None,
            media_get_duration: None,
            media_get_time: None,
            media_set_time: None,
            media_get_state: None,
            version: 0,
            unversioned_id: std::ptr::null(),
            missing_files: None,
            video_get_color_space: None,
            filter_add: None,
            get_dark_icon: None,
            get_light_icon: None,
        };
        // SAFETY: `info` is a complete `obs_source_info` (layout checked by `ffi::abi_tests`)
        // passed with its full size; libobs copies it (and duplicates the id string) during the
        // call. The callbacks are `extern "C"` functions that never unwind.
        unsafe { (self.register_source)(&info, std::mem::size_of::<ffi::obs_source_info>()) };
    }

    /// Builds a private scene of `layers` (bottom first), each a CFA4 picture source placed as
    /// an OBS scene item, and puts it on output channel 0. The scene shown before stays the
    /// caller's to release.
    pub fn show_layers(&self, name: &str, layers: &[crate::scene::LoadedLayer], cameras: &[Camera], screens: &[Screen]) -> Result<Scene> {
        let name = CString::new(name).map_err(|_| StudioError::Invalid("scene name contains NUL".into()))?;
        // SAFETY: NUL-terminated name, copied by libobs.
        let scene = unsafe { (self.scene_create)(name.as_ptr()) };
        if scene.is_null() {
            return Err(StudioError::Backend("obs_scene_create_private failed".into()));
        }
        let mut scene = Scene { ptr: scene, sources: Vec::with_capacity(layers.len()) };
        for layer in layers {
            if let Err(e) = self.add_layer(&mut scene, layer, cameras, screens) {
                // SAFETY: the reference `obs_scene_create_private` gave us, released once; the sources
                // added so far go with it.
                unsafe { (self.scene_release)(scene.ptr) };
                return Err(e);
            }
        }
        // SAFETY: `scene` is alive; the source is borrowed from it.
        let source = unsafe { (self.scene_get_source)(scene.ptr) };
        if source.is_null() {
            // SAFETY: as above.
            unsafe { (self.scene_release)(scene.ptr) };
            return Err(StudioError::Backend("obs_scene_get_source failed".into()));
        }
        // SAFETY: the source is alive (the scene holds it); channel 0 is valid. libobs takes its
        // own reference and drops the one of the scene shown before.
        unsafe { (self.set_output_source)(0, source) };
        Ok(scene)
    }

    fn add_layer(&self, scene: &mut Scene, layer: &crate::scene::LoadedLayer, cameras: &[Camera], screens: &[Screen]) -> Result<()> {
        let pic = &layer.picture;
        if pic.rgba.len() != pic.width as usize * pic.height as usize * 4 {
            return Err(StudioError::Invalid(format!("layer {}: picture data does not match its size", layer.id)));
        }
        // a camera layer shows the pooled camera source (kept across scenes, so the device is
        // never opened twice); one whose camera could not start shows the placeholder instead
        let camera = layer.camera.as_ref().and_then(|spec| cameras.iter().find(|c| c.spec.id == spec.id)).map(|c| c.source);
        let screen = layer.screen.as_ref().and_then(|spec| screens.iter().find(|c| c.spec.id == spec.id && c.spec.target == spec.target)).map(|c| c.source);
        let pooled = camera.or(screen);
        let source = match pooled {
            Some(c) => c,
            None => {
                let name = CString::new(format!("CFA4 layer {}", layer.id)).map_err(|_| StudioError::Invalid("layer name".into()))?;
                // SAFETY: the id is the type registered by `register_picture_source`; NULL settings make
                // libobs create empty ones. We own the returned reference.
                let source = unsafe { (self.source_create_private)(PICTURE_SOURCE_ID.as_ptr(), name.as_ptr(), std::ptr::null_mut()) };
                if source.is_null() {
                    return Err(StudioError::Backend("obs_source_create_private failed (is the CFA4 picture source registered?)".into()));
                }
                // SAFETY: `source` is alive; unbuffered shows each frame as soon as it arrives.
                unsafe { (self.source_set_async_unbuffered)(source, true) };
                self.output_picture(source, pic);
                source
            }
        };
        // SAFETY: both are alive; the scene takes its own reference to the source.
        let item = unsafe { (self.scene_add)(scene.ptr, source) };
        if pooled.is_none() {
            // SAFETY: our reference from `obs_source_create_private`, released once; the scene item
            // keeps the source alive. (A camera or screen source stays the pool's.)
            unsafe { (self.source_release)(source) };
        }
        if item.is_null() {
            return Err(StudioError::Backend(format!("obs_scene_add failed for layer {}", layer.id)));
        }
        scene.sources.push(source);
        let t = &layer.transform;
        let pos = ffi::vec2 { x: t.x as f32, y: t.y as f32 };
        let scale = ffi::vec2 { x: t.scale_x as f32, y: t.scale_y as f32 };
        let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
        let crop = ffi::obs_sceneitem_crop { left: side(t.crop[0]), top: side(t.crop[1]), right: side(t.crop[2]), bottom: side(t.crop[3]) };
        // SAFETY: `item` is a live item of `scene` (the scene holds it); the vec2 and crop
        // values live across the calls and libobs copies them.
        unsafe {
            (self.sceneitem_set_pos)(item, &pos);
            (self.sceneitem_set_scale)(item, &scale);
            (self.sceneitem_set_rot)(item, t.rotation as f32);
            (self.sceneitem_set_crop)(item, &crop);
        }
        Ok(())
    }

    /// Gives a CFA4 picture source the picture to show (a checked `width * height * 4` bytes).
    fn output_picture(&self, source: *mut ffi::obs_source_t, pic: &crate::scene::Picture) {
        let mut data = [std::ptr::null_mut::<u8>(); ffi::MAX_AV_PLANES];
        data[0] = pic.rgba.as_ptr() as *mut u8;
        let mut linesize = [0u32; ffi::MAX_AV_PLANES];
        linesize[0] = pic.width * 4;
        let mut matrix = [0f32; 16];
        for i in 0..4 {
            matrix[i * 5] = 1.0;
        }
        let frame = ffi::obs_source_frame {
            data,
            linesize,
            width: pic.width,
            height: pic.height,
            timestamp: 0,
            format: ffi::VIDEO_FORMAT_RGBA,
            color_matrix: matrix,
            full_range: true,
            max_luminance: 0,
            color_range_min: [0.0; 3],
            color_range_max: [1.0; 3],
            flip: false,
            flags: 0,
            trc: 0,
            refs: 0,
            prev_frame: false,
        };
        // SAFETY: `source` is a live CFA4 picture source (callers hold it or its scene); `frame`
        // describes `pic.rgba` (checked size, rows `width * 4` bytes) for the duration of the
        // call; libobs copies the pixels into its own frame cache before returning
        // (`obs_source_output_video` → `cache_video`) and only reads through the `*mut` plane
        // pointer.
        unsafe { (self.source_output_video)(source, &frame) };
    }

    /// Shows `pic` on layer `index` of `scene` (a feed's new frame). Ignored for an index the
    /// scene does not have or a picture of the wrong size.
    pub fn update_layer(&self, scene: &Scene, index: usize, pic: &crate::scene::Picture) {
        if pic.rgba.len() != pic.width as usize * pic.height as usize * 4 {
            return;
        }
        if let Some(&source) = scene.sources.get(index) {
            self.output_picture(source, pic);
        }
    }

    /// Releases a scene that is no longer on the output (one replaced by [`Api::show_layers`]).
    pub fn release_offscreen_scene(&self, scene: Scene) {
        // SAFETY: `scene` holds the one reference `obs_scene_create_private` gave us; consumed here.
        unsafe { (self.scene_release)(scene.ptr) };
    }

    /// Takes the scene off output channel 0 and releases it.
    pub fn release_scene(&self, scene: Scene) {
        // SAFETY: clearing channel 0 is always valid (drops libobs's reference).
        unsafe { (self.set_output_source)(0, std::ptr::null_mut()) };
        // SAFETY: `scene` holds the one reference `obs_scene_create_private` gave us; it is consumed here.
        unsafe { (self.scene_release)(scene.ptr) };
    }

    /// Registers `sink` for raw program frames (BGRA, the output format).
    pub fn add_raw_video(&self, sink: Arc<FrameSink>) -> RawVideo {
        let param = Arc::into_raw(sink) as *mut c_void;
        // SAFETY: NULL conversion means "the output format"; the callback is `on_raw_video`
        // below; `param` is a leaked `Arc<FrameSink>` that stays valid until `remove_raw_video`
        // has returned (libobs then no longer calls it).
        unsafe { (self.add_raw_video_callback)(std::ptr::null(), on_raw_video, param) };
        RawVideo { param }
    }

    /// Unregisters a raw-video callback and frees its sink reference.
    pub fn remove_raw_video(&self, raw: RawVideo) {
        // SAFETY: the same callback/param pair that was registered; libobs disconnects it under
        // its video input lock, so no call is running or will run once this returns.
        unsafe { (self.remove_raw_video_callback)(on_raw_video, raw.param) };
        // SAFETY: `param` came from `Arc::into_raw` in `add_raw_video` and is released once.
        drop(unsafe { Arc::from_raw(raw.param as *const FrameSink) });
    }
}

// ------------------------------------------------------------------------------ capture sources

/// The libobs source type id of a sound source (the `linux-pulseaudio` module).
fn audio_type(kind: AudioKind) -> &'static CStr {
    match kind {
        AudioKind::Input => c"pulse_input_capture",
        AudioKind::Output => c"pulse_output_capture",
    }
}

/// The newest level of a sound source, left by libobs's audio thread: the loudest peak and RMS
/// since it was last taken.
#[derive(Default)]
pub struct LevelSlot {
    slot: Mutex<Option<(f32, f32)>>,
}

impl LevelSlot {
    /// The (peak, rms) in dB since the last call; `None` when libobs measured nothing.
    pub fn take(&self) -> Option<(f32, f32)> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn put(&self, peak: f32, rms: f32) {
        let mut g = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        *g = Some(match *g {
            Some((p, r)) => (p.max(peak), r.max(rms)),
            None => (peak, rms),
        });
    }
}

/// The loudest of the channels' dB values (unused channels are minus infinity).
fn loudest(values: *const f32) -> f32 {
    if values.is_null() {
        return f32::NEG_INFINITY;
    }
    // SAFETY: libobs passes arrays of `MAX_AUDIO_CHANNELS` floats that live for the call.
    let v = unsafe { std::slice::from_raw_parts(values, ffi::MAX_AUDIO_CHANNELS) };
    v.iter().copied().filter(|x| !x.is_nan()).fold(f32::NEG_INFINITY, f32::max)
}

/// Runs on libobs's audio thread; a panic is caught here, so nothing unwinds into C.
unsafe extern "C" fn on_volume(param: *mut c_void, magnitude: *const f32, peak: *const f32, _input_peak: *const f32) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if param.is_null() {
            return;
        }
        // SAFETY: `param` is the `Arc<LevelSlot>` pointer registered in `create_audio`, alive until
        // the callback is removed in `destroy_audio` (which waits for running calls).
        let slot = unsafe { &*(param as *const LevelSlot) };
        slot.put(loudest(peak), loudest(magnitude));
    }));
}

/// A running sound source: a libobs capture source on one output channel, with a volume meter.
pub struct AudioCapture {
    source: *mut ffi::obs_source_t,
    volmeter: *mut ffi::obs_volmeter_t,
    /// The output channel the source is mixed from (1..).
    pub channel: u32,
    param: *mut c_void,
    pub level: Arc<LevelSlot>,
    filters: Vec<(FilterKind, *mut ffi::obs_source_t)>,
}

// SAFETY: the pointers are libobs objects owned by this value and used from one thread at a time;
// libobs's own API is thread-safe.
unsafe impl Send for AudioCapture {}

impl Api {
    /// Starts capturing `device` (empty: the default one) on output channel `channel` and measuring
    /// its level.
    pub fn create_audio(&self, id: u64, kind: AudioKind, device: &str, channel: u32, mix: AudioMix) -> Result<AudioCapture> {
        let device = if device.is_empty() { "default" } else { device };
        let device = CString::new(device).map_err(|_| StudioError::Invalid("device id contains NUL".into()))?;
        let name = CString::new(format!("CFA4 sound {id}")).map_err(|_| StudioError::Invalid("source name".into()))?;
        // SAFETY: no arguments; returns settings we own (released below).
        let settings = unsafe { (self.data_create)() };
        if settings.is_null() {
            return Err(StudioError::Backend("obs_data_create failed".into()));
        }
        // SAFETY: `settings` is live; both strings are NUL-terminated and copied by libobs.
        unsafe { (self.data_set_string)(settings, c"device_id".as_ptr(), device.as_ptr()) };
        // SAFETY: the id is a registered type when the module loaded (NULL is returned otherwise);
        // the name and settings are valid for the call; we own the returned reference.
        let source = unsafe { (self.source_create_private)(audio_type(kind).as_ptr(), name.as_ptr(), settings) };
        // SAFETY: our reference to the settings; the source holds its own.
        unsafe { (self.data_release)(settings) };
        if source.is_null() {
            return Err(StudioError::Backend(format!("{} is not available (the linux-pulseaudio module is not loaded)", audio_type(kind).to_string_lossy())));
        }
        self.set_audio_mix_raw(source, mix);
        // SAFETY: a valid fader type; returns a meter we own.
        let volmeter = unsafe { (self.volmeter_create)(ffi::OBS_FADER_LOG) };
        if volmeter.is_null() {
            // SAFETY: our reference from `obs_source_create_private`, released once.
            unsafe { (self.source_release)(source) };
            return Err(StudioError::Backend("obs_volmeter_create failed".into()));
        }
        let level = Arc::new(LevelSlot::default());
        let param = Arc::into_raw(level.clone()) as *mut c_void;
        // SAFETY: both are live; `param` stays valid until `destroy_audio` removes the callback.
        unsafe {
            (self.volmeter_add_callback)(volmeter, on_volume, param);
            (self.volmeter_attach)(volmeter, source);
        }
        // SAFETY: channel 1.. is a valid audio channel; libobs takes its own reference.
        unsafe { (self.set_output_source)(channel, source) };
        Ok(AudioCapture { source, volmeter, channel, param, level, filters: Vec::new() })
    }

    fn set_audio_mix_raw(&self, source: *mut ffi::obs_source_t, mix: AudioMix) {
        // SAFETY: `source` is a live source of ours; the three calls only store a number and are
        // thread-safe in libobs.
        unsafe {
            (self.source_set_volume)(source, mix.gain());
            (self.source_set_muted)(source, mix.muted);
            (self.source_set_sync_offset)(source, mix.sync_offset_ns());
        }
    }

    /// Applies a changed mixer strip to a running sound source, without restarting it.
    pub fn set_audio_mix(&self, a: &AudioCapture, mix: AudioMix) {
        self.set_audio_mix_raw(a.source, mix);
    }

    /// Brings the filter chain of a running source to `filters`. The same kinds in the same order
    /// are updated in place (a filter keeps its state); otherwise the chain is built again.
    ///
    /// A filter libobs does not have is left out, and reported in the error.
    pub fn set_audio_filters(&self, a: &mut AudioCapture, filters: &[AudioFilter]) -> Result<()> {
        let filters = filters.get(..filters.len().min(MAX_FILTERS)).unwrap_or_default();
        if a.filters.iter().map(|(k, _)| *k).eq(filters.iter().map(|f| f.kind)) {
            for ((_, existing), spec) in a.filters.iter().zip(filters) {
                let settings = self.filter_settings(spec)?;
                // SAFETY: a live filter of ours and live settings; libobs copies what it keeps.
                unsafe {
                    (self.source_update)(*existing, settings);
                    (self.data_release)(settings);
                }
            }
            return Ok(());
        }
        self.remove_audio_filters(a);
        let mut missing = Vec::new();
        for spec in filters {
            let id = spec.kind.obs_id();
            // SAFETY: a NUL-terminated id. libobs creates a placeholder for an unknown type, so ask first.
            if unsafe { (self.get_source_output_flags)(id.as_ptr()) } == 0 {
                missing.push(id.to_string_lossy().into_owned());
                continue;
            }
            let settings = self.filter_settings(spec)?;
            // SAFETY: NUL-terminated strings and live settings; we own the returned reference.
            let filter = unsafe { (self.source_create_private)(id.as_ptr(), id.as_ptr(), settings) };
            // SAFETY: our reference to the settings; the filter holds its own.
            unsafe { (self.data_release)(settings) };
            if filter.is_null() {
                missing.push(id.to_string_lossy().into_owned());
                continue;
            }
            // SAFETY: both are live sources; libobs takes its own reference to the filter.
            unsafe { (self.source_filter_add)(a.source, filter) };
            a.filters.push((spec.kind, filter));
        }
        if missing.is_empty() {
            Ok(())
        } else {
            Err(StudioError::Backend(format!("filters not available (the obs-filters module is not loaded): {}", missing.join(", "))))
        }
    }

    /// The libobs settings of one filter; the caller releases them.
    fn filter_settings(&self, spec: &AudioFilter) -> Result<*mut ffi::obs_data_t> {
        // SAFETY: no arguments; returns settings the caller owns.
        let settings = unsafe { (self.data_create)() };
        if settings.is_null() {
            return Err(StudioError::Backend("obs_data_create failed".into()));
        }
        for key in spec.kind.keys() {
            let value = spec.value(key);
            // SAFETY: live settings and a NUL-terminated key. The value is inside the key's limits,
            // so the cast of a whole number is exact.
            unsafe {
                if key.int {
                    (self.data_set_int)(settings, key.key.as_ptr(), value.round() as i64);
                } else {
                    (self.data_set_double)(settings, key.key.as_ptr(), value);
                }
            }
        }
        if spec.kind == FilterKind::NoiseSuppression {
            // SAFETY: live settings and literal strings.
            unsafe { (self.data_set_string)(settings, c"method".as_ptr(), c"rnnoise".as_ptr()) };
        }
        Ok(settings)
    }

    fn remove_audio_filters(&self, a: &mut AudioCapture) {
        for (_, filter) in a.filters.drain(..) {
            // SAFETY: a filter added to this live source; removed, then our reference released once.
            unsafe {
                (self.source_filter_remove)(a.source, filter);
                (self.source_release)(filter);
            }
        }
    }

    /// Stops a sound source and frees what it holds.
    pub fn destroy_audio(&self, mut a: AudioCapture) {
        self.remove_audio_filters(&mut a);
        // SAFETY: the channel holds libobs's reference; clearing it is always valid.
        unsafe { (self.set_output_source)(a.channel, std::ptr::null_mut()) };
        // SAFETY: the meter and callback pair registered in `create_audio`; once removed, no call
        // runs or will run.
        unsafe {
            (self.volmeter_remove_callback)(a.volmeter, on_volume, a.param);
            (self.volmeter_detach)(a.volmeter);
            (self.volmeter_destroy)(a.volmeter);
        }
        // SAFETY: `param` came from `Arc::into_raw` in `create_audio` and is released once.
        drop(unsafe { Arc::from_raw(a.param as *const LevelSlot) });
        // SAFETY: our reference from `obs_source_create_private`, released once.
        unsafe { (self.source_release)(a.source) };
    }

    /// The capture devices of the source type behind `kind`, from its `device_id` property list
    /// (the entry "default" is left out: an empty device id means it).
    pub fn audio_devices(&self, kind: AudioKind) -> Result<Vec<Device>> {
        // SAFETY: a NUL-terminated id; returns a property list we own (NULL for an unknown type).
        let props = unsafe { (self.get_source_properties)(audio_type(kind).as_ptr()) };
        if props.is_null() {
            return Err(StudioError::Unavailable(format!(
                "{} is not available (the linux-pulseaudio module is not loaded)",
                audio_type(kind).to_string_lossy()
            )));
        }
        let mut out = Vec::new();
        // SAFETY: `props` is live; a NUL-terminated name; the property belongs to the list.
        let prop = unsafe { (self.properties_get)(props, c"device_id".as_ptr()) };
        if !prop.is_null() {
            // SAFETY: `prop` is live while `props` is.
            let n = unsafe { (self.list_item_count)(prop) }.min(4096);
            for i in 0..n {
                // SAFETY: `i < count`; libobs returns NUL-terminated strings owned by the list (or NULL).
                let (name, id) = unsafe { (text((self.list_item_name)(prop, i)), text((self.list_item_string)(prop, i))) };
                if let Some(id) = id
                    && id != "default"
                    && !id.is_empty()
                    && id.len() <= crate::sources::MAX_DEVICE_BYTES
                {
                    out.push(Device { name: name.unwrap_or_else(|| id.clone()), id });
                }
            }
        }
        // SAFETY: the list we own, destroyed once; the strings above were copied.
        unsafe { (self.properties_destroy)(props) };
        Ok(out)
    }
}

// ------------------------------------------------------------------------------------- cameras

/// A running V4L2 camera: a `v4l2_input` source the pool keeps across scenes (a device can be
/// opened by one source only, so a scene change must not open it again).
pub struct Camera {
    source: *mut ffi::obs_source_t,
    /// What the source runs with now.
    pub spec: CameraSpec,
}

// SAFETY: the pointer is a libobs source reference owned by this value, used from one thread at a
// time; libobs's own API is thread-safe.
unsafe impl Send for Camera {}

/// The `resolution` / `framerate` settings of the V4L2 source pack two numbers as `a << 16 | b`.
fn pack_pair(a: u32, b: u32) -> i64 {
    (i64::from(a) << 16) | i64::from(b & 0xffff)
}

impl Api {
    /// Fills a settings object for a camera: the device, and the mode when one is asked for.
    fn camera_settings(&self, spec: &CameraSpec) -> Result<*mut ffi::obs_data_t> {
        spec.check()?;
        let device = CString::new(spec.device.as_str()).map_err(|_| StudioError::Invalid("device id contains NUL".into()))?;
        // SAFETY: no arguments; returns settings we own (the caller releases them).
        let settings = unsafe { (self.data_create)() };
        if settings.is_null() {
            return Err(StudioError::Backend("obs_data_create failed".into()));
        }
        // SAFETY: `settings` is live; the strings are NUL-terminated and copied by libobs.
        unsafe { (self.data_set_string)(settings, c"device_id".as_ptr(), device.as_ptr()) };
        if spec.width > 0 && spec.height > 0 {
            // SAFETY: as above; plain integers.
            unsafe { (self.data_set_int)(settings, c"resolution".as_ptr(), pack_pair(spec.width, spec.height)) };
            if spec.fps > 0 {
                // SAFETY: as above.
                unsafe { (self.data_set_int)(settings, c"framerate".as_ptr(), pack_pair(spec.fps, 1)) };
            }
        }
        Ok(settings)
    }

    /// Starts a camera. A device that is not there is not an error: the source waits for it and
    /// [`Api::update_camera`] opens it once it is. An error means the module is not loaded.
    pub fn create_camera(&self, spec: &CameraSpec) -> Result<Camera> {
        let name = CString::new(format!("CFA4 camera {}", spec.id)).map_err(|_| StudioError::Invalid("source name".into()))?;
        let settings = self.camera_settings(spec)?;
        // SAFETY: a NUL-terminated id (NULL comes back when the type is not registered); the name
        // and settings are valid for the call; we own the returned reference.
        let source = unsafe { (self.source_create_private)(c"v4l2_input".as_ptr(), name.as_ptr(), settings) };
        // SAFETY: our reference to the settings; the source holds its own.
        unsafe { (self.data_release)(settings) };
        if source.is_null() {
            return Err(StudioError::Backend("v4l2_input is not available (the linux-v4l2 module is not loaded)".into()));
        }
        Ok(Camera { source, spec: spec.clone() })
    }

    /// Gives a running camera a new device or mode, or opens its device again (after a replug).
    pub fn update_camera(&self, cam: &mut Camera, spec: &CameraSpec) -> Result<()> {
        let settings = self.camera_settings(spec)?;
        // SAFETY: `cam.source` is a live source we own; `settings` is live for the call and copied.
        unsafe { (self.source_update)(cam.source, settings) };
        // SAFETY: our reference to the settings.
        unsafe { (self.data_release)(settings) };
        cam.spec = spec.clone();
        Ok(())
    }

    /// Stops a camera. Call after the scenes that show it are released.
    pub fn destroy_camera(&self, cam: Camera) {
        // SAFETY: our reference from `obs_source_create_private`, released once; a scene that still
        // shows the source keeps it alive until it is released.
        unsafe { (self.source_release)(cam.source) };
    }
}

// -------------------------------------------------------------------------------------- screens

/// A running portal capture: a PipeWire source of the `linux-pipewire` module that the pool keeps
/// across scenes (the person is asked once, not at every scene change).
pub struct Screen {
    source: *mut ffi::obs_source_t,
    /// What the source runs with now.
    pub spec: ScreenSpec,
}

// SAFETY: as for `Camera`.
unsafe impl Send for Screen {}

/// The libobs source type behind a screen target.
fn screen_type(target: ScreenTarget) -> &'static CStr {
    match target {
        ScreenTarget::Monitor => c"pipewire-desktop-capture-source",
        ScreenTarget::Window => c"pipewire-window-capture-source",
        ScreenTarget::Either => c"pipewire-screen-capture-source",
    }
}

impl Api {
    fn screen_settings(&self, spec: &ScreenSpec) -> Result<*mut ffi::obs_data_t> {
        spec.check()?;
        let token = CString::new(spec.token.as_str()).map_err(|_| StudioError::Invalid("token contains NUL".into()))?;
        // SAFETY: no arguments; returns settings we own (the caller releases them).
        let settings = unsafe { (self.data_create)() };
        if settings.is_null() {
            return Err(StudioError::Backend("obs_data_create failed".into()));
        }
        // SAFETY: `settings` is live; the strings are NUL-terminated and copied by libobs.
        unsafe {
            (self.data_set_bool)(settings, c"ShowCursor".as_ptr(), spec.cursor);
            if !spec.token.is_empty() {
                (self.data_set_string)(settings, c"RestoreToken".as_ptr(), token.as_ptr());
            }
        }
        Ok(settings)
    }

    /// Starts a portal capture; the system's dialog asks the person what to share (unless the
    /// token still holds the permission). An error means the capture type is not there (no
    /// PipeWire module, or no desktop portal on this machine).
    pub fn create_screen(&self, spec: &ScreenSpec) -> Result<Screen> {
        let name = CString::new(format!("CFA4 screen {}", spec.id)).map_err(|_| StudioError::Invalid("source name".into()))?;
        let settings = self.screen_settings(spec)?;
        let ty = screen_type(spec.target);
        // SAFETY: a NUL-terminated id (NULL comes back when the type is not registered); the name
        // and settings are valid for the call; we own the returned reference.
        let source = unsafe { (self.source_create_private)(ty.as_ptr(), name.as_ptr(), settings) };
        // SAFETY: our reference to the settings; the source holds its own.
        unsafe { (self.data_release)(settings) };
        if source.is_null() {
            return Err(StudioError::Backend(format!(
                "{} is not available (no desktop portal for screen capture on this machine, or the linux-pipewire module is not loaded)",
                ty.to_string_lossy()
            )));
        }
        Ok(Screen { source, spec: spec.clone() })
    }

    /// Applies a changed cursor setting to a running capture.
    pub fn update_screen(&self, scr: &mut Screen, spec: &ScreenSpec) -> Result<()> {
        let settings = self.screen_settings(spec)?;
        // SAFETY: `scr.source` is a live source we own; `settings` is live for the call and copied.
        unsafe { (self.source_update)(scr.source, settings) };
        // SAFETY: our reference to the settings.
        unsafe { (self.data_release)(settings) };
        scr.spec = spec.clone();
        Ok(())
    }

    /// The width of the stream now (0 until the person has chosen and the first frame is there).
    pub fn screen_width(&self, scr: &Screen) -> u32 {
        // SAFETY: a live source we own.
        unsafe { (self.source_get_width)(scr.source) }
    }

    /// The restore token the module keeps in the source's settings (empty: none yet).
    pub fn screen_token(&self, scr: &Screen) -> String {
        // SAFETY: a live source we own; the settings come back with a reference we release.
        let settings = unsafe { (self.source_get_settings)(scr.source) };
        if settings.is_null() {
            return String::new();
        }
        // SAFETY: `settings` is live; a NUL-terminated name; the returned string belongs to the settings (copied before release).
        let token = unsafe { text((self.data_get_string)(settings, c"RestoreToken".as_ptr())) }.unwrap_or_default();
        // SAFETY: our reference from `obs_source_get_settings`.
        unsafe { (self.data_release)(settings) };
        token
    }

    /// Stops a portal capture. Call after the scenes that show it are released.
    pub fn destroy_screen(&self, scr: Screen) {
        // SAFETY: our reference from `obs_source_create_private`, released once.
        unsafe { (self.source_release)(scr.source) };
    }
}

/// Copies a C string (or `None` for NULL).
///
/// # Safety
/// `p` is NULL or a NUL-terminated string valid for the call.
unsafe fn text(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees a valid NUL-terminated string.
    Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

/// The id of CFA4's picture source type.
pub const PICTURE_SOURCE_ID: &CStr = c"cfa4_picture";

unsafe extern "C" fn picture_get_name(_type_data: *mut c_void) -> *const c_char {
    c"CFA4 picture".as_ptr()
}

/// The source keeps no state of its own (libobs caches its frame); a non-null pointer tells
/// libobs it was created, and the source pointer itself is one that needs no freeing.
unsafe extern "C" fn picture_create(_settings: *mut ffi::obs_data_t, source: *mut ffi::obs_source_t) -> *mut c_void {
    source.cast()
}

unsafe extern "C" fn picture_destroy(_data: *mut c_void) {}

/// A scene created by [`Api::show_empty_scene`] or [`Api::show_layers`].
pub struct Scene {
    ptr: *mut ffi::obs_scene_t,
    /// The picture source of each layer, borrowed: the scene's items hold them while the scene
    /// lives (CFA4 never removes an item from a scene it built).
    sources: Vec<*mut ffi::obs_source_t>,
}

// SAFETY: a libobs scene reference may be released from any thread (libobs reference counting is
// atomic); the backend uses it from one thread at a time.
unsafe impl Send for Scene {}

/// A registered raw-video callback.
pub struct RawVideo {
    param: *mut c_void,
}

// SAFETY: `param` is an `Arc<FrameSink>` pointer; `FrameSink` is `Sync`.
unsafe impl Send for RawVideo {}

/// Where the raw-video callback leaves the newest frame.
pub struct FrameSink {
    width: u32,
    height: u32,
    slot: Mutex<(u64, Option<Frame>)>,
    ready: Condvar,
}

impl FrameSink {
    /// A sink for `width` × `height` BGRA frames.
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, slot: Mutex::new((0, None)), ready: Condvar::new() }
    }

    /// Waits up to `timeout` for a frame newer than the last one taken.
    pub fn take(&self, timeout: Duration) -> Option<Frame> {
        let guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut guard, _) = self.ready.wait_timeout_while(guard, timeout, |s| s.1.is_none()).unwrap_or_else(PoisonError::into_inner);
        guard.1.take()
    }

    fn put(&self, frame: Frame) {
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        guard.0 = guard.0.wrapping_add(1);
        guard.1 = Some(frame);
        self.ready.notify_all();
    }
}

/// Copies plane 0 (BGRA) of a libobs frame into the sink. Runs on libobs's video thread; a panic
/// is caught here and the frame dropped, so nothing unwinds into C.
unsafe extern "C" fn on_raw_video(param: *mut c_void, frame: *mut ffi::video_data) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if param.is_null() || frame.is_null() {
            return;
        }
        // SAFETY: `param` is the `Arc<FrameSink>` pointer registered in `add_raw_video`, alive
        // until the callback is removed (which waits for running calls).
        let sink = unsafe { &*(param as *const FrameSink) };
        // SAFETY: libobs passes a valid `video_data` for the duration of the call.
        let vd = unsafe { &*frame };
        let (w, h) = (sink.width as usize, sink.height as usize);
        let row = w * 4;
        let stride = vd.linesize[0] as usize;
        let base = vd.data[0];
        if base.is_null() || stride < row {
            return;
        }
        let Some(total) = stride.checked_mul(h) else { return };
        // SAFETY: libobs's plane 0 of a BGRA output frame is `linesize[0] * output_height` bytes,
        // and the sink's size is the output size the video was reset with.
        let plane = unsafe { std::slice::from_raw_parts(base as *const u8, total) };
        let mut data = Vec::with_capacity(row * h);
        for r in 0..h {
            if let Some(src) = plane.get(r * stride..r * stride + row) {
                data.extend_from_slice(src);
            }
        }
        sink.put(Frame { width: sink.width, height: sink.height, stride: sink.width * 4, format: PixelFormat::Bgra8, pts_ns: vd.timestamp, data });
    }));
}

/// An open display connection libobs renders through (X11 for EGL, or Wayland).
pub struct Display {
    platform: ffi::obs_nix_platform_type,
    ptr: *mut c_void,
    close: Closer,
    // last: the library must outlive the pointer and the close function
    _lib: Library,
}

enum Closer {
    X11(ffi::FnXCloseDisplay),
    Wayland(ffi::FnWlDisplayDisconnect),
}

// SAFETY: the display connection is used by libobs's graphics thread through libobs only and
// closed once, after `obs_shutdown`, from the thread that owns the backend.
unsafe impl Send for Display {}

impl Display {
    /// Opens the session's display: Wayland when `WAYLAND_DISPLAY` is set, else X11 (`DISPLAY`).
    pub fn open() -> Result<Self> {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return Self::open_wayland();
        }
        if std::env::var_os("DISPLAY").is_some() {
            return Self::open_x11();
        }
        Err(unavailable("no display (neither WAYLAND_DISPLAY nor DISPLAY is set); libobs needs one for its OpenGL renderer"))
    }

    fn open_x11() -> Result<Self> {
        // SAFETY: loading the system Xlib runs only its own initialisers.
        let lib = unsafe { Library::new("libX11.so.6") }.map_err(|e| unavailable(format!("libX11 not available: {e}")))?;
        // SAFETY: the types are Xlib's `XOpenDisplay` / `XCloseDisplay` signatures.
        let (open, close): (ffi::FnXOpenDisplay, ffi::FnXCloseDisplay) = unsafe { (symbol(&lib, b"XOpenDisplay\0")?, symbol(&lib, b"XCloseDisplay\0")?) };
        // SAFETY: NULL means "the display named by $DISPLAY".
        let ptr = unsafe { open(std::ptr::null()) };
        if ptr.is_null() {
            return Err(unavailable("cannot open the X11 display"));
        }
        Ok(Self { platform: ffi::OBS_NIX_PLATFORM_X11_EGL, ptr, close: Closer::X11(close), _lib: lib })
    }

    fn open_wayland() -> Result<Self> {
        // SAFETY: loading the system libwayland-client runs only its own initialisers.
        let lib = unsafe { Library::new("libwayland-client.so.0") }.map_err(|e| unavailable(format!("libwayland-client not available: {e}")))?;
        // SAFETY: the types are `wl_display_connect` / `wl_display_disconnect` signatures.
        let (connect, disconnect): (ffi::FnWlDisplayConnect, ffi::FnWlDisplayDisconnect) =
            unsafe { (symbol(&lib, b"wl_display_connect\0")?, symbol(&lib, b"wl_display_disconnect\0")?) };
        // SAFETY: NULL means "the display named by $WAYLAND_DISPLAY".
        let ptr = unsafe { connect(std::ptr::null()) };
        if ptr.is_null() {
            return Err(unavailable("cannot connect to the Wayland display"));
        }
        Ok(Self { platform: ffi::OBS_NIX_PLATFORM_WAYLAND, ptr, close: Closer::Wayland(disconnect), _lib: lib })
    }

    /// `x11` or `wayland`.
    pub fn kind(&self) -> &'static str {
        if self.platform == ffi::OBS_NIX_PLATFORM_WAYLAND { "wayland" } else { "x11" }
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        match self.close {
            // SAFETY: `ptr` is the connection opened by the matching open call, closed once.
            Closer::X11(close) => unsafe {
                close(self.ptr);
            },
            // SAFETY: as above, for Wayland.
            Closer::Wayland(disconnect) => unsafe { disconnect(self.ptr) },
        }
    }
}

/// The directory of libobs's own data files in the build `dir`: `share/obs/libobs/`. The trailing slash is
/// needed: libobs appends the file name to the path as it is.
pub fn libobs_data_dir(dir: &Path) -> std::path::PathBuf {
    let mut p = dir.join("share/obs/libobs").into_os_string();
    p.push("/");
    p.into()
}

#[cfg(test)]
mod data_dir_tests {
    use super::*;

    #[test]
    fn the_libobs_data_dir_is_inside_the_build_and_ends_with_a_slash() {
        let d = libobs_data_dir(Path::new("/opt/cfa4-install-test/lib/cfa4/libobs-33.0.1"));
        assert_eq!(d.to_str(), Some("/opt/cfa4-install-test/lib/cfa4/libobs-33.0.1/share/obs/libobs/"));
    }
}
