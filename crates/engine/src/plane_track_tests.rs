use serde_json::{Value, json};

use crate::masks_tests::{tracking_session, truth};
use cfa4_geom::Vec2;

/// The corners of the square inside the disc (object coordinates ±`h`), at frame `k`.
fn square_at(k: f64, h: f64) -> Vec<[f64; 2]> {
    [(-h, -h), (h, -h), (h, h), (-h, h)].iter().map(|&(x, y)| truth(k).apply(Vec2::new(x, y))).map(|p| [p.x, p.y]).collect()
}

#[test]
fn a_plane_inside_the_moving_disc_is_followed_through_its_motion() {
    let (mut s, _) = tracking_session();
    let r = s.execute("tracking.plane", json!({"corners": square_at(10.0, 40.0), "frame": 10, "frames": 8, "wait": true})).unwrap();
    let job = r["job"].as_u64().unwrap();
    let res = s.execute("tracking.planeResult", json!({"job": job})).unwrap();
    assert_eq!(res["finished"], true);
    let frames = res["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 9, "the start and eight tracked frames: {res}");
    let mut worst = 0.0f64;
    for (i, f) in frames.iter().enumerate() {
        let want = square_at(10.0 + i as f64, 40.0);
        let got = f["corners"].as_array().unwrap();
        for (g, w) in got.iter().zip(&want) {
            let (gx, gy) = (g[0].as_f64().unwrap(), g[1].as_f64().unwrap());
            worst = worst.max(((gx - w[0]).powi(2) + (gy - w[1]).powi(2)).sqrt());
        }
    }
    eprintln!("plane tracking: worst corner error {worst:.2} px");
    assert!(worst < 3.0, "worst corner error {worst} px");
    // tracking again backwards from the same place works too, and a job that is gone says so
    let r = s.execute("tracking.plane", json!({"corners": square_at(10.0, 40.0), "frame": 10, "frames": 4, "direction": "backward", "wait": true})).unwrap();
    let back = s.execute("tracking.planeResult", json!({"job": r["job"]})).unwrap();
    assert_eq!(back["frames"].as_array().unwrap().len(), 5);
    assert!(s.execute("tracking.planeResult", json!({"job": 99_999})).is_err());
}

#[test]
fn hostile_plane_parameters_are_errors_not_panics() {
    let (mut s, _) = tracking_session();
    let good = square_at(10.0, 40.0);
    // (no `corners` at all is valid: the middle of the picture, see the test below)
    let bad: Vec<Value> = vec![
        json!({"corners": 5}),
        json!({"corners": [[0, 0], [10, 0], [10, 10]]}),
        json!({"corners": [[0, 0], [10, 0], [10, 10], [0, "x"]]}),
        json!({"corners": [[0, 0], [10, 0], [10, 10], [0]]}),
        json!({"corners": [[0, 0], [1e300, 0], [1e300, 1e300], [0, 1e300]]}),
        json!({"corners": [[0, 0], [10, 0], [0, 10], [10, 10]]}),
        json!({"corners": [[0, 0], [1, 0], [1, 1], [0, 1]]}),
        json!({"corners": [[5, 5], [5, 5], [5, 5], [5, 5]]}),
        json!({"corners": good, "direction": "sideways"}),
        json!({"corners": good, "frames": "many"}),
        json!({"corners": good, "frames": 0, "frame": 10}),
        json!({"corners": good, "clip": 987_654}),
    ];
    for p in bad {
        assert!(s.execute("tracking.plane", p.clone()).is_err(), "should be refused: {p}");
    }
    assert!(s.execute("tracking.planeResult", json!({})).is_err());
    assert!(s.execute("tracking.planeResult", json!({"job": "x"})).is_err());
    assert!(s.plane_tracks.is_empty(), "nothing started");
}

#[test]
fn a_plane_on_the_still_background_stays_where_it_is() {
    // the background does not move, so neither may the corners (no drift, no invented motion)
    let (mut s, _) = tracking_session();
    let r = s.execute("tracking.plane", json!({"corners": [[240, 20], [300, 20], [300, 70], [240, 70]], "frame": 0, "frames": 5, "wait": true})).unwrap();
    let res = s.execute("tracking.planeResult", json!({"job": r["job"]})).unwrap();
    let frames = res["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 6, "{res}");
    for f in frames {
        for (g, w) in f["corners"].as_array().unwrap().iter().zip([[240.0, 20.0], [300.0, 20.0], [300.0, 70.0], [240.0, 70.0]]) {
            assert!((g[0].as_f64().unwrap() - w[0]).abs() < 0.5 && (g[1].as_f64().unwrap() - w[1]).abs() < 0.5, "{g} vs {w:?}");
        }
    }
}

/// Without `corners` the middle half of the picture is followed (the Qt buttons of the Motion
/// effect have no outline to give); a bad `corners` value is still an error, not the default.
#[test]
fn without_corners_the_middle_of_the_picture_is_followed() {
    let (mut s, _) = tracking_session();
    let r = s.execute("tracking.plane", json!({"frame": 0, "frames": 2, "wait": true})).unwrap();
    let job = r["job"].as_u64().unwrap();
    let got = s.execute("tracking.planeResult", json!({"job": job})).unwrap();
    let first = got["frames"][0]["corners"].as_array().unwrap().clone();
    assert_eq!(first, vec![json!([80.0, 60.0]), json!([240.0, 60.0]), json!([240.0, 180.0]), json!([80.0, 180.0])]);
    // an explicit but wrong value is refused, never replaced by the default
    for bad in [json!(5), json!([[0, 0], [10, 0], [10, 10]]), json!("x")] {
        assert!(s.execute("tracking.plane", json!({"corners": bad, "frame": 0, "frames": 2, "wait": true})).is_err());
    }
}
