//! AI patches and the AI brush of the Paint effect (CFA4-IMAGE-INTELLIGENCE-001 K5).

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use cfa4_geom::Affine;
use cfa4_project::paint::{CloneSource, CloneTime, PAINT_VERSION, PaintBrush, PaintData, PaintPatch, PaintPoint, PaintStroke, PaintTool};
use cfa4_project::{EffectInstance, ItemId};
use cfa4_time::Tick;

use super::patch;
use crate::Image;
use crate::effects::FxCtx;
use crate::vfx::FxEnv;

const W: usize = 64;
const H: usize = 32;

/// One folder for the whole test binary: files are named by their content.
fn folder() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("cfa4-paint-patch-{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("temp folder");
        d
    });
    patch::set_patch_dir(Some(dir.clone()));
    dir.clone()
}

/// An 8×8 white patch whose right half is transparent (outside the mask). `tag` makes each
/// test's file its own.
fn white_half(tag: u8) -> PaintPatch {
    let mut png = Vec::new();
    let img = image::RgbaImage::from_fn(8, 8, |x, _| if x < 4 { image::Rgba([255, 255, 255, 255]) } else { image::Rgba([tag, 0, 0, 0]) });
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).expect("png");
    let sha256 = patch::hash(&png);
    let file = patch::file_of(&folder(), &sha256).expect("hash");
    std::fs::write(file, &png).expect("patch file");
    PaintPatch { sha256, width: 8, height: 8, x: 10.0, y: 10.0, model: "test".into(), model_version: "1".into(), settings: String::new() }
}

fn ramp() -> Image {
    let mut img = Image::new(W, H);
    for (i, p) in img.px.chunks_exact_mut(4).enumerate() {
        p.copy_from_slice(&[(i % W) as f32 / 64.0, (i / W) as f32 / 32.0, 0.25, 1.0]);
    }
    img
}

fn stroke(tool: PaintTool) -> PaintStroke {
    PaintStroke {
        id: 1,
        tool,
        brush: PaintBrush { size: 40.0, hardness: 1.0, spacing: 0.1, ..PaintBrush::default() },
        points: Vec::new(),
        range: None,
        clone: None,
        enabled: true,
        symmetry: None,
        patch: None,
    }
}

fn patch_stroke(p: PaintPatch, opacity: f32) -> PaintStroke {
    let mut s = stroke(PaintTool::Patch);
    s.brush.opacity = opacity;
    s.patch = Some(Box::new(p));
    s
}

fn run(strokes: Vec<PaintStroke>, img: &Image, scale: f32, env: Option<&dyn FxEnv>) -> Image {
    let mut e = cfa4_project::find_effect("paint").map(|d| d.instance()).expect("paint is registered");
    e.paint = Some(Arc::new(PaintData { version: PAINT_VERSION, next_id: 9, strokes: strokes.into_iter().map(Arc::new).collect() }));
    let mut out = img.clone();
    let cx = FxCtx {
        t: Tick::ZERO,
        px_scale: scale,
        mask_scale: scale,
        seconds: 0.0,
        timecode: "",
        clip_name: "clip",
        project: None,
        env,
        frame_rate: 25.0,
        working: cfa4_color::WorkingSpace::Rec709,
    };
    crate::effects::apply(&mut out, &e, &cx);
    out
}

#[test]
fn a_patch_changes_only_the_pixels_under_its_mask() {
    let img = ramp();
    let out = run(vec![patch_stroke(white_half(1), 1.0)], &img, 1.0, None);
    for y in 0..H {
        for x in 0..W {
            let inside = (10..14).contains(&x) && (10..18).contains(&y);
            let want = if inside { [1.0; 4] } else { img.get(x, y) };
            assert_eq!(out.get(x, y), want, "pixel {x},{y}");
        }
    }
}

#[test]
fn opacity_mixes_and_a_reduced_render_places_the_patch() {
    let img = ramp();
    let half = run(vec![patch_stroke(white_half(2), 0.5)], &img, 1.0, None);
    assert!((half.get(11, 11)[2] - 0.625).abs() < 1e-3, "{:?}", half.get(11, 11));
    let small = run(vec![patch_stroke(white_half(2), 1.0)], &img, 0.5, None);
    assert_eq!(small.get(5, 5), [1.0; 4]);
    assert_eq!(small.get(20, 5), img.get(20, 5));
}

#[test]
fn erasing_a_patch_brings_back_the_input_bit_for_bit() {
    let img = ramp();
    let mut erase = stroke(PaintTool::Erase);
    erase.points = vec![PaintPoint { x: 12.0, y: 14.0, pressure: 1.0, time: Tick::ZERO }];
    assert_eq!(run(vec![patch_stroke(white_half(3), 1.0), erase], &img, 1.0, None), img);
    let mut off = patch_stroke(white_half(3), 1.0);
    off.enabled = false;
    assert_eq!(run(vec![off], &img, 1.0, None), img);
}

#[test]
fn a_missing_or_altered_patch_file_paints_nothing() {
    let img = ramp();
    let p = white_half(4);
    let file = patch::file_of(&folder(), &p.sha256).expect("hash");
    std::fs::write(&file, b"\x89PNG not the same").expect("overwrite");
    assert_eq!(run(vec![patch_stroke(p.clone(), 1.0)], &img, 1.0, None), img);
    std::fs::remove_file(&file).expect("remove");
    assert_eq!(run(vec![patch_stroke(p.clone(), 1.0)], &img, 1.0, None), img);
    let mut bad = p;
    bad.sha256 = "../../etc/passwd".into();
    assert_eq!(run(vec![patch_stroke(bad, 1.0)], &img, 1.0, None), img);
}

struct Other(Image);
impl FxEnv for Other {
    fn media_frame(&self, media: ItemId, _: CloneTime, _: &EffectInstance) -> Option<Image> {
        (media == ItemId(7)).then(|| self.0.clone())
    }
    fn frame(&self, _: f64, _: &EffectInstance) -> Option<Image> {
        None
    }
    fn source_frame(&self, _: f64, _: f32) -> Option<Image> {
        None
    }
    fn track(&self, _: usize) -> Option<Image> {
        None
    }
    fn layer_to_output(&self) -> Affine {
        Affine::IDENTITY
    }
    fn clip_seconds(&self) -> f64 {
        1.0
    }
    fn clip_offset(&self) -> f64 {
        0.0
    }
    fn frame_rate(&self) -> f64 {
        25.0
    }
    fn media_timecode(&self) -> String {
        String::new()
    }
    fn file_name(&self) -> String {
        String::new()
    }
    fn sequence_name(&self) -> String {
        String::new()
    }
    fn sequence_size(&self) -> (u32, u32) {
        (W as u32, H as u32)
    }
    fn source_size(&self) -> (u32, u32) {
        (W as u32, H as u32)
    }
    fn clip_key(&self) -> u64 {
        0
    }
}

#[test]
fn the_ai_brush_brings_in_the_other_picture_only_where_painted() {
    let img = ramp();
    let env = Other(Image::filled(W, H, [0.5, 0.75, 1.0, 1.0]));
    let mut s = stroke(PaintTool::Clone);
    s.brush.size = 8.0;
    s.points = vec![PaintPoint { x: 20.0, y: 16.0, pressure: 1.0, time: Tick::ZERO }];
    let at = [20.0, 16.0];
    s.clone = Some(CloneSource {
        anchor: at,
        source: at,
        scale: 1.0,
        rotation: 0.0,
        mirror: false,
        time: CloneTime::Same,
        include_strokes: false,
        media: Some(ItemId(7)),
    });
    let out = run(vec![s.clone()], &img, 1.0, Some(&env));
    assert_eq!(out.get(20, 16), [0.5, 0.75, 1.0, 1.0]);
    assert_eq!(out.get(40, 16), img.get(40, 16));
    // an item that is gone paints nothing
    if let Some(c) = s.clone.as_mut() {
        c.media = Some(ItemId(8));
    }
    assert_eq!(run(vec![s], &img, 1.0, Some(&env)), img);
}
