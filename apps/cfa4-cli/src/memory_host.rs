//! The engine's project memory on the CFA4 PostgreSQL cluster. Each call connects, opens the
//! project's memory space and runs one `memory.*` method; editing never depends on it.

use cfa4_engine::memory::{MemoryCall, ProjectMemory};
use cfa4_store::pmem_api;
use cfa4_store::{Store, StoreConfig};
use serde_json::{Value, json};

pub struct StoreMemory;

async fn run(call: &MemoryCall<'_>) -> Result<Value, String> {
    let project = cfa4_pmem::ProjectUuid::parse(call.project_uuid).map_err(|e| format!("{}: {e}", e.code()))?;
    let data = cfa4_engine::autosave::default_data_dir();
    // `default_data_dir` is `$XDG_DATA_HOME/cfa4`; the memory files hang below `$XDG_DATA_HOME`
    let data_home = data.as_deref().and_then(std::path::Path::parent).ok_or("DB_UNAVAILABLE: no user data directory")?;
    let config = StoreConfig::load().map_err(|e| e.to_string())?;
    let store = Store::connect(&config).await.map_err(|e| e.to_string())?;
    store.migrate().await.map_err(|e| e.to_string())?;
    let actor = if call.human { cfa4_pmem::Actor::User } else { cfa4_pmem::Actor::Agent };
    let refused = |e: pmem_api::ApiError| format!("{}: {}", e.code, e.message);
    let file = std::path::Path::new(call.project_file);
    let opened = store.pmem().open(&project, file, data_home).await;
    if call.method == "memory.space.resolve" {
        // the space is waiting for exactly this answer, so it has no context yet
        let params = json!({ "path": call.project_file, "answer": call.params.get("answer").cloned().unwrap_or(Value::Null) });
        return pmem_api::resolve(&store, &project, actor, &params).await.map_err(refused);
    }
    let ctx = opened.map_err(|e| format!("{}: {e}", e.code()))?;
    pmem_api::handle(&store, &ctx, actor, call.method, call.params).await.map_err(refused)
}

impl ProjectMemory for StoreMemory {
    fn call(&self, call: &MemoryCall<'_>) -> Result<Value, String> {
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
                    runtime.block_on(run(call))
                })
                .join()
                .unwrap_or_else(|_| Err("MEMORY_INTERNAL: the memory call did not complete".into()))
        })
    }
}
