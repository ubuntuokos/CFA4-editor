use super::*;
use cfa4_model3d::{AnimationTracks, Camera, Format, IDENTITY, Interpolation, MeshInfo, Node, NodeTrack, Scene3d, TrackPath};

fn node(mesh: Option<usize>, camera: Option<usize>, tx: f64) -> Node {
    let mut m = IDENTITY;
    m[12] = tx;
    Node { name: "n".into(), parent: None, matrix: m, mesh, camera }
}

fn tri_mesh(p: [[f32; 3]; 3]) -> MeshGeometry {
    MeshGeometry { positions: p.to_vec(), indices: vec![0, 1, 2] }
}

fn scene(nodes: Vec<Node>, meshes: Vec<MeshGeometry>, cameras: usize) -> SceneGeometry {
    let mut s = Scene3d {
        format: Format::Gltf,
        nodes,
        meshes: Vec::new(),
        cameras: Vec::new(),
        animations: Vec::new(),
        materials: 0,
        dependencies: Vec::new(),
        unsupported: Vec::new(),
        copyright: None,
    };
    for (i, m) in meshes.iter().enumerate() {
        s.meshes.push(MeshInfo { name: format!("m{i}"), vertices: m.positions.len() as u64, triangles: (m.indices.len() / 3) as u64, bounds: None });
    }
    for i in 0..cameras {
        s.cameras.push(Camera {
            name: format!("c{i}"),
            projection: Projection::Perspective { yfov: std::f64::consts::FRAC_PI_2, aspect: None, znear: 0.1, zfar: None },
        });
    }
    SceneGeometry { scene: s, meshes, animations: Vec::new() }
}

/// A camera at the origin looking down -Z with a 90° field of view: with a square picture, NDC = x / -z.
fn cam90() -> CameraSetup {
    CameraSetup { world: IDENTITY, projection: Projection::Perspective { yfov: std::f64::consts::FRAC_PI_2, aspect: None, znear: 0.1, zfar: None } }
}

fn alpha(img: &Image, x: usize, y: usize) -> f32 {
    img.px[(y * img.w + x) * 4 + 3]
}

fn covered(img: &Image) -> usize {
    (0..img.w * img.h).filter(|i| img.px[i * 4 + 3] > 0.0).count()
}

fn render(g: &SceneGeometry, cam: &CameraSetup, anim: Option<(usize, f64)>) -> Image {
    render_scene(g, cam, anim, 100, 100, &Raster3dLimits::default()).unwrap()
}

#[test]
fn a_triangle_covers_the_expected_pixels() {
    // z = -1: the picture shows x, y in [-1, 1]; the triangle is the lower half of that, apex at the top centre
    let g = scene(vec![node(Some(0), None, 0.0)], vec![tri_mesh([[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [0.0, 1.0, -1.0]])], 0);
    let img = render(&g, &cam90(), None);
    assert_eq!(alpha(&img, 50, 70), 1.0, "inside, below the middle");
    assert_eq!(alpha(&img, 50, 5), 1.0, "near the apex at the top centre");
    assert_eq!(alpha(&img, 2, 2), 0.0, "the top left corner is outside");
    assert_eq!(alpha(&img, 97, 2), 0.0, "the top right corner is outside");
    assert_eq!(alpha(&img, 2, 97), 1.0, "the bottom left is inside");
    // half the picture: the triangle's area is half of the square
    let n = covered(&img);
    assert!((4900..=5100).contains(&n), "covered {n}");
    // flat grey, premultiplied, lit: all channels equal and between ambient and the base grey
    let p = &img.px[(70 * 100 + 50) * 4..(70 * 100 + 50) * 4 + 4];
    assert!(p[0] == p[1] && p[1] == p[2] && p[0] > 0.1 && p[0] <= 0.8, "{p:?}");
    // deterministic
    assert_eq!(img, render(&g, &cam90(), None));
}

#[test]
fn the_nearer_triangle_wins_whatever_the_order() {
    let far = tri_mesh([[-2.0, -2.0, -4.0], [2.0, -2.0, -4.0], [0.0, 2.0, -4.0]]);
    // the near one is tilted, so it is lit differently from the far one
    let near = tri_mesh([[-1.0, -1.0, -2.0], [1.0, -1.0, -2.5], [0.0, 1.0, -2.0]]);
    let a = scene(vec![node(Some(0), None, 0.0), node(Some(1), None, 0.0)], vec![far.clone(), near.clone()], 0);
    let b = scene(vec![node(Some(1), None, 0.0), node(Some(0), None, 0.0)], vec![far.clone(), near.clone()], 0);
    let only_near = scene(vec![node(Some(1), None, 0.0)], vec![far, near], 0);
    let (ia, ib, io) = (render(&a, &cam90(), None), render(&b, &cam90(), None), render(&only_near, &cam90(), None));
    assert_eq!(ia, ib, "draw order does not matter");
    let i = (50 * 100 + 50) * 4;
    assert_eq!(&ia.px[i..i + 4], &io.px[i..i + 4], "the near triangle is what shows at the middle");
}

#[test]
fn camera_and_animation_time_change_the_picture() {
    let mut g = scene(vec![node(Some(0), None, 0.0)], vec![tri_mesh([[-1.0, -1.0, -3.0], [1.0, -1.0, -3.0], [0.0, 1.0, -3.0]])], 0);
    let base = render(&g, &cam90(), None);
    let mut moved = cam90();
    moved.world[12] = 1.5; // the camera moves right: the triangle moves left in the picture
    let right = render(&g, &moved, None);
    assert_ne!(base, right);
    let col = |img: &Image| (0..img.w).filter(|&x| (0..img.h).any(|y| alpha(img, x, y) > 0.0)).fold((usize::MAX, 0), |(lo, hi), x| (lo.min(x), hi.max(x)));
    assert!(col(&right).1 < col(&base).1, "moved left");
    // animation: the node slides along x over two seconds
    g.animations.push(AnimationTracks {
        tracks: vec![NodeTrack {
            node: 0,
            path: TrackPath::Translation,
            interpolation: Interpolation::Linear,
            times: vec![0.0, 2.0],
            values: vec![[0.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0]],
        }],
    });
    let (t0, t1) = (render(&g, &cam90(), Some((0, 0.0))), render(&g, &cam90(), Some((0, 1.0))));
    assert_eq!(t0, base, "time 0 is the rest pose");
    assert_ne!(t0, t1);
    assert!(col(&t1).0 > col(&t0).0, "moved right");
    // a missing animation index leaves the rest pose
    assert_eq!(render(&g, &cam90(), Some((7, 1.0))), base);
}

#[test]
fn a_scene_without_a_camera_is_framed_and_a_scene_camera_is_used() {
    let m = tri_mesh([[100.0, 100.0, 100.0], [110.0, 100.0, 100.0], [105.0, 110.0, 100.0]]);
    let g = scene(vec![node(Some(0), None, 0.0)], vec![m.clone()], 0);
    let img = render_view(&g, None, None, 160, 90, &Raster3dLimits::default()).unwrap();
    let n = covered(&img);
    assert!(n > 200, "the default camera sees the mesh ({n})");
    assert_eq!(alpha(&img, 80, 45), 1.0, "centred");
    // with a camera node the camera's own pose decides: this one looks at nothing
    let mut cam_node = node(None, Some(0), 0.0);
    cam_node.matrix[14] = -500.0;
    let g2 = scene(vec![node(Some(0), None, 0.0), cam_node], vec![m], 1);
    assert_eq!(covered(&render_view(&g2, Some(0), None, 160, 90, &Raster3dLimits::default()).unwrap()), 0);
}

#[test]
fn hostile_input_is_an_error_or_an_empty_picture_never_a_panic() {
    let lim = Raster3dLimits::default();
    let empty = scene(vec![], vec![], 0);
    assert_eq!(covered(&render_view(&empty, None, None, 32, 32, &lim).unwrap()), 0);
    // not finite, out-of-range indices, degenerate and behind-the-camera triangles
    let nan = MeshGeometry {
        positions: vec![[f32::NAN, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 1.0, -1.0], [f32::INFINITY, 0.0, 0.0]],
        indices: vec![0, 1, 2, 9, 9, 9, 1, 2, 3, 1, 1, 1],
    };
    let g = scene(vec![node(Some(0), None, 0.0), node(Some(5), None, 0.0)], vec![nan], 0);
    assert_eq!(covered(&render(&g, &cam90(), None)), 0);
    let behind = scene(vec![node(Some(0), None, 0.0)], vec![tri_mesh([[-1.0, -1.0, 3.0], [1.0, -1.0, 3.0], [0.0, 1.0, 3.0]])], 0);
    assert_eq!(covered(&render(&behind, &cam90(), None)), 0, "behind the camera");
    // a triangle that crosses the near plane is clipped, not dropped or smeared
    let crossing = scene(vec![node(Some(0), None, 0.0)], vec![tri_mesh([[-1.0, -1.0, -2.0], [1.0, -1.0, -2.0], [0.0, 0.0, 5.0]])], 0);
    assert!(covered(&render(&crossing, &cam90(), None)) > 0);
    // sizes and limits
    let ok = scene(vec![node(Some(0), None, 0.0)], vec![tri_mesh([[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [0.0, 1.0, -1.0]])], 0);
    assert_eq!(render_scene(&ok, &cam90(), None, 0, 10, &lim), Err(Raster3dError::Size));
    assert_eq!(render_scene(&ok, &cam90(), None, usize::MAX, usize::MAX, &lim), Err(Raster3dError::Size));
    assert_eq!(render_scene(&ok, &cam90(), None, 5000, 5000, &lim), Err(Raster3dError::Size));
    assert_eq!(render_scene(&ok, &cam90(), None, 10, 10, &Raster3dLimits { max_triangles: 0, ..lim }), Err(Raster3dError::TooManyTriangles));
    let mut bad = cam90();
    bad.world = [0.0; 16];
    assert_eq!(render_scene(&ok, &bad, None, 10, 10, &lim), Err(Raster3dError::BadCamera));
    bad.world = [f64::NAN; 16];
    assert_eq!(render_scene(&ok, &bad, None, 10, 10, &lim), Err(Raster3dError::BadCamera));
    // a damaged lens falls back to a sane one
    let lens = CameraSetup { world: IDENTITY, projection: Projection::Perspective { yfov: f64::NAN, aspect: None, znear: -1.0, zfar: None } };
    assert!(render_scene(&ok, &lens, None, 10, 10, &lim).is_ok());
    let ortho = CameraSetup { world: IDENTITY, projection: Projection::Orthographic { xmag: 0.0, ymag: f64::NAN, znear: f64::NAN, zfar: 1.0 } };
    assert!(render_scene(&ok, &ortho, None, 10, 10, &lim).is_ok());
}

#[test]
fn an_orthographic_camera_draws_without_perspective() {
    let g = scene(vec![node(Some(0), None, 0.0)], vec![tri_mesh([[-1.0, -1.0, -5.0], [1.0, -1.0, -5.0], [0.0, 1.0, -5.0]])], 0);
    let ortho = CameraSetup { world: IDENTITY, projection: Projection::Orthographic { xmag: 1.0, ymag: 1.0, znear: 0.1, zfar: 100.0 } };
    let img = render(&g, &ortho, None);
    // the same size at any distance
    let mut far = g.clone();
    far.meshes[0].positions.iter_mut().for_each(|p| p[2] = -50.0);
    assert_eq!(covered(&img), covered(&render(&far, &ortho, None)));
    assert!((4900..=5100).contains(&covered(&img)));
}

/// R8.5 measurement (N-5): a 1080p picture of a 200 000-triangle sheet. Ignored by default (it is a
/// measurement, not a gate); run with `cargo test -p cfa4-render --release raster3d -- --ignored --nocapture`.
#[test]
#[ignore = "performance measurement"]
fn measure_1080p_with_200k_triangles() {
    let n = 316usize;
    let mut positions = Vec::with_capacity((n + 1) * (n + 1));
    for y in 0..=n {
        for x in 0..=n {
            positions.push([x as f32 / n as f32 * 4.0 - 2.0, y as f32 / n as f32 * 2.0 - 1.0, -3.0 - ((x + y) % 7) as f32 * 0.01]);
        }
    }
    let mut indices = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let i = (y * (n + 1) + x) as u32;
            let r = (n + 1) as u32;
            indices.extend([i, i + 1, i + r, i + 1, i + r + 1, i + r]);
        }
    }
    let g = scene(vec![node(Some(0), None, 0.0)], vec![MeshGeometry { positions, indices }], 0);
    let cam = cam90();
    let t = std::time::Instant::now();
    let img = render_scene(&g, &cam, None, 1920, 1080, &Raster3dLimits::default()).unwrap();
    println!("1080p, {} triangles: {:?}, {} pixels drawn", g.meshes[0].indices.len() / 3, t.elapsed(), covered(&img));
}
