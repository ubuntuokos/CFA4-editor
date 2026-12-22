# cfa4-creative-workflow

Creative Workflow Engine core (layer L2), P0 step 1 of `CFA4-CREATIVE-AI-WORKFLOW-001`.
Pure logic: no UI, no database, no network, no AI runtime, no model files.

The crate is the in-process contract for:

- [`CreativeProject`] and the §7.1 project state machine;
- [`CreativeWorkflow`] / [`WorkflowExecution`] with DAG scheduling, cycle rejection, logs, pause, resume and cancel;
- manual steps (§7.5) that run with the AI runtime stopped, missing or offline;
- ten isolated agent roles that emit [`MutationProposal`] only;
- versioned skills with SkillSpector / SkillEvaluator gates;
- the canvas object graph, impact preview, non-destructive versions and undo.

Approval uses `cfa4-approval` (`ApprovalLedger`, only a person approves). Audit events are hashed
with `cfa4-audit` (RFC 8785, no floats) so they can join the shared chain later. Generation jobs
are submitted to `cfa4-tasks` `Queue`. Production artefacts can be recorded on `cfa4-gate`
`Production`. There is no second ledger, audit store, task queue or model manager.

P0 step 2 wires this crate into `crates/engine` (`creative.*` commands), the complementary
`story` schema in `crates/store`, and the Qt6 Creative Workspace panels. `LedgerApprovalPort` is
not on `main` (open PR #912); this crate talks to the ledger API that is already merged.

## Limits

- Kill Switch here cancels the creative execution and queued `cfa4-tasks` jobs. Wiring to
  `aiRuntime.stop` stays on the engine command path.
- SkillSpector in this step is the in-process gate trait plus a fail-closed default. The
  developer SkillSpector CLI remains a review tool, not a runtime dependency.
- AC-11 is covered as non-destructive canvas versions (the previous hash stays). Media-file
  provenance is P1.
