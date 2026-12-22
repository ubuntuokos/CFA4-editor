# cfa4-ai-jobs

Layer L2. Client of [`cfa4-tasks`](../tasks): the unified job lifecycle (§5.4 of
`CFA4-TECH-ADAPTATION-MASTER-001`) and resource admission. This crate does **not** keep its own
resource manager, queue, database or approval store.

- `job`: the §5.4 job contract (`job_id`, `workflow_id`, `parent_job_id`, immutable input
  snapshot, `adapter_id` + version, priority, timeout, retry policy, resource paths, progress,
  checkpoint, result, error code).
- `client`: `JobClient` walks `cfa4_tasks::JobMachine`, plans with `cfa4_tasks::plan`, and
  reserves with the caller's `Manager`. GPU/VRAM shortage becomes an automatic fallback path
  when one is validated, otherwise `ResourceUnavailable` and the job stays queued. Nothing
  panics.

The persisted scheduler states remain `cfa4_tasks::State`. Engine wiring, `ai.job` rows and
the approval ledger are later work packages; this crate only talks to `cfa4-tasks`.

Test: `cargo test -p cfa4-ai-jobs`.
