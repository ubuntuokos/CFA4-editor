# cfa4-approval

F4 of `CFA4-FINAL-PLAN`, the part that does not need the editor's E1: the shared approval core (S1) and the
timeline adapter contract (S4) as pure Rust (layer L2). No UI, database, file, clock or random access; all time
is `cfa4_time::Tick`.

## Scope decision

The plan builds S1 on the editor's **E1** (`plan.prepare` / `plan.commit` / `plan.discard`, atomic and
revision-bound, one undo step; `docs/open-editors-parity.md`). The F0 inventory found E1 as a plan only, and
the owner decided on 2026-12-06 to build the E1-independent parts now. This crate therefore does **not** apply
anything to a project. The acceptance items that need E1 (undo/redo in one step, save and reload, the source
media hash test) wait for it; see "Open" below.

## What it contains

| Module | Content |
|---|---|
| `status` | the six states (DRAFT, PENDING_REVIEW, APPROVED, REJECTED, SUPERSEDED, QUARANTINED) and the allowed transitions |
| `ledger` | append-only `ApprovalRecord` log; only a person approves (an agent, a run or the system never writes APPROVED); a critical change needs explicit confirmation; a registered version never changes; approving a newer version supersedes the older one and logs both; refused calls change nothing |
| `ledger::Approved` | a token only the ledger can hand out, for a version that is approved now: the type rule behind "the timeline never receives an unapproved result" |
| `review` (W-1) | baseline, entity-id diff (no cause inferred), approve-all (current becomes baseline, not logged), revert-all (the baseline to restore, one undo step), Tack (range note, question or error; not in the project file, not exported; stale when the range plays differently; follows the content) |
| `session` (W-2) | `begin` (checkpoint, undo lock), stale-commit check, `end` also on failure, `hard`/`warning` findings handed back once |
| `contact` (G-2) | contact-sheet data per scene: takes with prompt, cost (integer micro-units) and quality score |
| `timeline` (S4) | `TimelineAdapter` trait (insert an approved result, compare versions, find references), the five apply modes (replace, append, mix, new layer, nested group), `ProtectedKeys` |

## Mapping to what exists

| Contract | Existing |
|---|---|
| every edit goes through a command | `CommandSpec` (`crates/engine/src/commands.rs`); the adapter implementation (in the editor) calls commands, never the project model |
| atomic application, one undo step | E1, not built yet |
| audit entry per transition | `cfa4_audit` (JCS canonical bytes, `event_hash`); the ledger log is the content to audit, wiring is the persistence step |
| artefact versions and hashes | `cfa4-recipe` (F1, PR open) has the same six states and the same transition rules in `artifact.rs` |

## Open, registered (not forgotten)

| Item | Why | Where it goes |
|---|---|---|
| E1 `plan.prepare/commit/discard` and `command_batch` `atomic: true` | not in the code; owner of the E-series (ticket #49, no reply yet) | F4 closes when E1 exists; decision to build it here or wait is the owner's (R1.4) |
| implementation of `TimelineAdapter` in the editor, project save/reload (additive schema version), source-media hash test | needs E1 and the engine | with E1 |
| two copies of `ApprovalStatus` (here and in `cfa4-recipe`) | `cfa4-recipe` is in an open pull request (R1.5: no building on it) | after the F1 merge: `cfa4-recipe` re-exports this one |
| persistence of ledger, Tacks and sessions; audit event per transition | needs the `agent`/`story` schema (H-9, ticket #48) | F9 |
