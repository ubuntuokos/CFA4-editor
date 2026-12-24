use serde_json::json;

use crate::Session;
use crate::masks_tests::tracking_session;

/// The renderer's progress counter is one per process: tests that analyse take turns.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn with_stabilizer() -> Session {
    let (mut s, _) = tracking_session();
    s.execute("effects.apply", json!({"effect": "warp_stabilizer"})).unwrap();
    s
}

fn job_result(s: &Session, id: u64) -> serde_json::Value {
    s.jobs.iter().find(|j| j.id == id).map(crate::Job::to_json).unwrap()
}

/// The analysis runs as a job, fills the renderer's progress and is finished with its frame count.
#[test]
fn analyze_runs_the_whole_clip_as_a_job() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = with_stabilizer();
    let r = s.execute("stabilizer.analyze", json!({"wait": true})).unwrap();
    let id = r["job"].as_u64().unwrap();
    assert_eq!(r["cancel"], "jobs.cancel");
    let j = job_result(&s, id);
    assert_eq!(j["finished"], true, "{j}");
    assert!(j["error"].is_null(), "{j}");
    let st = s.execute("stabilizer.status", json!({})).unwrap();
    // the renderer's counter is one per process, so analyses of other tests running beside this
    // one may move it: only its shape is checked (the render test pins the frame counts)
    assert!(st["total"].as_u64().unwrap() > 0, "{st}");
    assert!(j["result"]["frames"].as_u64().unwrap() > 0, "{j}");
}

/// `jobs.cancel` on a job that has already finished is harmless: the job stays finished, without an error.
#[test]
fn cancelling_a_finished_analysis_is_harmless() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = with_stabilizer();
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let r = s.execute("stabilizer.analyze", json!({"wait": true})).unwrap();
    assert_eq!(r["job"], id);
    s.execute("jobs.cancel", json!({"job": id})).unwrap();
    let j = job_result(&s, id);
    assert_eq!(j["finished"], true, "{j}");
    assert!(j["error"].is_null(), "{j}");
}

/// Hostile parameters are errors; nothing is started.
#[test]
fn analyze_refuses_what_it_cannot_do() {
    let (mut s, _) = tracking_session();
    assert!(s.execute("stabilizer.analyze", json!({})).is_err(), "no Warp Stabilizer on the clip");
    s.execute("effects.apply", json!({"effect": "warp_stabilizer"})).unwrap();
    for effect in [json!(-1), json!(99), json!("x"), json!(1.5), json!(u64::MAX), json!([0])] {
        assert!(s.execute("stabilizer.analyze", json!({"effect": effect})).is_err());
    }
    assert!(s.execute("stabilizer.analyze", json!({"clip": 999_999})).is_err());
    assert!(s.jobs.is_empty(), "nothing was started");
    let mut bare = Session::default();
    assert!(bare.execute("stabilizer.analyze", json!({})).is_err());
    assert!(bare.execute("stabilizer.status", json!({})).is_ok());
}
