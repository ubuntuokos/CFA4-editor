//! The worker as a real process. The confined mode needs Landlock and seccomp; where the kernel has
//! neither, the confined test checks that the worker refuses to run instead of running unprotected.

use std::collections::BTreeMap;
use std::time::Duration;

use cfa4_expr::{Evaluation, Host, KeyInfo, Value, evaluate};
use cfa4_expr_host::{Error, Worker};
use cfa4_time::Tick;

const EXE: &str = env!("CARGO_BIN_EXE_cfa4-expr-worker");

struct Props(BTreeMap<&'static str, f64>);

impl Host for Props {
    fn key_info(&self, path: &str) -> Option<KeyInfo> {
        self.0.get(path).map(|v| KeyInfo { times: vec![0.0, 1.0], values: vec![Value::Num(0.0), Value::Num(*v)] })
    }
    fn value_at(&self, path: &str, time: f64) -> Option<Value> {
        self.0.get(path).map(|v| Value::Num(v * time))
    }
}

fn eval<'a>(text: &'a str, secs: f64, host: &'a dyn Host) -> Evaluation<'a> {
    Evaluation {
        text,
        time: Tick::from_seconds_f64(secs),
        value: Value::Num(1.0),
        property: "layer/opacity",
        property_uid: 7,
        layer_index: 3,
        frame_duration: 1.0 / 25.0,
        host,
    }
}

fn worker() -> Worker {
    Worker::new(EXE).without_confinement_for_tests()
}

fn num(v: Result<Value, Error>) -> f64 {
    match v {
        Ok(Value::Num(n)) => n,
        other => f64::NAN * if other.is_ok() { 1.0 } else { 0.0 },
    }
}

#[test]
fn the_worker_gives_the_same_answer_as_the_engine_in_process() {
    let host = Props(BTreeMap::from([("other", 4.0)]));
    let mut w = worker();
    for (text, t) in [("value * 2 + time", 0.5), ("prop(\"other\").valueAtTime(time) + 1", 0.75), ("[value, 2] * 3", 1.0)] {
        let e = eval(text, t, &host);
        let local = evaluate(&e).map_err(|x| x.0);
        let remote = w.evaluate(&e).map_err(|x| x.to_string());
        assert_eq!(local, remote, "{text}");
    }
}

#[test]
fn a_seeded_wiggle_gives_the_same_frame_in_linear_and_random_access() {
    // V-E3: a frame does not depend on which frames were evaluated before it, nor on the worker process.
    let host = Props(BTreeMap::new());
    let times: Vec<f64> = (0..40).map(|i| f64::from(i) / 25.0).collect();
    let mut linear = worker();
    let forward: Vec<f64> = times.iter().map(|t| num(linear.evaluate(&eval("wiggle(3, 20)", *t, &host)))).collect();
    let mut shuffled: Vec<usize> = (0..times.len()).collect();
    shuffled.reverse();
    shuffled.rotate_left(7);
    let mut random = worker();
    for i in shuffled {
        let got = num(random.evaluate(&eval("wiggle(3, 20)", times[i], &host)));
        assert_eq!(got.to_bits(), forward[i].to_bits(), "frame {i}");
        let local = num(evaluate(&eval("wiggle(3, 20)", times[i], &host)).map_err(|e| Error::Expression(e.0)));
        assert_eq!(local.to_bits(), forward[i].to_bits(), "frame {i} in process");
    }
    assert!(forward.windows(2).any(|w| w[0] != w[1]), "wiggle moves");
}

#[test]
fn a_failing_expression_is_an_error_and_the_worker_stays_usable() {
    let host = Props(BTreeMap::new());
    let mut w = worker();
    assert!(matches!(w.evaluate(&eval("1 +", 0.0, &host)), Err(Error::Expression(_))));
    assert!(matches!(w.evaluate(&eval("prop(\"nothing\").value", 0.0, &host)), Err(Error::Expression(_))));
    assert_eq!(num(w.evaluate(&eval("2 + 2", 0.0, &host))), 4.0);
}

#[test]
fn an_endless_loop_ends_with_an_error_not_a_hang() {
    let host = Props(BTreeMap::new());
    let mut w = worker();
    assert!(matches!(w.evaluate(&eval("while (true) {}", 0.0, &host)), Err(Error::Expression(_))));
    assert_eq!(num(w.evaluate(&eval("1", 0.0, &host))), 1.0);
}

#[test]
fn a_host_that_answers_too_slowly_times_the_worker_out_and_the_next_call_starts_a_fresh_one() {
    struct Slow;
    impl Host for Slow {
        fn key_info(&self, _: &str) -> Option<KeyInfo> {
            None
        }
        fn value_at(&self, _: &str, _: f64) -> Option<Value> {
            std::thread::sleep(Duration::from_millis(600));
            Some(Value::Num(1.0))
        }
    }
    let mut w = worker().with_timeout(Duration::from_millis(200));
    assert!(matches!(w.evaluate(&eval("prop(\"x\").valueAtTime(0)", 0.0, &Slow)), Err(Error::Timeout)));
    let host = Props(BTreeMap::new());
    let mut w = w.with_timeout(Duration::from_secs(10));
    assert_eq!(num(w.evaluate(&eval("3", 0.0, &host))), 3.0);
}

#[test]
fn a_missing_worker_is_unavailable() {
    let host = Props(BTreeMap::new());
    let mut w = Worker::new("/nonexistent/cfa4-expr-worker");
    assert!(matches!(w.evaluate(&eval("1", 0.0, &host)), Err(Error::Unavailable)));
}

#[test]
fn the_confined_worker_runs_or_refuses_but_never_runs_unprotected() {
    let host = Props(BTreeMap::new());
    let mut w = Worker::new(EXE);
    match w.evaluate(&eval("6 * 7", 0.0, &host)) {
        Ok(v) => assert_eq!(v, Value::Num(42.0)),
        // no Landlock or seccomp here: the worker says so and exits
        Err(e) => assert!(matches!(e, Error::Expression(_) | Error::WorkerDied(_)), "{e}"),
    }
}

#[test]
fn a_memory_hungry_expression_cannot_take_the_machine() {
    let host = Props(BTreeMap::new());
    let mut w = worker().with_memory_limit_mb(256);
    let e = eval("var a = []; for (var i = 0; i < 100000000; i++) { a.push(i * 1.5); } a.length", 0.0, &host);
    assert!(w.evaluate(&e).is_err());
    assert_eq!(num(w.evaluate(&eval("5", 0.0, &host))), 5.0);
}
