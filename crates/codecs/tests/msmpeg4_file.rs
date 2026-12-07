//! MS-MPEG4 v3 and v2 through the media source: the samples `avi+msmpeg4+ac3++testComplete.ac3.5.1.error.avi`
//! and `avi+msmpeg4v2+mp3++DA_11758d18afe.avi` from samples.ffmpeg.org (local only, saved as
//! `target/fixtures/fate/msmpeg4/ac3err.avi` and `DA_11758d18afe.avi`, never committed); skipped
//! without them. The decoder itself is checked against ffmpeg in
//! `crates/msmpeg4/tests/oracle.rs`.

#[test]
fn msmpeg4_avi_reads_through_the_media_source() {
    reads("ac3err.avi", "Microsoft MPEG-4 v3");
}

#[test]
fn msmpeg4v2_avi_reads_through_the_media_source() {
    reads("DA_11758d18afe.avi", "Microsoft MPEG-4 v2");
}

fn reads(name: &str, label: &str) {
    let root = cfa4_testkit::fixtures::fixtures_root();
    let path = root.join("fate/msmpeg4").join(name);
    if !path.exists() {
        eprintln!("no sample msmpeg4/{name}, skipping");
        return;
    }
    let src = cfa4_codecs::open_bytes(name, std::fs::read(&path).unwrap().into()).unwrap();
    let v = src.info().video.clone().unwrap();
    assert_eq!(v.codec.as_str(), label);
    let mut seen = Vec::new();
    for i in [0usize, 30, 7, 100, 3, 200] {
        let f = src.video_frame(cfa4_media::FrameRequest::full(v.frame_rate.tick_of(i as i64))).unwrap_or_else(|e| panic!("frame {i}: {e}"));
        let cfa4_frame::PixelData::Yuv8 { planes, chroma, .. } = &f.data else { panic!("YUV 8-bit frame") };
        let (w, h) = (v.width as usize, v.height as usize);
        assert_eq!((*chroma, planes[0].len(), planes[1].len()), (cfa4_frame::Chroma::C420, w * h, w.div_ceil(2) * h.div_ceil(2)));
        seen.push(planes[0].clone());
    }
    assert!(seen.iter().any(|p| p != &seen[0]), "every frame is the same");
}
