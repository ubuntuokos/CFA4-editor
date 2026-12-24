use std::sync::{Arc, Mutex, PoisonError};

use cfa4_tasks::{HistoryCursor, HistoryEntry, HistoryPage, Note, Task, TaskHistory, TaskJournal};
use serde_json::json;

use crate::Session;
use crate::task_host::Outcome;

struct Fake(Mutex<Vec<(usize, Option<HistoryCursor>)>>);

impl TaskHistory for Fake {
    fn history(&self, limit: usize, before: Option<&HistoryCursor>) -> Result<HistoryPage, String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push((limit, before.cloned()));
        let entry =
            HistoryEntry { id: "job-1".into(), session: "1-1".into(), state: "interrupted".into(), name: Some("Proxy".into()), error: None, updated_at: 5 };
        Ok(HistoryPage { entries: vec![entry], skipped: 1, next: None })
    }
}

#[test]
fn history_answers_from_the_injected_store_with_a_capped_limit() {
    let mut s = Session::default();
    assert!(s.execute("tasks.history", json!({})).is_err(), "without a store it says it is not available");
    let fake = Arc::new(Fake(Mutex::new(Vec::new())));
    s.tasks.set_history(fake.clone());
    let got = s.execute("tasks.history", json!({"limit": 9999, "before": {"updatedUs": 7, "session": "1-1", "id": "a"}})).expect("history");
    assert_eq!(got["entries"][0]["state"], "interrupted");
    assert_eq!(got["entries"][0]["name"], "Proxy");
    assert_eq!(got["skipped"], 1);
    let calls = fake.0.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(calls.as_slice(), [(500, Some(HistoryCursor { updated_us: 7, session: "1-1".into(), id: "a".into() }))]);
    drop(calls);
    assert!(s.execute("tasks.history", json!({"before": 3})).is_err());
}

#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Vec<(String, Option<String>, Option<String>)>>>);

impl TaskJournal for Journal {
    fn record(&mut self, task: &Task, note: Note<'_>) {
        let row = (format!("{:?}", task.state), note.label.map(str::to_owned), note.error.map(str::to_owned));
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(row);
    }
}

#[test]
fn the_record_carries_the_name_while_running_and_the_reason_of_a_failure() {
    let mut s = Session::default();
    let journal = Journal::default();
    s.tasks.set_journal(Box::new(journal.clone()));
    let id = s.tasks.new_id("job");
    s.tasks.set_label(&id, "Proxy");
    s.tasks.admit(&id, |h| h.fit(cfa4_tasks::Class::Background, 0, 0));
    s.tasks.fail(&id, &"x".repeat(2000));
    s.tasks.end(&id, Outcome::Succeeded); // already ended: ignored
    let rows = journal.0.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(rows.iter().any(|r| r.0 == "Running" && r.1.as_deref() == Some("Proxy")), "{rows:?}");
    let last = rows.last().expect("a row");
    assert_eq!((last.0.as_str(), last.1.as_deref(), last.2.as_ref().map(String::len)), ("Failed", Some("Proxy"), Some(500)));
}
