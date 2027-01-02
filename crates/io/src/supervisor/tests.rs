//! Tests with small shell scripts as the host: they speak the line protocol like the real
//! `cfa4-io-host` (whose own tests drive it with this supervisor), so crashes, restarts and
//! hostile output can be scripted exactly.
use super::*;
use cfa4_capture::{Capabilities, DeviceId};
use std::os::unix::fs::PermissionsExt;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!("cfa4-io-test-{}-{tag}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn script(&self, body: &str) -> PathBuf {
        let p = self.0.join("host.sh");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ready_line(version: u32) -> String {
    let e = Event::Ready { protocol_version: version, provider: ProviderKind::Mock, availability: Availability::Ready { api_version: "test".into() } };
    protocol::encode_line(&e).unwrap()
}

fn device(name: &str) -> DeviceInfo {
    DeviceInfo { id: DeviceId { provider: ProviderKind::Mock, persistent: name.into() }, name: name.into(), capabilities: Capabilities::default() }
}

/// A host that answers `devices` with `names`, `ping` with a pong and ends on `quit` or EOF.
fn answering_host(names: &[&str], die_on_ping: bool) -> String {
    let ping = if die_on_ping { "  *'\"cmd\":\"ping\"'*) kill -SEGV $$ ;;\n" } else { "" };
    let list = names.iter().map(|n| serde_json::to_string(&device(n)).unwrap()).collect::<Vec<_>>().join(",");
    format!(
        "printf '%s\\n' '{ready}'\nwhile read line; do\n case \"$line\" in\n  *'\"cmd\":\"devices\"'*) req=$(echo \"$line\" | sed 's/.*\"request\":\\([0-9]*\\).*/\\1/'); echo \"{{\\\"event\\\":\\\"devices\\\",\\\"request\\\":$req,\\\"devices\\\":[{list}]}}\" ;;\n  *'\"cmd\":\"quit\"'*) echo '{{\"event\":\"stopped\"}}'; exit 0 ;;\n {ping}esac\ndone",
        ready = ready_line(protocol::PROTOCOL_VERSION).trim_end().replace('\'', "'\\''"),
        list = list.replace('"', "\\\""),
        ping = ping
    )
}

fn options(exe: PathBuf) -> HostOptions {
    HostOptions { exe, provider: ProviderChoice::Mock, max_restarts: 5, extra_args: Vec::new() }
}

const WAIT: Duration = Duration::from_secs(10);

#[test]
fn a_missing_executable_is_an_error() {
    assert!(matches!(Supervisor::start(options(PathBuf::from("/nonexistent/cfa4-io-host"))), Err(IoError::HostMissing(_))));
}

#[test]
fn the_host_is_started_asked_for_its_devices_and_stopped() {
    let d = Dir::new("run");
    let mut sup = Supervisor::start(options(d.script(&answering_host(&["a", "b"], false)))).unwrap();
    let st = sup.wait_ready(WAIT).unwrap();
    assert_eq!(st.provider, Some(ProviderKind::Mock));
    assert_eq!(st.protocol_version, Some(protocol::PROTOCOL_VERSION));
    assert_eq!((st.starts, st.crashes), (1, 0));
    assert!(matches!(st.availability, Some(Availability::Ready { .. })));
    let list = sup.devices(WAIT).unwrap();
    assert_eq!(list.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(sup.take_events(), vec![IoEvent::HostReady { starts: 1 }]);
    sup.stop();
    assert_eq!(sup.status().state, HostState::Stopped);
    assert_eq!(sup.devices(Duration::from_millis(50)).unwrap_err().to_string(), IoError::NotRunning.to_string());
}

#[test]
fn a_crashed_host_is_restarted_and_its_devices_are_reported_lost_and_found() {
    let d = Dir::new("crash");
    let marker = d.0.join("crashed-once");
    // the first host lists a and b and dies on its first ping; the second lists only a
    let body = format!(
        "if [ ! -e '{m}' ]; then\ntouch '{m}'\n{first}\nelse\n{second}\nfi",
        m = marker.display(),
        first = answering_host(&["a", "b"], true),
        second = answering_host(&["a"], false)
    );
    let sup = Supervisor::start(options(d.script(&body))).unwrap();
    sup.wait_ready(WAIT).unwrap();
    assert_eq!(sup.devices(WAIT).unwrap().len(), 2);
    // the host dies on its next line of input (the ping), then comes back
    let _ = sup.shared.send(&Command::Ping { nonce: 1 });
    let until = Instant::now() + WAIT;
    let mut seen = Vec::new();
    while Instant::now() < until && !seen.iter().any(|e| matches!(e, IoEvent::Device(DeviceEvent::Removed(_)))) {
        seen.extend(sup.take_events());
        std::thread::sleep(Duration::from_millis(20));
    }
    let a = DeviceId { provider: ProviderKind::Mock, persistent: "a".into() };
    let b = DeviceId { provider: ProviderKind::Mock, persistent: "b".into() };
    let crashed = seen.iter().position(|e| matches!(e, IoEvent::HostCrashed { exit, restarting: true } if exit.contains("SIGSEGV"))).expect("crash reported");
    let lost_a = seen.iter().position(|e| *e == IoEvent::Device(DeviceEvent::SignalLost(a.clone()))).expect("a lost");
    let lost_b = seen.iter().position(|e| *e == IoEvent::Device(DeviceEvent::SignalLost(b.clone()))).expect("b lost");
    let ready = seen.iter().position(|e| *e == IoEvent::HostReady { starts: 2 }).expect("second host ready");
    let back_a = seen.iter().position(|e| *e == IoEvent::Device(DeviceEvent::SignalRestored(a.clone()))).expect("a restored");
    let gone_b = seen.iter().position(|e| *e == IoEvent::Device(DeviceEvent::Removed(b.clone()))).expect("b removed");
    assert!(lost_a < crashed && lost_b < crashed && crashed < ready && back_a > ready && gone_b > ready, "{seen:?}");
    let st = sup.status();
    assert_eq!((st.state, st.starts, st.crashes), (HostState::Running, 2, 1));
    assert!(st.last_exit.unwrap_or_default().contains("SIGSEGV"));
}

#[test]
fn a_host_that_keeps_crashing_is_given_up_on() {
    let d = Dir::new("giveup");
    let mut o = options(d.script("exit 7"));
    o.max_restarts = 2;
    let sup = Supervisor::start(o).unwrap();
    let until = Instant::now() + WAIT;
    while sup.status().state != HostState::Failed && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let st = sup.status();
    assert_eq!(st.state, HostState::Failed);
    assert_eq!(st.starts, 3, "the first start and two restarts");
    assert!(st.error.unwrap_or_default().contains("not restarting"));
    assert_eq!(st.last_exit.as_deref(), Some("exit status: 7"));
    let events = sup.take_events();
    assert!(matches!(events.last(), Some(IoEvent::HostCrashed { restarting: false, .. })), "{events:?}");
    assert!(matches!(sup.wait_ready(Duration::from_millis(100)), Err(IoError::Host(_))));
}

#[test]
fn a_host_of_another_protocol_version_is_refused_and_not_restarted() {
    let d = Dir::new("version");
    let body = format!("printf '%s\\n' '{}'\nexec sleep 30", ready_line(99).trim_end());
    let sup = Supervisor::start(options(d.script(&body))).unwrap();
    let until = Instant::now() + WAIT;
    while sup.status().state != HostState::Failed && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let st = sup.status();
    assert_eq!((st.state, st.starts), (HostState::Failed, 1));
    assert!(st.error.unwrap_or_default().contains("99"));
    assert_eq!(st.pid, None);
}

#[test]
fn hostile_host_output_is_ignored() {
    let d = Dir::new("hostile");
    // garbage, an unknown event, a line of 2 MiB, invalid UTF-8, then the real ready line
    let body = format!(
        "echo 'not json'\necho '{{\"event\":\"fromTheFuture\",\"x\":1}}'\nhead -c 2097152 /dev/zero | tr '\\0' 'x'; echo\nprintf '\\377\\376\\n'\nprintf '%s\\n' '{}'\nexec sleep 30",
        ready_line(protocol::PROTOCOL_VERSION).trim_end()
    );
    let sup = Supervisor::start(options(d.script(&body))).unwrap();
    let st = sup.wait_ready(WAIT).unwrap();
    assert_eq!(st.state, HostState::Running);
    assert_eq!(st.crashes, 0);
}

#[test]
fn stop_kills_a_host_that_ignores_quit() {
    let d = Dir::new("kill");
    let body = format!("printf '%s\\n' '{}'\nexec sleep 30", ready_line(protocol::PROTOCOL_VERSION).trim_end());
    let mut sup = Supervisor::start(options(d.script(&body))).unwrap();
    let pid = sup.wait_ready(WAIT).unwrap().pid.unwrap();
    let t = Instant::now();
    sup.stop();
    assert!(t.elapsed() < Duration::from_secs(6), "stop took {:?}", t.elapsed());
    assert_eq!(sup.status().state, HostState::Stopped);
    assert!(
        !Path::new(&format!("/proc/{pid}")).exists() || std::fs::read_to_string(format!("/proc/{pid}/stat")).map(|s| s.contains(") Z")).unwrap_or(true),
        "the host is still alive"
    );
}

#[test]
fn a_cannot_spawn_host_fails_without_spinning() {
    let d = Dir::new("nospawn");
    let p = d.0.join("host");
    std::fs::write(&p, "not executable").unwrap();
    let sup = Supervisor::start(options(p)).unwrap();
    let until = Instant::now() + WAIT;
    while sup.status().state != HostState::Failed && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let st = sup.status();
    assert_eq!((st.state, st.starts), (HostState::Failed, 0));
    assert!(st.error.unwrap_or_default().contains("cannot start"));
}

#[test]
fn resync_after_a_restart_reports_new_devices_too() {
    let before = [DeviceId { provider: ProviderKind::Mock, persistent: "a".into() }];
    let now = [device("a"), device("c")];
    assert_eq!(
        resync_events(&before, &now),
        vec![DeviceEvent::SignalRestored(before[0].clone()), DeviceEvent::Added(DeviceId { provider: ProviderKind::Mock, persistent: "c".into() })]
    );
}
