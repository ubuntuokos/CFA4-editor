use serde_json::json;

use super::*;
use crate::testdb::{count, setup};

fn change(id: &str, from: &str, to: &str) -> AdapterChange {
    AdapterChange {
        adapter_id: id.into(),
        from_state: from.into(),
        to_state: to.into(),
        reason_code: "ADAPTER_OK".into(),
        reason_detail: "test".into(),
        gpl3_compat: "compatible".into(),
        descriptor: json!({ "adapterId": id }),
    }
}

#[tokio::test]
async fn changes_make_a_hashed_chain_that_cannot_be_rewritten() {
    let Some((_db, store)) = setup().await else { return };
    store.adapter_record(&change("fallback.ffmpeg", "Enabled", "Disabled")).await.expect("first");
    store.adapter_record(&change("fallback.ffmpeg", "Disabled", "HealthChecked")).await.expect("second");
    assert_eq!(count(&store, "SELECT count(*) FROM adapters.registry WHERE state = 'HealthChecked'").await, 1);
    assert_eq!(count(&store, "SELECT count(*) FROM adapters.event a JOIN adapters.event b ON b.seq = a.seq + 1 AND b.prev_hash = a.hash").await, 1);
    let client = store.client().await.expect("client");
    assert!(client.batch_execute("UPDATE adapters.event SET reason_code = 'x'").await.is_err());
    assert!(client.batch_execute("DELETE FROM adapters.event").await.is_err());
    // an incompatible adapter can never be stored as Enabled
    let mut bad = change("fallback.gstreamer", "Disabled", "Enabled");
    bad.gpl3_compat = "incompatible".into();
    assert!(store.adapter_record(&bad).await.is_err());
    assert_eq!(count(&store, "SELECT count(*) FROM adapters.event").await, 2);
}

#[test]
fn without_a_server_there_is_no_writer() {
    let config = StoreConfig { host: "/nonexistent/cfa4-socket".into(), connect_timeout_ms: 200, ..StoreConfig::default() };
    assert!(StoreAdapters::start(config, Duration::from_secs(10)).is_err());
}
