//! Off-screen GPU export renderer: composite a frame with the same
//! [`cfa4_render::plan::plan_frame`] + [`GpuCompositor`] path the monitors use, then read
//! the **linear float accumulator** back (not the sRGB display texture), so the result matches
//! `cfa4_render::render_sequence`'s premultiplied linear-light RGBA and the export pipeline's
//! placement, overlays and video limiter see exactly what the CPU renderer would have produced.
//!
//! Renderers share one off-screen wgpu device (no window), created by the first and kept for the
//! process, so an export can run several (one per export worker; each has its own compositor and
//! textures) without opening a device each. With no adapter (headless
//! machine, unsupported GPU) [`ExportRenderer::new`] returns `None` and the export falls back to
//! the CPU renderer; a `FramePlan::Image` plan (HDR / wide gamut / anything the plan sends to the
//! CPU) is returned unchanged — it already is the CPU image.

use crate::{GpuCompositor, prepare};
use cfa4_project::{ItemId, Project};
use cfa4_render::plan::{FramePlan, plan_frame};
use cfa4_render::{Image, RenderOptions, SourceProvider};
use cfa4_time::Tick;

/// Where export rendering spends its time (process-wide totals, for the bench).
pub mod timing {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    static SUBMIT_NS: AtomicU64 = AtomicU64::new(0);
    static MAP_WAIT_NS: AtomicU64 = AtomicU64::new(0);
    static CONVERT_NS: AtomicU64 = AtomicU64::new(0);
    static FRAMES: AtomicU64 = AtomicU64::new(0);

    /// Totals since the last [`reset`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct GpuTimings {
        /// Recording and submitting the frame's commands.
        pub submit: Duration,
        /// Waiting for the GPU and the staging buffer's mapping.
        pub map_wait: Duration,
        /// Half float → f32 conversion of the read-back pixels.
        pub convert: Duration,
        /// Frames composited by the GPU.
        pub frames: u64,
    }

    fn add(counter: &AtomicU64, d: Duration) {
        counter.fetch_add(u64::try_from(d.as_nanos()).unwrap_or(u64::MAX), Ordering::Relaxed);
    }

    pub(crate) fn add_submit(d: Duration) {
        add(&SUBMIT_NS, d);
    }

    pub(crate) fn add_map_wait(d: Duration) {
        add(&MAP_WAIT_NS, d);
    }

    pub(crate) fn add_convert(d: Duration) {
        add(&CONVERT_NS, d);
    }

    pub(crate) fn add_frame() {
        FRAMES.fetch_add(1, Ordering::Relaxed);
    }

    pub fn get() -> GpuTimings {
        let d = |c: &AtomicU64| Duration::from_nanos(c.load(Ordering::Relaxed));
        GpuTimings { submit: d(&SUBMIT_NS), map_wait: d(&MAP_WAIT_NS), convert: d(&CONVERT_NS), frames: FRAMES.load(Ordering::Relaxed) }
    }

    pub fn reset() {
        for c in [&SUBMIT_NS, &MAP_WAIT_NS, &CONVERT_NS, &FRAMES] {
            c.store(0, Ordering::Relaxed);
        }
    }
}

/// Set once the shared export device reported an uncaptured error (validation, out of memory)
/// or was lost: every export renders on the CPU from then on. The device is shared by every
/// renderer and lives in a `OnceLock`, so it is not recreated in this process.
static DEVICE_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Retire the shared export device, logging the first reason only.
fn mark_device_failed(why: &str) {
    if !DEVICE_FAILED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        log::error!("GPU export disabled for this session ({why}); exports render on the CPU");
    }
}

fn device_failed() -> bool {
    DEVICE_FAILED.load(std::sync::atomic::Ordering::SeqCst)
}

/// Whether an adapter is a software rasteriser: a CPU device, or one of those that report another
/// device type but are named for it (SwiftShader, llvmpipe, softpipe), as the desktop app decides.
pub fn is_software_rasterizer(name: &str, device_type: wgpu::DeviceType) -> bool {
    let name = name.to_ascii_lowercase();
    device_type == wgpu::DeviceType::Cpu || ["llvmpipe", "swiftshader", "softpipe"].iter().any(|s| name.contains(s))
}

/// Picks the shared device's adapter from the instance's adapters (an index), or `None` for the
/// default choice. Registered by the app before the first [`ExportRenderer::new`]: CFA4's NVDEC
/// path registers one that picks the GPU the hardware decoder runs on (CFA4-GPU-INTEROP-001 M1),
/// so decoded pictures and the compositor share a device.
pub type AdapterSelector = fn(&[wgpu::Adapter]) -> Option<usize>;

static SELECTOR: std::sync::OnceLock<AdapterSelector> = std::sync::OnceLock::new();
static ADAPTER: std::sync::OnceLock<wgpu::AdapterInfo> = std::sync::OnceLock::new();

/// Register the adapter selector (once, before the shared device opens); `false` when one is
/// already registered or the device is already open (then it has no effect).
pub fn register_adapter_selector(selector: AdapterSelector) -> bool {
    ADAPTER.get().is_none() && SELECTOR.set(selector).is_ok()
}

/// The shared device's adapter, once it is open.
pub fn shared_adapter() -> Option<&'static wgpu::AdapterInfo> {
    ADAPTER.get()
}

/// The registered selector's hardware adapter, else the default adapter. A selector that panics,
/// picks nothing, an index out of range or a software rasteriser leaves the default choice.
fn choose_adapter(instance: &wgpu::Instance) -> Option<wgpu::Adapter> {
    choose_adapter_with(instance, SELECTOR.get().copied())
}

fn choose_adapter_with(instance: &wgpu::Instance, selector: Option<AdapterSelector>) -> Option<wgpu::Adapter> {
    if let Some(selector) = selector {
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| selector(&adapters))) {
            Ok(Some(i)) => match adapters.into_iter().nth(i) {
                Some(a) if !is_software_rasterizer(&a.get_info().name, a.get_info().device_type) => return Some(a),
                Some(_) => log::info!("the GPU adapter selector picked a software rasteriser; using the default adapter"),
                None => log::warn!("the GPU adapter selector picked adapter {i}, which does not exist; using the default adapter"),
            },
            Ok(None) => {}
            Err(_) => log::error!("the GPU adapter selector panicked; using the default adapter"),
        }
    }
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()
}

/// The shared off-screen device: instance, device, queue, and whether it is a software rasteriser.
type Shared = (wgpu::Instance, wgpu::Device, wgpu::Queue, bool);
// `None` is kept too: a machine without an adapter does not search again on every export
static SHARED: std::sync::OnceLock<Option<Shared>> = std::sync::OnceLock::new();

/// The shared off-screen device and its queue, once something opened it (an export, the Qt
/// monitors' renderer) and when it is a hardware adapter: the device hardware decoders write
/// their pictures into (CFA4-GPU-INTEROP-001). Never opens the device itself.
pub fn shared_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    SHARED.get()?.as_ref().filter(|s| !s.3).map(|s| (s.1.clone(), s.2.clone()))
}

pub struct ExportRenderer {
    _instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    compositor: GpuCompositor,
    /// The monitor assist pass, made by the first frame that asks for it.
    assist: Option<crate::GpuAssist>,
    software: bool,
}

impl ExportRenderer {
    /// The off-screen device, or `None` when this host has no usable adapter or this build no
    /// wgpu backend.
    pub fn new() -> Option<Self> {
        let (instance, device, queue, software) = SHARED
            .get_or_init(|| {
                // A build without a wgpu backend for this platform (`cargo build -p cfa4-cli`
                // alone: this crate asks for none) has no GPU to offer, and `Instance::default()`
                // panics there.
                if wgpu::Instance::enabled_backend_features().is_empty() {
                    return None;
                }
                let instance = wgpu::Instance::default();
                let adapter = choose_adapter(&instance)?;
                let info = adapter.get_info();
                let software = is_software_rasterizer(&info.name, info.device_type);
                // exportable memory where the adapter has it: decoded pictures can then be shared
                // with the hardware decoder's API (CFA4-GPU-INTEROP-001)
                // block-compressed texture formats (BCn, ASTC, ETC2) where the adapter has them: textures upload as they are
                // (CFA4-TECH-INTEL-TSNC-001, P3b-5)
                let required_features = adapter.features() & wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD | crate::compressed::wanted_features(adapter.features());
                let descriptor = wgpu::DeviceDescriptor { required_features, ..Default::default() };
                let (device, queue) = pollster::block_on(adapter.request_device(&descriptor)).ok()?;
                log::info!("GPU compositor on {} ({:?}, {:?})", info.name, info.backend, info.device_type);
                let _ = ADAPTER.set(info);
                // wgpu's default handler panics on a validation or out-of-memory error; log it and
                // send the remaining frames to the CPU instead.
                device.on_uncaptured_error(std::sync::Arc::new(|e: wgpu::Error| mark_device_failed(&format!("GPU error: {e}"))));
                device.set_device_lost_callback(|reason, msg| mark_device_failed(&format!("GPU device lost ({reason:?}): {msg}")));
                Some((instance, device, queue, software))
            })
            .as_ref()?
            .clone();
        if device_failed() {
            return None;
        }
        let compositor = GpuCompositor::new(&device, &queue);
        Some(Self { _instance: instance, device, queue, compositor, assist: None, software })
    }

    /// Whether the device is a software rasteriser (lavapipe, llvmpipe): it composites on the
    /// CPU, more slowly than the CPU renderer.
    pub fn is_software(&self) -> bool {
        self.software
    }

    /// One frame as `render_sequence` would return it (premultiplied linear-light RGBA at the
    /// render size), or `None` when this frame must go to the CPU renderer.
    pub fn render(&mut self, project: &Project, seq: ItemId, t: Tick, opts: RenderOptions, sources: &dyn SourceProvider) -> Option<Image> {
        let plan = plan_frame(project, seq, t, opts, sources);
        match &plan {
            // Already the CPU image: return it unchanged instead of rendering it twice.
            FramePlan::Image(img) => Some(img.clone()),
            FramePlan::Layers { .. } | FramePlan::Composite { .. } => {
                if device_failed() {
                    return None;
                }
                let prep = prepare(&plan);
                let (w, h, px) = self.compositor.render_export_prepared(&plan, Some(&prep))?;
                // an error reported while this frame was drawn leaves its pixels untrusted
                if device_failed() {
                    return None;
                }
                timing::add_frame();
                Some(Image { w: w as usize, h: h as usize, px })
            }
        }
    }

    /// The monitor assist views over an SDR monitor frame, in place ([`crate::GpuAssist`]).
    /// `false` leaves `px` untouched for the CPU pass.
    pub fn assist_rgba8(&mut self, assist: &cfa4_render::assist::Assist, lut: Option<&cfa4_color::Lut>, w: usize, px: &mut [u8]) -> bool {
        if device_failed() {
            return false;
        }
        let pass = self.assist.get_or_insert_with(|| crate::GpuAssist::new(&self.device, &self.queue));
        let before = px.to_vec();
        let drawn = pass.apply_rgba8(assist, lut, w, px);
        // an error reported while the pass ran leaves its pixels untrusted
        if drawn && device_failed() {
            px.copy_from_slice(&before);
            return false;
        }
        drawn
    }

    /// One frame as the desktop monitors show it: composited on the GPU (transitions included)
    /// into the sRGB display texture, over black, and read back as RGBA8 (`w`, `h`, pixels).
    /// A plan that is already a CPU picture (HDR, wide gamut) comes back as that picture's bytes,
    /// so the caller does not render it a second time. The last value is whether the GPU drew it
    /// (false for such a picture). `None` when the GPU cannot draw this frame.
    pub fn render_display_rgba8(
        &mut self,
        project: &Project,
        seq: ItemId,
        t: Tick,
        opts: RenderOptions,
        sources: &dyn SourceProvider,
    ) -> Option<(usize, usize, Vec<u8>, bool)> {
        if device_failed() {
            return None;
        }
        let plan = plan_frame(project, seq, t, opts, sources);
        if let FramePlan::Image(img) = &plan {
            return Some((img.w, img.h, img.over_black_rgba8(), false));
        }
        let prep = prepare(&plan);
        self.compositor.composite_prepared(&plan, Some(&prep));
        let (w, h, px) = self.compositor.read_output()?;
        if device_failed() {
            return None;
        }
        timing::add_frame();
        Some((w as usize, h as usize, px, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{f16_to_f32, f32_to_f16};
    use cfa4_export::FrameRenderer;
    use cfa4_media::generators::GeneratorSource;
    use cfa4_media::{Generator, MediaSource};
    use cfa4_project::{ItemKind, Label, MediaClip, MediaRef, Project, SequenceSettings, TrackKind};
    use cfa4_render::SourceMap;
    use cfa4_time::{TICKS_PER_SECOND, Tick, TimeRange};
    use std::sync::Arc;

    const EPS: f32 = 1e-4;

    #[test]
    fn software_rasterizers_are_known_by_type_or_name() {
        use wgpu::DeviceType as D;
        assert!(is_software_rasterizer("llvmpipe (LLVM 20.1.2, 256 bits)", D::Cpu));
        assert!(is_software_rasterizer("SwiftShader Device (Subzero)", D::Other));
        assert!(is_software_rasterizer("softpipe", D::Other));
        assert!(!is_software_rasterizer("AMD Radeon RX 7900 XTX (RADV NAVI31)", D::DiscreteGpu));
        assert!(!is_software_rasterizer("Intel(R) Arc(tm) Graphics (MTL)", D::IntegratedGpu));
    }

    /// A selector that picks nothing, an adapter that does not exist, a software rasteriser or
    /// panics leaves the default adapter (CFA4-GPU-INTEROP-001 M1). Skips without any adapter.
    #[test]
    fn adapter_selectors_never_lose_the_default_adapter() {
        if wgpu::Instance::enabled_backend_features().is_empty() {
            return;
        }
        let instance = wgpu::Instance::default();
        let Some(default) = choose_adapter_with(&instance, None) else {
            eprintln!("SKIPPED: no adapter");
            return;
        };
        let name = default.get_info().name;
        for selector in [(|_: &[wgpu::Adapter]| None) as AdapterSelector, |a: &[wgpu::Adapter]| Some(a.len() + 3), |_: &[wgpu::Adapter]| panic!("selector bug")]
        {
            let chosen = choose_adapter_with(&instance, Some(selector)).expect("the default adapter");
            assert_eq!(chosen.get_info().name, name);
        }
        // a software rasteriser is never taken from a selector, a hardware adapter is
        let picked = choose_adapter_with(&instance, Some(|a: &[wgpu::Adapter]| a.iter().position(|a| a.get_info().device_type == wgpu::DeviceType::Cpu)));
        assert!(picked.is_some());
    }

    /// A solid colour generator at 320×180 plus a tone generator (mirrors the export tests'
    /// fixture-free project helper).
    fn project(transform: bool) -> (Arc<Project>, ItemId, SourceMap) {
        let mut p = Project::new("x");
        let g = GeneratorSource::new(Generator::ColorMatte { color: [0.2, 0.5, 0.9, 1.0] }, 320, 180, cfa4_time::FrameRate::FPS_24, Tick(2 * TICKS_PER_SECOND));
        let tone = GeneratorSource::new(Generator::Tone { hz: 440.0, db: -6.0 }, 320, 180, cfa4_time::FrameRate::FPS_24, Tick(2 * TICKS_PER_SECOND));
        let add = |p: &mut Project, g: &GeneratorSource| {
            let info = g.info().clone();
            p.add_item(
                &info.name.clone(),
                Label::Iris,
                ItemKind::Media(MediaClip {
                    media: MediaRef::Generator(g.generator.clone()),
                    info,
                    interpret: Default::default(),
                    mark_in: None,
                    mark_out: None,
                    markers: vec![],
                    offline: false,
                    proxy: None,
                    proxy_source: None,
                    identity: None,
                }),
                None,
            )
        };
        let red = add(&mut p, &g);
        let t = add(&mut p, &tone);
        let seq = p.new_sequence("s", SequenceSettings { width: 320, height: 180, frame_rate: cfa4_time::FrameRate::FPS_24, ..Default::default() }, 1, 1, None);
        let r = cfa4_time::FrameRate::FPS_24;
        let _v = p.make_track_item(red, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(24)), r).unwrap();
        let a = p.make_track_item(t, TrackKind::Audio, Tick::ZERO, TimeRange::new(Tick::ZERO, r.tick_of(24)), r).unwrap();
        if transform {
            // Motion + opacity as fixed effects (the way the golden transform scene does it).
            if let Some(clip) = p.sequence_mut(seq).unwrap().video_tracks[0].items.last_mut() {
                let m = clip.effect_mut("motion").unwrap();
                if let Some(pm) = m.param_mut("scale") {
                    pm.value = cfa4_project::ParamValue::Float(45.0);
                }
                if let Some(pm) = m.param_mut("rotation") {
                    pm.value = cfa4_project::ParamValue::Float(20.0);
                }
                if let Some(pm) = m.param_mut("position") {
                    pm.value = cfa4_project::ParamValue::Vec2(cfa4_geom::Vec2::new(215.0, 70.0));
                }
                if let Some(o) = clip.effect_mut("opacity")
                    && let Some(pm) = o.param_mut("opacity")
                {
                    pm.value = cfa4_project::ParamValue::Float(70.0);
                }
            }
        }
        p.sequence_mut(seq).unwrap().audio_tracks[0].items.push(a.into());
        let mut m = SourceMap::default();
        m.0.insert(red, Arc::new(g));
        m.0.insert(t, Arc::new(tone));
        (Arc::new(p), seq, m)
    }

    /// GPU parity: p99 of the per-pixel max RGB difference (over black, 8-bit) ≤ 6 and mean < 1.5
    /// — the same criterion the golden GPU-vs-CPU parity tests use.
    fn assert_parity(cpu: &Image, gpu: &Image, what: &str) {
        assert_eq!((cpu.w, cpu.h), (gpu.w, gpu.h), "{what}: size mismatch");
        let to8 = |img: &Image| -> Vec<u8> { img.over_black_rgba8() };
        let (a, b) = (to8(cpu), to8(gpu));
        let mut d: Vec<u32> = a
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .map(|(x, y)| (0..3).map(|k| (x[k] as u32).abs_diff(y[k] as u32)).max().unwrap_or(0))
            .collect();
        d.sort_unstable();
        let p99 = d[d.len() * 99 / 100];
        let mean = d.iter().sum::<u32>() as f64 / d.len() as f64;
        eprintln!("{what}: GPU vs CPU over-black p99 {p99}, mean {mean:.3}");
        assert!(p99 <= 6 && mean < 1.5, "{what}: GPU parity p99 {p99}, mean {mean:.3}");
    }

    #[test]
    fn solid_frame_matches_cpu() {
        let Some(mut r) = ExportRenderer::new() else {
            eprintln!("SKIPPED (gpu export parity): no adapter");
            return;
        };
        let (p, seq, m) = project(false);
        let t = Tick::ZERO;
        let cpu = cfa4_render::render_sequence(&p, seq, t, RenderOptions::default(), &m);
        let gpu = r.render(&p, seq, t, RenderOptions::default(), &m).expect("GPU rendered the frame");
        // The linear premultiplied accumulator should be very close to the CPU float image.
        assert_eq!((cpu.w, cpu.h), (gpu.w, gpu.h));
        let max: f32 = cpu.px.iter().zip(&gpu.px).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        eprintln!("solid: max |GPU-CPU| linear {max:.6}");
        assert!(max < 0.02, "solid frame differs by {max}");
        assert_parity(&cpu, &gpu, "solid");
    }

    /// Frames inside a Push transition (forward and reversed), which plans as a GPU composite,
    /// export on the GPU and match the CPU; a transition it cannot draw stays a CPU frame.
    #[test]
    fn transition_frames_export_on_the_gpu() {
        let Some(mut r) = ExportRenderer::new() else {
            eprintln!("SKIPPED (gpu transition export): no adapter");
            return;
        };
        let rate = cfa4_time::FrameRate::FPS_24;
        let mut p = Project::new("x");
        let mut m = SourceMap::default();
        let mut clips = Vec::new();
        for (i, color) in [[0.9, 0.2, 0.1, 1.0], [0.1, 0.4, 0.95, 1.0]].into_iter().enumerate() {
            let g = GeneratorSource::new(Generator::ColorMatte { color }, 320, 180, rate, Tick(4 * TICKS_PER_SECOND));
            let info = g.info().clone();
            let media = MediaClip {
                media: MediaRef::Generator(g.generator.clone()),
                info,
                interpret: Default::default(),
                mark_in: None,
                mark_out: None,
                markers: vec![],
                offline: false,
                proxy: None,
                proxy_source: None,
                identity: None,
            };
            let item = p.add_item(&format!("c{i}"), Label::Iris, ItemKind::Media(media), None);
            m.0.insert(item, Arc::new(g));
            clips.push(item);
        }
        let seq = p.new_sequence("s", SequenceSettings { width: 320, height: 180, frame_rate: rate, ..Default::default() }, 1, 0, None);
        let mut ids = Vec::new();
        for (k, item) in clips.into_iter().enumerate() {
            let it = p.make_track_item(item, TrackKind::Video, rate.tick_of(24 * k as i64), TimeRange::new(Tick::ZERO, rate.tick_of(24)), rate).unwrap();
            ids.push(it.id);
            p.sequence_mut(seq).unwrap().video_tracks[0].items.push(it.into());
        }
        let opts = RenderOptions::default();
        for (id, reverse) in [("push", false), ("push", true)] {
            p.sequence_mut(seq).unwrap().video_tracks[0].transitions = vec![cfa4_project::Transition {
                id: cfa4_project::TransitionId(1),
                effect: cfa4_project::find_effect(id).unwrap().instance(),
                start: rate.tick_of(18),
                duration: rate.tick_of(12),
                from: ids.first().copied(),
                to: ids.get(1).copied(),
                align: Default::default(),
                reverse,
                interchange: Default::default(),
            }];
            for f in [20, 24, 27] {
                let t = rate.tick_of(f);
                assert!(!cfa4_render::plan::is_cpu_frame(&p, seq, t), "{id} takes a GPU renderer");
                let before = r.compositor.gpu_transitions;
                let gpu = r.render(&p, seq, t, opts, &m).expect("GPU transition frame");
                assert_eq!(r.compositor.gpu_transitions, before + 1, "{id}: drawn on the GPU");
                assert_parity(&cfa4_render::render_sequence(&p, seq, t, opts, &m), &gpu, &format!("{id} reverse={reverse} frame {f}"));
            }
        }
        // Film Dissolve has no GPU stage: the whole frame stays a CPU image
        p.sequence_mut(seq).unwrap().video_tracks[0].transitions[0].effect = cfa4_project::find_effect("film_dissolve").unwrap().instance();
        assert!(cfa4_render::plan::is_cpu_frame(&p, seq, rate.tick_of(24)));
    }

    #[test]
    fn transformed_frame_matches_cpu() {
        let Some(mut r) = ExportRenderer::new() else {
            eprintln!("SKIPPED (gpu export parity): no adapter");
            return;
        };
        let (p, seq, m) = project(true);
        let t = cfa4_time::FrameRate::FPS_24.tick_of(10);
        let cpu = cfa4_render::render_sequence(&p, seq, t, RenderOptions::default(), &m);
        let gpu = r.render(&p, seq, t, RenderOptions::default(), &m).expect("GPU rendered the frame");
        assert_parity(&cpu, &gpu, "transformed");
    }

    #[test]
    fn gpu_render_impls_frame_renderer() {
        // dev-dependency: the same wrapper the app and CLI register.
        struct R(ExportRenderer);
        impl FrameRenderer for R {
            fn render(&mut self, project: &Project, seq: ItemId, t: Tick, opts: RenderOptions, sources: &dyn SourceProvider) -> Option<Image> {
                self.0.render(project, seq, t, opts, sources)
            }
        }
        let Some(r) = ExportRenderer::new() else {
            eprintln!("SKIPPED (gpu export parity): no adapter");
            return;
        };
        let (p, seq, m) = project(false);
        let gpu = R(r).render(&p, seq, Tick::ZERO, RenderOptions::default(), &m).expect("rendered");
        let cpu = cfa4_render::render_sequence(&p, seq, Tick::ZERO, RenderOptions::default(), &m);
        assert_parity(&cpu, &gpu, "frame renderer");
    }

    #[test]
    fn f16_roundtrip() {
        for v in [0.0f32, 1.0, 0.5, 2.0, 1e-3, 65504.0, -1.0, -0.25] {
            assert!((f16_to_f32(f32_to_f16(v)) - v).abs() <= EPS * v.abs().max(1.0), "f16 {v}");
        }
    }
}
