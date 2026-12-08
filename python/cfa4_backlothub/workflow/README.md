# Workflow Engine core (BacklotHub step 4)

Design: `docs/plans/backlothub/CFA4-BACKLOTHUB-G2-04-WORKFLOW-ENGINE-MAG-2026-11-11.md`; implementation plan (approved 2026-12-08):
`docs/plans/backlothub/CFA4-BACKLOTHUB-4-LEPCSO-WF-MAG-MEGVALOSITASI-TERV-2026-12-08.md`.

A subject (a production or a structural element) changes status only through a **transition** of the workflow definition it
follows. The status stays in the subject's own `status_id`; the instance only records which definition version applies.
No state-machine library: the definition is data (JSON, PostgreSQL), the runner is a few hundred lines.

| Module | What it is |
|---|---|
| `definition.py` | Schema `cfa4.backlot.workflow/1`, activation rules, SHA-256 digest, Graphviz DOT |
| `guards.py` | The closed guard language: `all`/`any`/`not` + registered predicates; depth and size bounded |
| `subjects.py` | `SubjectAdapter`s (production, entity): lock, status write, read-only guard context |
| `runner.py` | One transition in one transaction; refusals roll the business part back and commit a `rejected` audit event |
| `service.py` | `backlot.wf.*`: definitions (create, update, validate, activate, retire, diagram, list), `available`, `overdue`, `instance.migrate` |
| `generated.py` | The transition commands built from the active definitions; `commands.changed` listeners |

## Commands

`backlot.wf.definition.{create,update,validate,activate,retire,diagram,list}`, `backlot.wf.available`, `backlot.wf.overdue`,
`backlot.wf.instance.migrate`, and one command per transition of an active definition (`backlot.production.start_pre_production`,
`backlot.shot.approve`, ...; params `id`, optional `comment` and `row_version`). Migration `0005` seeds the base flows
(`production_default` and one per structural element type) and the `structure_default` status list.

## Error codes

`WF_TRANSITION_NOT_ALLOWED`, `WF_GUARD_FAILED` (names the predicate), `WF_GUARD_ERROR`, `WF_COMMENT_REQUIRED`,
`WF_DEFINITION_INVALID`, `WF_DEFINITION_IMMUTABLE`, `WF_DEFINITION_NOT_FOUND`, `WF_NO_ACTIVE_DEFINITION`,
`WF_MIGRATION_UNMAPPED_STATE`, `HUMAN_ONLY_REFUSED`, `PERMISSION_DENIED`, `CONFLICT_STALE_VERSION`.

## Rules worth knowing

* **Roles:** a transition's `roles` list is checked against the production membership; in M1 (#42) the owner may do everything.
* **`human_only` (R5.12, ADR 0017):** a transition marked so is refused on every channel but the GUI's own user-gesture path
  (`runner.transition(..., channel="gui")`); the generic command layer is always the `api` channel. The base flows mark none.
* **Versions:** activating a new version retires the old one; subjects that follow the old version keep following it until
  `backlot.wf.instance.migrate` moves them (an explicit `state_map` for a state the new version lacks).
* **Deadlines** are computed when asked (`workflow_overdue` view); nothing is stored.
* **Step 12 hook:** `runner.AFTER_TRANSITION` is where the Event Fabric outbox will attach, in the same transaction. Nothing is
  registered in step 4.

## Measuring

`PYTHONPATH=python:python/tests .venv/bin/python scripts/dev/workflow-measure.py --profile S|L` (S: 500 shots, L: 5 000). Run it
under `scripts/dev/run-minspec.sh` for numbers that count; elsewhere it prints `cpus` and says it is a stand-in.
