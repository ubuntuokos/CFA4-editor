//! Detect faces in a raw RGB file: `probe MODEL.onnx FILE.rgb WIDTH HEIGHT`.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (Some(model), Some(file), Some(w), Some(h)) = (a.get(1), a.get(2), a.get(3).and_then(|v| v.parse().ok()), a.get(4).and_then(|v| v.parse().ok())) else {
        eprintln!("usage: probe MODEL.onnx FILE.rgb WIDTH HEIGHT");
        return;
    };
    let net = match cfa4_face::YuNet::from_file(std::path::Path::new(model)) {
        Ok(n) => n,
        Err(e) => return eprintln!("{e}"),
    };
    let rgb = std::fs::read(file).unwrap_or_default();
    let t = std::time::Instant::now();
    match net.detect(&rgb, w, h) {
        Ok(faces) => {
            println!("{} faces in {:?}", faces.len(), t.elapsed());
            for f in faces {
                println!("{f:?}");
            }
        }
        Err(e) => eprintln!("{e}"),
    }
}
