use std::time::Duration;

use cfa4_tasks::{MissedStart, NewTask, Note, Priority, Queue, QueueConfig, Request, StartMode, Task, TaskHistory, TaskJournal};
use serde_json::json;

use super::*;
use crate::history::StoreHistory;
use crate::testdb::{count, setup};

fn task(id: &str) -> Task {
    let mut q = Queue::new(QueueConfig::default());
    let new = NewTask {
        id: id.into(),
        request: Request { class: cfa4_tasks::Class::Background, ram_bytes: 0, cpu_milli: 0, gpu: None },
        priority: Priority::Normal,
        start: StartMode::Now,
        missed: MissedStart::RunLate,
        resumable: false,
        time_zone: None,
    };
    q.submit(new, 1_700_000_000_000).expect("submit").clone()
}

fn row(id: &str, state: &str, version: u64) -> (String, String, u64, Value) {
    (id.into(), state.into(), version, json!({ "id": id }))
}

#[tokio::test]
async fn rows_are_written_per_session_and_an_older_version_never_replaces_a_newer_one() {
    let Some((_db, store)) = setup().await else { return };
    let rows = store.session_tasks();
    rows.write("1-1", &[row("a", "queued", 0), row("b", "queued", 0)]).await.expect("write");
    rows.write("1-1", &[row("a", "running", 2)]).await.expect("write");
    rows.write("1-1", &[row("a", "queued", 1)]).await.expect("stale write is ignored");
    rows.write("2-2", &[row("a", "queued", 0)]).await.expect("another session");
    let got = rows.list("1-1").await.expect("list");
    assert_eq!(got.iter().map(|r| (r.id.as_str(), r.state.as_str(), r.version)).collect::<Vec<_>>(), [("a", "running", 2), ("b", "queued", 0)]);
    assert_eq!(rows.list("2-2").await.expect("list").len(), 1);
    // the database scheduler never sees them
    assert_eq!(count(&store, "SELECT count(*) FROM tasks.task").await, 0);
}

#[tokio::test]
async fn the_open_tasks_of_a_dead_session_are_closed_as_interrupted_and_a_live_one_is_left() {
    let Some((_db, store)) = setup().await else { return };
    let rows = store.session_tasks();
    rows.write("10-1", &[row("a", "running", 1), row("done", "succeeded", 3)]).await.expect("write");
    rows.write("20-1", &[row("b", "queued", 0)]).await.expect("write");
    rows.write("30-1", &[row("c", "queued", 0)]).await.expect("write");
    let n = rows.close_dead("30-1", |s| s == "20-1").await.expect("close");
    assert_eq!(n, 1);
    let states = |r: Vec<SessionRow>| r.into_iter().map(|r| (r.id, r.state)).collect::<Vec<_>>();
    assert_eq!(states(rows.list("10-1").await.expect("list")), [("a".into(), "interrupted".into()), ("done".into(), "succeeded".into())]);
    assert_eq!(states(rows.list("20-1").await.expect("list")), [("b".into(), "queued".into())]);
    assert_eq!(states(rows.list("30-1").await.expect("list")), [("c".into(), "queued".into())]);
    // nothing is old enough to prune
    assert_eq!(rows.prune(KEEP_DAYS).await.expect("prune"), 0);
    assert_eq!(count(&store, "SELECT count(*) FROM tasks.session_task").await, 4);
    assert_eq!(rows.prune(0).await.expect("prune"), 4);
}

#[test]
fn a_session_id_names_a_process_that_can_be_checked() {
    assert!(session_alive(&new_session_id()));
    assert!(!session_alive("4294967295-1"));
    assert!(session_alive("not-a-pid"), "an id nobody can check is never closed");
}

#[tokio::test]
async fn the_engines_changes_reach_the_database_through_the_writer_thread() {
    let Some((_db, store)) = setup().await else { return };
    let config = store.config.clone();
    let (session, dropped) = tokio::task::spawn_blocking(move || {
        let mut mirror = SessionMirror::start(config, Duration::from_secs(20)).expect("start");
        let mut t = task("m-1");
        mirror.record(&t, Note::default());
        t.version = 4;
        mirror.record(&t, Note { label: Some("Proxy"), error: Some("disk full") });
        mirror.record(&task("m-2"), Note::default());
        let out = (mirror.session().to_owned(), mirror.dropped());
        drop(mirror); // writes what is left
        out
    })
    .await
    .expect("thread");
    assert_eq!(dropped, 0);
    let got = store.session_tasks().list(&session).await.expect("list");
    assert_eq!(got.iter().map(|r| (r.id.as_str(), r.version)).collect::<Vec<_>>(), [("m-1", 4), ("m-2", task("m-2").version)]);
}

#[test]
fn without_a_server_there_is_no_mirror_and_it_says_so_quickly() {
    let config = StoreConfig { host: "/nonexistent/cfa4-socket".into(), connect_timeout_ms: 200, ..StoreConfig::default() };
    let t = std::time::Instant::now();
    assert!(SessionMirror::start(config, Duration::from_secs(10)).is_err());
    assert!(t.elapsed() < Duration::from_secs(5));
}

/// T2: run, stop, restart: the ended task and the one that died with its process are both there,
/// and an unreadable record is left out with a count.
#[tokio::test]
async fn the_history_survives_the_session_and_skips_what_it_cannot_read() {
    let Some((_db, store)) = setup().await else { return };
    let rows = store.session_tasks();
    let doc = |id: &str, label: &str| json!({ "id": id, "label": label });
    let ended = ("done".to_owned(), "succeeded".to_owned(), 3, doc("done", "Export"));
    let open = ("open".to_owned(), "running".to_owned(), 1, doc("open", "Proxy"));
    let old = row("old", "failed", 1);
    let corrupt = ("bad".to_owned(), "failed".to_owned(), 1, json!([1, 2]));
    // a process id that cannot exist: the next start finds the session dead
    rows.write("4294967295-1", &[ended, open, old, corrupt]).await.expect("write");
    rows.write("1-1", &[row("live", "running", 1)]).await.expect("write");
    let config = store.config.clone();
    let (all, first, rest) = tokio::task::spawn_blocking(move || {
        drop(SessionMirror::start(config.clone(), Duration::from_secs(20)).expect("the restart"));
        let history = StoreHistory::start(config, Duration::from_secs(20)).expect("start");
        let all = history.history(500, None).expect("all");
        let first = history.history(2, None).expect("first page");
        let rest = history.history(500, first.next.as_ref()).expect("rest");
        (all, first, rest)
    })
    .await
    .expect("thread");
    let got: std::collections::BTreeMap<_, _> = all.entries.iter().map(|e| (e.id.as_str(), (e.state.as_str(), e.name.as_deref()))).collect();
    assert_eq!(got.get("done"), Some(&("succeeded", Some("Export"))));
    assert_eq!(got.get("open"), Some(&("interrupted", Some("Proxy"))));
    assert_eq!(got.get("old"), Some(&("failed", None)));
    assert_eq!(got.len(), 3, "the running task of a live session is not history: {got:?}");
    assert_eq!((all.skipped, all.next), (1, None));
    let paged: Vec<_> = first.entries.iter().chain(&rest.entries).collect();
    assert_eq!(paged.len(), 3);
    assert_eq!(first.skipped + rest.skipped, 1);
}

#[test]
fn without_a_server_there_is_no_history() {
    let config = StoreConfig { host: "/nonexistent/cfa4-socket".into(), connect_timeout_ms: 200, ..StoreConfig::default() };
    assert!(StoreHistory::start(config, Duration::from_secs(10)).is_err());
}
