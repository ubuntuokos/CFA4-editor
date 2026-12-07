//! The parameters of `redline.*`; running REDline itself is tested in `cfa4-redline` against a
//! fake REDline.

use serde_json::json;

use super::*;

#[test]
fn params_map_onto_the_job() {
    let j = job_from_params(
        "redline.import",
        &json!({"clip": "/c/a.R3D", "output": "/o", "format": "dpx", "res": 4, "start": 10, "frames": 5, "useLook": true, "cpuOnly": false, "timeoutSecs": 90}),
    )
    .unwrap();
    assert_eq!((j.format, j.res, j.start, j.frames, j.use_look, j.cpu_only), (Format::Dpx, 4, 10, Some(5), true, false));
    assert_eq!(j.timeout, Some(Duration::from_secs(90)));
    let d = job_from_params("redline.import", &json!({"clip": "/c/a.R3D", "output": "/o"})).unwrap();
    assert_eq!((d.format, d.res, d.start, d.frames, d.use_look, d.cpu_only), (Format::Exr, 1, 0, None, false, true));
}

#[test]
fn bad_params_are_refused() {
    let c = "redline.import";
    for p in [
        json!({"output": "/o"}),
        json!({"clip": "/c"}),
        json!({"clip": 4, "output": "/o"}),
        json!({"clip": "/c", "output": "/o", "format": "png"}),
        json!({"clip": "/c", "output": "/o", "res": 5}),
        json!({"clip": "/c", "output": "/o", "res": 300}),
        json!({"clip": "/c", "output": "/o", "frames": 0}),
        json!({"clip": "/c", "output": "/o", "frames": -1}),
        json!({"clip": "/c", "output": "/o", "useLook": "yes"}),
    ] {
        assert!(job_from_params(c, &p).is_err(), "{p}");
    }
}

#[test]
fn one_folder_is_held_by_one_job() {
    let d = std::env::temp_dir().join("cfa4-redline-claim-test");
    let a = DirClaim::take("redline.import", &d).unwrap();
    assert!(DirClaim::take("redline.import", &d).is_err());
    drop(a);
    assert!(DirClaim::take("redline.import", &d).is_ok());
}
