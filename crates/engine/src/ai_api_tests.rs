use std::io::{Read, Write};

use super::*;
use crate::EngineError;

/// Sends one request on another thread while this one pumps, as the GUI does.
fn ask(s: &mut Session, port: u16, request: String, mut during: impl FnMut(&mut Session)) -> String {
    let client = std::thread::spawn(move || {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        c.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = c.read_to_string(&mut out);
        out
    });
    let began = Instant::now();
    while !client.is_finished() && began.elapsed() < Duration::from_secs(30) {
        during(s);
        std::thread::sleep(Duration::from_millis(20));
    }
    client.join().unwrap()
}

fn chat(port: u16, key: &str, extra: &str) -> String {
    let body = format!(r#"{{"model":"cfa4-local","messages":[{{"role":"user","content":"secret prompt"}}]{extra}}}"#);
    format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn open(s: &mut Session) -> (u16, String) {
    let challenge = s.execute_human("aiRuntime.api.enable", json!({})).unwrap();
    let out = s.execute_human("aiRuntime.api.enable", json!({"challenge": challenge["challenge"]})).unwrap();
    let address = out["address"].as_str().unwrap();
    let port = address.trim_start_matches("http://127.0.0.1:").trim_end_matches("/v1").parse().unwrap();
    (port, out["apiKey"].as_str().unwrap().to_owned())
}

/// Against the running fake service of `ai_runtime`'s test.
pub(crate) fn external(s: &mut Session) {
    let err = s.execute("aiRuntime.api.enable", json!({})).unwrap_err();
    assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
    let err = s.execute_human("aiRuntime.api.enable", json!({})).unwrap_err().to_string();
    assert!(err.starts_with("AI_RUNTIME_MODEL_NOT_LOADED"), "{err}");
    s.execute("aiRuntime.load", json!({"modelId": "m"})).unwrap();
    let err = s.execute_human("aiRuntime.api.enable", json!({})).unwrap_err().to_string();
    assert!(err.starts_with("AI_RUNTIME_API_NEEDS_GPU"), "{err}");
    s.execute("aiRuntime.load", json!({"modelId": "m", "device": "gpu0"})).unwrap();
    let err = s.execute_human("aiRuntime.api.enable", json!({"challenge": "guess"})).unwrap_err().to_string();
    assert!(err.starts_with("AI_RUNTIME_API_CONFIRM"), "{err}");
    let (port, key) = open(s);
    let shown = s.execute("aiRuntime.api.status", json!({})).unwrap();
    assert!(shown["state"] == "open" && !shown.to_string().contains(&key), "{shown}");

    let pumping = |s: &mut Session| {
        s.execute("aiRuntime.api.pump", json!({})).unwrap();
    };
    let reply = ask(s, port, chat(port, &key, ""), pumping);
    assert!(reply.starts_with("HTTP/1.1 200") && reply.contains(r#""content":"hello""#), "{reply}");
    let reply = ask(s, port, chat(port, &key, r#","stream":true"#), pumping);
    assert!(reply.contains(r#""content":"hel""#) && reply.ends_with("data: [DONE]\n\n"), "{reply}");
    let reply = ask(s, port, chat(port, "wrong", ""), pumping);
    assert!(reply.starts_with("HTTP/1.1 401"), "{reply}");

    // the user's own generation comes first, and the external job is not readable by automation
    let mut seen = false;
    let reply = ask(s, port, chat(port, &key, ""), |s| {
        if !seen && s.ai_api.server.as_ref().is_some_and(|v| v.shared.requests.load(Ordering::SeqCst) == 3) {
            let v = s.ai_api.server.as_ref().unwrap();
            if lock(&v.shared.mailbox).is_none() {
                return;
            }
            // start it, then take the model
            s.execute("aiRuntime.api.pump", json!({})).unwrap();
            let id = s.ai_api.server.as_ref().and_then(|v| v.active.as_ref()).map(|a| a.id.clone()).unwrap();
            assert!(s.execute("aiRuntime.inferPoll", json!({"jobId": id})).is_err());
            assert!(s.execute("aiRuntime.cancel", json!({"jobId": id})).is_err());
            s.execute("aiRuntime.infer", json!({"request": {}, "wait": true})).unwrap();
            seen = true;
        }
    });
    assert!(reply.starts_with("HTTP/1.1 503") && reply.contains("preempted"), "{reply}");

    s.execute("aiRuntime.api.pump", json!({})).unwrap();
    let logged = format!("{:?}", s.log.entries);
    assert!(!logged.contains("secret prompt") && !logged.contains(&key) && !logged.contains("hello"), "{logged}");
    assert!(s.tasks.tasks().iter().all(|t| t.state != cfa4_tasks::State::Running));
    assert_eq!(s.execute("aiRuntime.api.disable", json!({})).unwrap()["state"], "closed");
    let began = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_ok() && began.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "the listener stayed open");
}

#[test]
fn only_a_gpu_of_a_measured_vendor_may_serve() {
    let on = |d: &str| Loaded { model_id: "m".into(), devices: vec![d.into()] };
    let report = |v: &str| json!({"inventory": {"devices": [{"kind": "gpu", "vendor": v}, {"kind": "npu", "vendor": "intel"}]}});
    assert!(allowed(&on("gpu0"), &report("nvidia")).is_ok());
    assert!(allowed(&on("cpu0"), &report("nvidia")).is_err());
    assert!(allowed(&on("gpu0"), &report("amd")).is_err());
    assert!(allowed(&on("gpu0"), &json!({})).is_err());
}
