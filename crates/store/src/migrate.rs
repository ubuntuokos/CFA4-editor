//! Migrations: one way in every mode, one step back (PG-001 §9).
//!
//! Each component (`tasks`, later `ai`, `cache`, `mi`) has an ordered list of steps; a step is
//! an `up` and a `down` SQL text applied in one transaction together with its row in
//! `cfa4_store.migration`. The steps are embedded in the binary, never read from disk.

use deadpool_postgres::Object;

use crate::role;
use crate::{Store, StoreError};

pub struct Step {
    pub version: u32,
    pub up: &'static str,
    pub down: &'static str,
}

/// Every component and its steps, in the order they are applied.
pub fn components() -> &'static [(&'static str, &'static [Step])] {
    &[("tasks", TASKS), ("ai", AI), ("cache", CACHE), ("mi", MI), ("plan", PLAN)]
}

const TASKS: &[Step] = &[
    Step {
        version: 1,
        up: r#"
CREATE SCHEMA tasks;
-- one row per task: the indexed columns the scheduler selects on, and the whole task as the queue
-- keeps it (`doc`); times are UTC milliseconds like `cfa4_tasks::UtcMs`
CREATE TABLE tasks.task (
    id text PRIMARY KEY CHECK (length(id) BETWEEN 1 AND 256),
    state text NOT NULL,
    class_rank smallint NOT NULL,
    priority smallint NOT NULL,
    submitted_at bigint NOT NULL,
    start_at bigint,
    lease_owner text,
    lease_until bigint,
    version bigint NOT NULL,
    doc jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX task_open ON tasks.task (class_rank, priority DESC, submitted_at)
    WHERE state IN ('scheduled', 'queued', 'waiting', 'running');
-- append-only state log
CREATE TABLE tasks.transition (
    task_id text NOT NULL REFERENCES tasks.task (id) ON DELETE CASCADE,
    seq bigint NOT NULL,
    from_state text NOT NULL,
    to_state text NOT NULL,
    at bigint NOT NULL,
    by_actor text NOT NULL,
    reason text NOT NULL,
    PRIMARY KEY (task_id, seq)
);
-- Event Fabric outbox (cfa4.execution.job.*), published by a separate relay
CREATE TABLE tasks.outbox (
    id bigserial PRIMARY KEY,
    task_id text NOT NULL,
    subject text NOT NULL,
    event jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    published_at timestamptz
);
CREATE INDEX outbox_unpublished ON tasks.outbox (id) WHERE published_at IS NULL;
"#,
        down: "DROP SCHEMA tasks CASCADE;",
    },
    Step {
        version: 2,
        // the scheduler also expires the lease of a task whose worker died while cancelling (ACS-7)
        up: "DROP INDEX tasks.task_open;
CREATE INDEX task_open ON tasks.task (class_rank, priority DESC, submitted_at)
    WHERE state IN ('scheduled', 'queued', 'waiting', 'running', 'cancelling');",
        down: "DROP INDEX tasks.task_open;
CREATE INDEX task_open ON tasks.task (class_rank, priority DESC, submitted_at)
    WHERE state IN ('scheduled', 'queued', 'waiting', 'running');",
    },
    Step {
        version: 3,
        // P5: wall-clock times are `timestamptz`. The task ids stay `text`: the queue's ids are chosen by
        // its callers (`export-1`, ...) and are not UUIDs, so the uuid half of D-5 is not applied here.
        up: "ALTER TABLE tasks.task ALTER COLUMN submitted_at TYPE timestamptz USING to_timestamp(submitted_at / 1000.0);
ALTER TABLE tasks.task ALTER COLUMN start_at TYPE timestamptz USING to_timestamp(start_at / 1000.0);
ALTER TABLE tasks.task ALTER COLUMN lease_until TYPE timestamptz USING to_timestamp(lease_until / 1000.0);
ALTER TABLE tasks.transition ALTER COLUMN at TYPE timestamptz USING to_timestamp(at / 1000.0);",
        down: "ALTER TABLE tasks.task ALTER COLUMN submitted_at TYPE bigint USING (extract(epoch from submitted_at) * 1000)::bigint;
ALTER TABLE tasks.task ALTER COLUMN start_at TYPE bigint USING (extract(epoch from start_at) * 1000)::bigint;
ALTER TABLE tasks.task ALTER COLUMN lease_until TYPE bigint USING (extract(epoch from lease_until) * 1000)::bigint;
ALTER TABLE tasks.transition ALTER COLUMN at TYPE bigint USING (extract(epoch from at) * 1000)::bigint;",
    },
    Step {
        version: 4,
        // PG-001 §4.3: the start rule, finished stages, estimates and finished runs of a task
        up: r#"
CREATE TABLE tasks.schedule (
    task_id text PRIMARY KEY REFERENCES tasks.task (id) ON DELETE CASCADE,
    mode text NOT NULL CHECK (mode IN ('now', 'resource', 'at', 'at_resource')),
    start_at timestamptz,
    time_zone text CHECK (length(time_zone) <= 64),
    if_missed text NOT NULL CHECK (if_missed IN ('delay', 'next_slot', 'ask'))
);
INSERT INTO tasks.schedule (task_id, mode, start_at, time_zone, if_missed)
    SELECT id,
           CASE doc #>> '{start,mode}' WHEN 'whenResources' THEN 'resource' WHEN 'at' THEN 'at' WHEN 'atWithResources' THEN 'at_resource' ELSE 'now' END,
           start_at, doc ->> 'timeZone',
           CASE doc ->> 'missed' WHEN 'nextSlot' THEN 'next_slot' WHEN 'askUser' THEN 'ask' ELSE 'delay' END
    FROM tasks.task;
CREATE TABLE tasks.checkpoint (
    task_id text NOT NULL REFERENCES tasks.task (id) ON DELETE CASCADE,
    stage bigint NOT NULL CHECK (stage >= 0),
    cache_key text CHECK (length(cache_key) BETWEEN 1 AND 256),
    at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (task_id, stage)
);
CREATE TABLE tasks.estimate (
    id bigserial PRIMARY KEY,
    task_id text NOT NULL REFERENCES tasks.task (id) ON DELETE CASCADE,
    min_s bigint NOT NULL CHECK (min_s >= 0),
    max_s bigint NOT NULL CHECK (max_s >= min_s),
    confidence text NOT NULL CHECK (confidence IN ('low', 'medium')),
    basis text NOT NULL CHECK (basis IN ('measurement', 'history', 'manifest')),
    at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX estimate_task ON tasks.estimate (task_id, id DESC);
-- what finished runs really cost; the estimator learns from it
CREATE TABLE tasks.run_history (
    id bigserial PRIMARY KEY,
    task_id text NOT NULL,
    implementation text NOT NULL CHECK (length(implementation) BETWEEN 1 AND 128),
    path text NOT NULL CHECK (length(path) <= 128),
    hardware text NOT NULL CHECK (length(hardware) <= 256),
    input_bytes bigint NOT NULL CHECK (input_bytes >= 0),
    duration_ms bigint NOT NULL CHECK (duration_ms >= 0),
    peak_ram_bytes bigint NOT NULL CHECK (peak_ram_bytes >= 0),
    peak_vram_bytes bigint NOT NULL CHECK (peak_vram_bytes >= 0),
    finished_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX run_history_impl ON tasks.run_history (implementation, hardware, id DESC);
"#,
        down: "DROP TABLE tasks.run_history, tasks.estimate, tasks.checkpoint, tasks.schedule;",
    },
    Step {
        version: 5,
        // D-3: the outbox row carries the whole Event Fabric Canonical Envelope with a UUIDv7
        // `event_id` that never changes on a repeat (EF §5.3); `tasks.uuid7()` makes one in SQL
        up: r#"
CREATE FUNCTION tasks.uuid7() RETURNS uuid LANGUAGE sql VOLATILE AS $f$
    SELECT encode(
        set_bit(set_bit(
            overlay(uuid_send(gen_random_uuid()) PLACING substring(int8send((extract(epoch FROM clock_timestamp()) * 1000)::bigint) FROM 3) FROM 1 FOR 6),
            52, 1), 53, 1),
        'hex')::uuid
$f$;
ALTER TABLE tasks.outbox ADD COLUMN event_id uuid NOT NULL DEFAULT tasks.uuid7();
ALTER TABLE tasks.outbox ADD CONSTRAINT outbox_event_id_key UNIQUE (event_id);
"#,
        down: "ALTER TABLE tasks.outbox DROP COLUMN event_id;
DROP FUNCTION tasks.uuid7();",
    },
    Step {
        version: 6,
        // the engine's in-memory queue, written behind by the application: one row per task of a
        // session, never read by the scheduler (`tasks.task` stays the queue of the database)
        up: r#"
CREATE TABLE tasks.session_task (
    session text NOT NULL CHECK (length(session) BETWEEN 1 AND 64),
    id text NOT NULL CHECK (length(id) BETWEEN 1 AND 256),
    state text NOT NULL CHECK (length(state) BETWEEN 1 AND 32),
    version bigint NOT NULL CHECK (version >= 0),
    doc jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (session, id)
);
CREATE INDEX session_task_updated ON tasks.session_task (updated_at);
"#,
        down: "DROP TABLE tasks.session_task;",
    },
];

const AI: &[Step] = &[Step {
    version: 1,
    up: r#"
CREATE SCHEMA ai;
-- the AI part of one queue task: what was asked, which implementation ran, how the route was
-- decided, and the project version Preview and Apply were made against (no foreign key into
-- `tasks`: every schema has one migration owner, PG-001 §6)
CREATE TABLE ai.job (
    id uuid PRIMARY KEY,
    task_id text NOT NULL UNIQUE CHECK (length(task_id) BETWEEN 1 AND 256),
    capability text NOT NULL CHECK (length(capability) BETWEEN 1 AND 128),
    implementation text NOT NULL CHECK (length(implementation) BETWEEN 1 AND 128),
    route_decision jsonb NOT NULL,
    preview_project_version text CHECK (length(preview_project_version) <= 256),
    apply_project_version text CHECK (length(apply_project_version) <= 256),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX job_capability ON ai.job (capability, created_at DESC);
-- the one model registry (D-7); the weights are files, never rows (CFA4 does not ship models)
CREATE TABLE ai.model (
    id uuid PRIMARY KEY,
    sha256 text NOT NULL UNIQUE CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    family text NOT NULL CHECK (length(family) BETWEEN 1 AND 128),
    revision text NOT NULL CHECK (length(revision) <= 128),
    variant text NOT NULL CHECK (length(variant) <= 128),
    format text NOT NULL CHECK (length(format) BETWEEN 1 AND 64),
    source text NOT NULL CHECK (length(source) <= 1024),
    license_code text NOT NULL CHECK (length(license_code) <= 256),
    license_weights text NOT NULL CHECK (length(license_weights) <= 256),
    license_training_data text NOT NULL CHECK (length(license_training_data) <= 256),
    license_output text NOT NULL CHECK (length(license_output) <= 256),
    path text CHECK (length(path) <= 4096),
    state text NOT NULL CHECK (state IN ('known', 'downloading', 'ready', 'broken', 'removed')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE ai.model_use (
    model_id uuid NOT NULL REFERENCES ai.model (id) ON DELETE CASCADE,
    capability text NOT NULL CHECK (length(capability) BETWEEN 1 AND 128),
    PRIMARY KEY (model_id, capability)
);
-- the user's one-time acceptance of a model's terms; `project_ref` is empty for "everywhere"
CREATE TABLE ai.license_acceptance (
    id uuid PRIMARY KEY,
    implementation text NOT NULL CHECK (length(implementation) BETWEEN 1 AND 128),
    weight_sha256 text NOT NULL CHECK (weight_sha256 ~ '^[0-9a-f]{64}$'),
    project_ref text NOT NULL DEFAULT '' CHECK (length(project_ref) <= 4096),
    accepted_at timestamptz NOT NULL DEFAULT now(),
    commercial_warning text NOT NULL DEFAULT '' CHECK (length(commercial_warning) <= 4096),
    UNIQUE (implementation, weight_sha256, project_ref)
);
"#,
    down: "DROP SCHEMA ai CASCADE;",
}];

/// The Plan Review schema (CFA4-DEV-PLANNOTATOR-001 F1, plan ch. 5). Plan versions, sections, the
/// state events and the audit chain are append-only: triggers refuse `UPDATE`, `DELETE` and
/// `TRUNCATE`, and `ensure_app_privileges` narrows the app role the same way. No foreign key leaves
/// the schema (`task_id` and `project_ref` are text). The state of a version is its last event.
const PLAN: &[Step] = &[
    Step {
        version: 1,
        up: r#"
CREATE SCHEMA plan;
CREATE FUNCTION plan.forbid_change() RETURNS trigger LANGUAGE plpgsql AS $f$
BEGIN
    RAISE EXCEPTION 'plan.% is append-only', TG_TABLE_NAME USING ERRCODE = 'restrict_violation';
END
$f$;
CREATE TABLE plan.plan (
    id uuid PRIMARY KEY,
    plan_kind text NOT NULL DEFAULT 'dev' CHECK (plan_kind IN ('dev', 'dev_import', 'film', 'script', 'edit', 'production')),
    project_ref text NOT NULL CHECK (length(project_ref) BETWEEN 1 AND 256),
    title text NOT NULL CHECK (length(title) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE plan.agent_session_ref (
    id uuid PRIMARY KEY,
    agent_kind text NOT NULL CHECK (length(agent_kind) BETWEEN 1 AND 64),
    agent_id text NOT NULL CHECK (length(agent_id) BETWEEN 1 AND 256),
    session_id text NOT NULL CHECK (length(session_id) BETWEEN 1 AND 256),
    task_id text NOT NULL DEFAULT '' CHECK (length(task_id) <= 256),
    project_ref text NOT NULL CHECK (length(project_ref) <= 256),
    first_seen_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (agent_id, session_id, task_id)
);
CREATE TABLE plan.plan_version (
    id uuid PRIMARY KEY,
    plan_id uuid NOT NULL REFERENCES plan.plan (id),
    version_no integer NOT NULL CHECK (version_no > 0),
    based_on_version_id uuid REFERENCES plan.plan_version (id),
    title text NOT NULL CHECK (length(title) BETWEEN 1 AND 512),
    content text NOT NULL CHECK (octet_length(content) BETWEEN 1 AND 1048576 AND position(E'\\x00' IN content) = 0),
    content_sha256 text NOT NULL CHECK (content_sha256 ~ '^[0-9a-f]{64}$'),
    scope_sha256 text NOT NULL CHECK (scope_sha256 ~ '^[0-9a-f]{64}$'),
    meta jsonb NOT NULL,
    author_kind text NOT NULL CHECK (author_kind IN ('agent', 'user', 'import')),
    agent_session_ref_id uuid REFERENCES plan.agent_session_ref (id),
    change_summary text CHECK (length(change_summary) <= 16384),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (plan_id, version_no)
);
CREATE TABLE plan.plan_section (
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    seq integer NOT NULL CHECK (seq >= 0),
    key text NOT NULL CHECK (length(key) <= 512),
    level smallint NOT NULL CHECK (level BETWEEN 0 AND 6),
    title text NOT NULL CHECK (length(title) <= 4096),
    blocks jsonb NOT NULL,
    PRIMARY KEY (version_id, seq),
    UNIQUE (version_id, key)
);
CREATE TABLE plan.audit_event (
    seq bigint PRIMARY KEY CHECK (seq >= 1),
    prev_hash text NOT NULL CHECK (prev_hash ~ '^[0-9a-f]{64}$'),
    hash text NOT NULL UNIQUE CHECK (hash ~ '^[0-9a-f]{64}$'),
    kind text NOT NULL CHECK (length(kind) BETWEEN 1 AND 128),
    subject_id uuid,
    actor_kind text NOT NULL CHECK (actor_kind IN ('user', 'agent', 'system')),
    actor_ref text NOT NULL CHECK (length(actor_ref) BETWEEN 1 AND 256),
    payload jsonb NOT NULL,
    at_ms bigint NOT NULL
);
CREATE TABLE plan.version_state_event (
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    seq integer NOT NULL CHECK (seq >= 1),
    from_state text NOT NULL CHECK (length(from_state) <= 32),
    to_state text NOT NULL CHECK (to_state IN ('draft', 'in_review', 'changes_requested', 'rejected', 'approved', 'execution_ready', 'executing', 'completed')),
    actor_kind text NOT NULL CHECK (actor_kind IN ('user', 'agent', 'system')),
    actor_ref text NOT NULL CHECK (length(actor_ref) BETWEEN 1 AND 256),
    reason text NOT NULL DEFAULT '' CHECK (length(reason) <= 4096),
    audit_seq bigint NOT NULL REFERENCES plan.audit_event (seq),
    at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (version_id, seq)
);
CREATE INDEX plan_project ON plan.plan (project_ref, created_at DESC);
CREATE TRIGGER plan_append_only BEFORE UPDATE OR DELETE ON plan.plan FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER plan_version_append_only BEFORE UPDATE OR DELETE ON plan.plan_version FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER plan_section_append_only BEFORE UPDATE OR DELETE ON plan.plan_section FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER audit_event_append_only BEFORE UPDATE OR DELETE ON plan.audit_event FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER version_state_event_append_only BEFORE UPDATE OR DELETE ON plan.version_state_event FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER plan_no_truncate BEFORE TRUNCATE ON plan.plan FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER plan_version_no_truncate BEFORE TRUNCATE ON plan.plan_version FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER plan_section_no_truncate BEFORE TRUNCATE ON plan.plan_section FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER audit_event_no_truncate BEFORE TRUNCATE ON plan.audit_event FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER version_state_event_no_truncate BEFORE TRUNCATE ON plan.version_state_event FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE FUNCTION plan.agent_session_ref_only_seen() RETURNS trigger LANGUAGE plpgsql AS $f$
BEGIN
    IF TG_OP = 'DELETE' OR (to_jsonb(NEW) - 'last_seen_at') IS DISTINCT FROM (to_jsonb(OLD) - 'last_seen_at') THEN
        RAISE EXCEPTION 'plan.agent_session_ref is immutable except last_seen_at' USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$f$;
CREATE TRIGGER agent_session_ref_immutable BEFORE UPDATE OR DELETE ON plan.agent_session_ref FOR EACH ROW EXECUTE FUNCTION plan.agent_session_ref_only_seen();
"#,
        down: "DROP SCHEMA plan CASCADE;",
    },
    // PLR-F2 (WP4): annotations. Four append-only tables: the annotation with its version-bound anchor,
    // its comment revisions, its events (the state is the last event) and its links to later versions.
    // The comment text lives only in `annotation_revision`; the audit chain gets hashes (plan 3.4).
    Step {
        version: 2,
        up: r#"
CREATE TABLE plan.annotation (
    id uuid PRIMARY KEY,
    plan_id uuid NOT NULL REFERENCES plan.plan (id),
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    section_key text NOT NULL CHECK (length(section_key) <= 512),
    type text NOT NULL CHECK (type IN ('comment', 'correction', 'missing_requirement', 'scope_violation', 'risk', 'question', 'blocking_issue', 'acceptance_change', 'dependency', 'decision')),
    anchor_exact text NOT NULL CHECK (length(anchor_exact) BETWEEN 1 AND 16000),
    anchor_prefix text NOT NULL DEFAULT '' CHECK (length(anchor_prefix) <= 512),
    anchor_suffix text NOT NULL DEFAULT '' CHECK (length(anchor_suffix) <= 512),
    text_hash text NOT NULL CHECK (text_hash ~ '^[0-9a-f]{64}$'),
    start_offset integer NOT NULL CHECK (start_offset >= 0),
    end_offset integer NOT NULL CHECK (end_offset > start_offset),
    author_ref text NOT NULL CHECK (length(author_ref) BETWEEN 1 AND 256),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE plan.annotation_revision (
    annotation_id uuid NOT NULL REFERENCES plan.annotation (id),
    rev_no integer NOT NULL CHECK (rev_no >= 1),
    body text NOT NULL CHECK (length(body) <= 16384),
    editor_ref text NOT NULL CHECK (length(editor_ref) BETWEEN 1 AND 256),
    edited_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (annotation_id, rev_no)
);
CREATE TABLE plan.annotation_event (
    annotation_id uuid NOT NULL REFERENCES plan.annotation (id),
    seq integer NOT NULL CHECK (seq >= 1),
    event text NOT NULL CHECK (event IN ('opened', 'addressed', 'resolved', 'withdrawn', 'deleted')),
    resolution text NOT NULL DEFAULT 'none' CHECK (resolution IN ('none', 'accepted', 'rejected', 'deferred')),
    agent_response text CHECK (length(agent_response) <= 16384),
    actor_kind text NOT NULL CHECK (actor_kind IN ('user', 'agent', 'system')),
    actor_ref text NOT NULL CHECK (length(actor_ref) BETWEEN 1 AND 256),
    audit_seq bigint NOT NULL REFERENCES plan.audit_event (seq),
    at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (annotation_id, seq)
);
CREATE TABLE plan.annotation_link (
    annotation_id uuid NOT NULL REFERENCES plan.annotation (id),
    to_version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    seq integer NOT NULL CHECK (seq >= 1),
    outcome text NOT NULL CHECK (outcome IN ('carried', 'needs_reanchor', 'orphaned', 'reanchored_by_user')),
    section_key text CHECK (length(section_key) <= 512),
    start_offset integer CHECK (start_offset >= 0),
    end_offset integer CHECK (end_offset > start_offset),
    candidates jsonb NOT NULL DEFAULT '[]'::jsonb,
    audit_seq bigint NOT NULL REFERENCES plan.audit_event (seq),
    at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (annotation_id, to_version_id, seq),
    -- a place is given exactly when the annotation has one in the target version
    CHECK ((outcome IN ('carried', 'reanchored_by_user')) = (start_offset IS NOT NULL AND end_offset IS NOT NULL AND section_key IS NOT NULL))
);
CREATE INDEX annotation_version ON plan.annotation (version_id);
CREATE INDEX annotation_link_target ON plan.annotation_link (to_version_id);
CREATE TRIGGER annotation_append_only BEFORE UPDATE OR DELETE ON plan.annotation FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER annotation_revision_append_only BEFORE UPDATE OR DELETE ON plan.annotation_revision FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER annotation_event_append_only BEFORE UPDATE OR DELETE ON plan.annotation_event FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER annotation_link_append_only BEFORE UPDATE OR DELETE ON plan.annotation_link FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER annotation_no_truncate BEFORE TRUNCATE ON plan.annotation FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER annotation_revision_no_truncate BEFORE TRUNCATE ON plan.annotation_revision FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER annotation_event_no_truncate BEFORE TRUNCATE ON plan.annotation_event FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER annotation_link_no_truncate BEFORE TRUNCATE ON plan.annotation_link FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
"#,
        down: "DROP TABLE plan.annotation_link; DROP TABLE plan.annotation_event; DROP TABLE plan.annotation_revision; DROP TABLE plan.annotation;",
    },
    // PLR-F3 (WP1): the Approval Gate. Challenges, their one-time use, the decisions, the execution
    // authorizations and their events, and the minimal inbox event (plan ch. 15.4). All append-only.
    // A challenge is used once by a UNIQUE key in the database, not by a check in the code; a decision is
    // the person's (`actor_kind = 'user'`); the token itself is never stored, only its hash. The valid
    // approval is a derived query, not a stored flag. No foreign key leaves the schema.
    Step {
        version: 3,
        up: r#"
CREATE TABLE plan.challenge (
    id uuid PRIMARY KEY,
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    kind text NOT NULL CHECK (kind IN ('approve', 'request_changes', 'reject', 'revoke', 'authorize', 'revoke_execution')),
    content_sha256 text NOT NULL CHECK (content_sha256 ~ '^[0-9a-f]{64}$'),
    scope_sha256 text NOT NULL CHECK (scope_sha256 ~ '^[0-9a-f]{64}$'),
    findings_digest text NOT NULL CHECK (findings_digest ~ '^[0-9a-f]{64}$'),
    token_sha256 text NOT NULL CHECK (token_sha256 ~ '^[0-9a-f]{64}$'),
    gui_session_id text NOT NULL CHECK (length(gui_session_id) BETWEEN 1 AND 64),
    issued_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    CHECK (expires_at = issued_at + interval '60 seconds')
);
-- the one-time use is a database constraint: the second insert for a challenge fails, nothing is updated
CREATE TABLE plan.challenge_use (
    challenge_id uuid NOT NULL UNIQUE REFERENCES plan.challenge (id),
    used_at timestamptz NOT NULL DEFAULT now(),
    result_kind text NOT NULL CHECK (result_kind IN ('decision', 'execution_auth', 'execution_event')),
    result_id text NOT NULL CHECK (length(result_id) BETWEEN 1 AND 128)
);
CREATE TABLE plan.decision (
    id uuid PRIMARY KEY,
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    kind text NOT NULL CHECK (kind IN ('approve', 'request_changes', 'reject', 'revoke_approval')),
    comment text NOT NULL DEFAULT '' CHECK (length(comment) <= 16384 AND position(E'\\x00' IN comment) = 0),
    actor_kind text NOT NULL CHECK (actor_kind = 'user'),
    decided_by text NOT NULL CHECK (length(decided_by) BETWEEN 1 AND 256),
    decided_by_uid bigint NOT NULL CHECK (decided_by_uid >= 0),
    gui_session_id text NOT NULL CHECK (length(gui_session_id) BETWEEN 1 AND 64),
    challenge_id uuid NOT NULL UNIQUE REFERENCES plan.challenge (id),
    content_sha256 text NOT NULL CHECK (content_sha256 ~ '^[0-9a-f]{64}$'),
    scope_sha256 text NOT NULL CHECK (scope_sha256 ~ '^[0-9a-f]{64}$'),
    audit_seq bigint NOT NULL UNIQUE REFERENCES plan.audit_event (seq),
    at timestamptz NOT NULL DEFAULT now(),
    CHECK (kind = 'approve' OR length(btrim(comment)) >= 1)
);
CREATE TABLE plan.execution_auth (
    id uuid PRIMARY KEY,
    approval_decision_id uuid NOT NULL REFERENCES plan.decision (id),
    version_id uuid NOT NULL REFERENCES plan.plan_version (id),
    allowed_scope jsonb NOT NULL CHECK (jsonb_typeof(allowed_scope) = 'array' AND jsonb_array_length(allowed_scope) BETWEEN 1 AND 100),
    task_id text NOT NULL DEFAULT '' CHECK (length(task_id) <= 256),
    authorized_by text NOT NULL CHECK (length(authorized_by) BETWEEN 1 AND 256),
    authorized_by_uid bigint NOT NULL CHECK (authorized_by_uid >= 0),
    gui_session_id text NOT NULL CHECK (length(gui_session_id) BETWEEN 1 AND 64),
    challenge_id uuid NOT NULL UNIQUE REFERENCES plan.challenge (id),
    expires_at timestamptz,
    audit_seq bigint NOT NULL UNIQUE REFERENCES plan.audit_event (seq),
    at timestamptz NOT NULL DEFAULT now()
);
-- a revocation is a new event, never a change of the authorization; the agent's reports are data
CREATE TABLE plan.execution_event (
    auth_id uuid NOT NULL REFERENCES plan.execution_auth (id),
    seq integer NOT NULL CHECK (seq >= 1),
    kind text NOT NULL CHECK (kind IN ('revoked', 'started_reported', 'report', 'completed_reported')),
    actor_kind text NOT NULL CHECK (actor_kind IN ('user', 'agent')),
    actor_ref text NOT NULL DEFAULT '' CHECK (length(actor_ref) <= 256),
    gui_session_id text CHECK (length(gui_session_id) BETWEEN 1 AND 64),
    challenge_id uuid REFERENCES plan.challenge (id),
    report text NOT NULL DEFAULT '' CHECK (length(report) <= 16384 AND position(E'\\x00' IN report) = 0),
    audit_seq bigint NOT NULL REFERENCES plan.audit_event (seq),
    at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (auth_id, seq),
    -- only the person revokes, and says why; an agent's report is never a revocation
    CHECK (kind <> 'revoked' OR (actor_kind = 'user' AND challenge_id IS NOT NULL AND gui_session_id IS NOT NULL AND length(btrim(report)) >= 1))
);
CREATE UNIQUE INDEX execution_event_one_revocation ON plan.execution_event (auth_id) WHERE kind = 'revoked';
CREATE TABLE plan.inbox_event (
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('human_only_refused')),
    plan_id uuid,
    command text NOT NULL CHECK (length(command) BETWEEN 1 AND 128),
    channel text NOT NULL CHECK (length(channel) BETWEEN 1 AND 128),
    audit_seq bigint NOT NULL REFERENCES plan.audit_event (seq),
    at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX challenge_version ON plan.challenge (version_id);
CREATE INDEX decision_version ON plan.decision (version_id, audit_seq DESC);
CREATE INDEX execution_auth_version ON plan.execution_auth (version_id, audit_seq DESC);
CREATE FUNCTION plan.challenge_use_guard() RETURNS trigger LANGUAGE plpgsql AS $f$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM plan.challenge c WHERE c.id = NEW.challenge_id AND c.expires_at > clock_timestamp()) THEN
        RAISE EXCEPTION 'plan.challenge is expired' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$f$;
CREATE TRIGGER challenge_use_guard BEFORE INSERT ON plan.challenge_use FOR EACH ROW EXECUTE FUNCTION plan.challenge_use_guard();
CREATE TRIGGER challenge_append_only BEFORE UPDATE OR DELETE ON plan.challenge FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER challenge_use_append_only BEFORE UPDATE OR DELETE ON plan.challenge_use FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER decision_append_only BEFORE UPDATE OR DELETE ON plan.decision FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER execution_auth_append_only BEFORE UPDATE OR DELETE ON plan.execution_auth FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER execution_event_append_only BEFORE UPDATE OR DELETE ON plan.execution_event FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER inbox_event_append_only BEFORE UPDATE OR DELETE ON plan.inbox_event FOR EACH ROW EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER challenge_no_truncate BEFORE TRUNCATE ON plan.challenge FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER challenge_use_no_truncate BEFORE TRUNCATE ON plan.challenge_use FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER decision_no_truncate BEFORE TRUNCATE ON plan.decision FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER execution_auth_no_truncate BEFORE TRUNCATE ON plan.execution_auth FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER execution_event_no_truncate BEFORE TRUNCATE ON plan.execution_event FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
CREATE TRIGGER inbox_event_no_truncate BEFORE TRUNCATE ON plan.inbox_event FOR EACH STATEMENT EXECUTE FUNCTION plan.forbid_change();
-- the valid approval (plan 5.3) is derived, not stored: the latest decision of the version is an approval,
-- its recorded hashes are the version's, and the version is the latest of its plan (a revocation is a later decision)
CREATE FUNCTION plan.valid_approval(p_version uuid) RETURNS boolean LANGUAGE sql STABLE AS $f$
    SELECT COALESCE((
        SELECT d.kind = 'approve' AND d.content_sha256 = v.content_sha256 AND d.scope_sha256 = v.scope_sha256
               AND v.version_no = (SELECT max(w.version_no) FROM plan.plan_version w WHERE w.plan_id = v.plan_id)
        FROM plan.plan_version v JOIN plan.decision d ON d.version_id = v.id
        WHERE v.id = p_version ORDER BY d.audit_seq DESC LIMIT 1), false)
$f$;
-- the newest authorization of the version that has no `revoked` event (its own expiry is reported, not enforced here)
CREATE FUNCTION plan.open_execution_auth(p_version uuid) RETURNS uuid LANGUAGE sql STABLE AS $f$
    SELECT a.id FROM plan.execution_auth a
    WHERE a.version_id = p_version AND NOT EXISTS (SELECT 1 FROM plan.execution_event e WHERE e.auth_id = a.id AND e.kind = 'revoked')
    ORDER BY a.audit_seq DESC LIMIT 1
$f$;
"#,
        down: "DROP FUNCTION plan.open_execution_auth(uuid); DROP FUNCTION plan.valid_approval(uuid); DROP TABLE plan.inbox_event; DROP TABLE plan.execution_event; DROP TABLE plan.execution_auth; DROP TABLE plan.decision; DROP TABLE plan.challenge_use; DROP TABLE plan.challenge; DROP FUNCTION plan.challenge_use_guard();",
    },
];

const CACHE: &[Step] = &[Step {
    version: 1,
    up: r#"
CREATE SCHEMA cache;
-- the index of the content-addressed cache; the files stay on disk
CREATE TABLE cache.entry (
    key text PRIMARY KEY CHECK (length(key) BETWEEN 1 AND 256),
    file text NOT NULL CHECK (length(file) BETWEEN 1 AND 4096),
    size_bytes bigint NOT NULL CHECK (size_bytes >= 0),
    tier text NOT NULL CHECK (tier IN ('preview', 'final')),
    last_used_at timestamptz NOT NULL DEFAULT now(),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX entry_lru ON cache.entry (last_used_at, key);
"#,
    down: "DROP SCHEMA cache CASCADE;",
}];

/// The Media Intelligence index (CFA4-MEDIA-INTELLIGENCE-001 F1, DATA-PG 4.5, F0.4). Purely derived
/// data (P9): the `.fcproj` wins, and the whole schema can be dropped and rebuilt. No foreign key
/// leaves the schema (one migration owner per schema); `model_id` and `weight_sha256` name rows of
/// `ai.model` by value. Time is `cfa4_time::Tick` as `bigint`. `mi.embedding` needs pgvector and is
/// created by a later step that tolerates a cluster without the extension.
const MI: &[Step] = &[
    Step {
        version: 1,
        up: r#"
CREATE SCHEMA mi;
-- one row per media file, identified by its content hash, never by its path (R1: `sha256s1`);
-- until the background indexer has computed the hash the asset is `pending_hash` and has none
CREATE TABLE mi.asset (
    id uuid PRIMARY KEY,
    hash_alg text CHECK (hash_alg IN ('sha256s1', 'sha256')),
    content_hash bytea CHECK (length(content_hash) = 32),
    last_path text CHECK (length(last_path) BETWEEN 1 AND 4096),
    duration_ticks bigint CHECK (duration_ticks >= 0),
    index_state text NOT NULL CHECK (index_state IN ('pending_hash', 'pending', 'indexing', 'indexed', 'failed')),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (hash_alg, content_hash),
    CHECK ((hash_alg IS NULL) = (content_hash IS NULL)),
    CHECK (index_state = 'pending_hash' OR content_hash IS NOT NULL)
);
-- which project files use an asset; `project_id` stays empty until the `.fcproj` has a stable id
CREATE TABLE mi.project_link (
    asset_id uuid NOT NULL REFERENCES mi.asset (id) ON DELETE CASCADE,
    project_path text NOT NULL CHECK (length(project_path) BETWEEN 1 AND 4096),
    project_id uuid,
    media_item_ref text NOT NULL CHECK (length(media_item_ref) BETWEEN 1 AND 256),
    seen_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (asset_id, project_path, media_item_ref)
);
-- a rebuild writes a new generation next to the active one and swaps them in one transaction
-- (AC-09): the old generation stays searchable until the new one is complete
CREATE TABLE mi.index_generation (
    asset_id uuid NOT NULL REFERENCES mi.asset (id) ON DELETE CASCADE,
    generation bigint NOT NULL CHECK (generation >= 1),
    state text NOT NULL CHECK (state IN ('building', 'active', 'retired')),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (asset_id, generation)
);
CREATE UNIQUE INDEX index_generation_active ON mi.index_generation (asset_id) WHERE state = 'active';
CREATE TABLE mi.segment (
    id uuid PRIMARY KEY,
    asset_id uuid NOT NULL,
    generation bigint NOT NULL,
    start_tick bigint NOT NULL CHECK (start_tick >= 0),
    end_tick bigint NOT NULL,
    kind text NOT NULL CHECK (kind IN ('shot', 'scene', 'speech', 'silence', 'music')),
    provenance text NOT NULL CHECK (provenance IN ('HUMAN', 'AI_GENERATED', 'AI_TRANSFORMED', 'AI_DERIVED_HUMAN_EDITED', 'SOURCE_DERIVED', 'MACHINE_EXTRACTED', 'MIXED', 'UNKNOWN')),
    CHECK (start_tick < end_tick),
    FOREIGN KEY (asset_id, generation) REFERENCES mi.index_generation (asset_id, generation) ON DELETE CASCADE
);
CREATE INDEX segment_asset ON mi.segment (asset_id, generation, start_tick);
-- the text is derived (P8); the language-neutral `simple` configuration, because one film mixes languages
CREATE TABLE mi.transcript (
    segment_id uuid PRIMARY KEY REFERENCES mi.segment (id) ON DELETE CASCADE,
    text text NOT NULL CHECK (length(text) <= 65536),
    lang text CHECK (length(lang) BETWEEN 2 AND 35),
    speaker integer CHECK (speaker >= 0),
    speaker_name text CHECK (length(speaker_name) <= 256),
    confidence real CHECK (confidence BETWEEN 0 AND 1),
    source_rev text CHECK (length(source_rev) <= 256),
    tsv tsvector GENERATED ALWAYS AS (to_tsvector('simple', text)) STORED
);
CREATE INDEX transcript_tsv ON mi.transcript USING gin (tsv);
CREATE TABLE mi.tag (
    id bigserial PRIMARY KEY,
    segment_id uuid NOT NULL REFERENCES mi.segment (id) ON DELETE CASCADE,
    label text NOT NULL CHECK (length(label) BETWEEN 1 AND 256),
    confidence real CHECK (confidence BETWEEN 0 AND 1),
    implementation text NOT NULL CHECK (length(implementation) BETWEEN 1 AND 128),
    model_id uuid,
    provenance text NOT NULL CHECK (provenance IN ('HUMAN', 'AI_GENERATED', 'AI_TRANSFORMED', 'AI_DERIVED_HUMAN_EDITED', 'SOURCE_DERIVED', 'MACHINE_EXTRACTED', 'MIXED', 'UNKNOWN'))
);
CREATE INDEX tag_label ON mi.tag (label);
CREATE INDEX tag_segment ON mi.tag (segment_id);
-- the proof behind every machine finding (AC-08); a score is never shown as fact
CREATE TABLE mi.evidence (
    id bigserial PRIMARY KEY,
    segment_id uuid NOT NULL REFERENCES mi.segment (id) ON DELETE CASCADE,
    kind text NOT NULL CHECK (length(kind) BETWEEN 1 AND 64),
    model_id uuid,
    confidence real CHECK (confidence BETWEEN 0 AND 1),
    provenance_class text NOT NULL CHECK (provenance_class IN ('HUMAN', 'AI_GENERATED', 'AI_TRANSFORMED', 'AI_DERIVED_HUMAN_EDITED', 'SOURCE_DERIVED', 'MACHINE_EXTRACTED', 'MIXED', 'UNKNOWN')),
    review_state text NOT NULL DEFAULT 'unreviewed' CHECK (review_state IN ('unreviewed', 'confirmed', 'rejected')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX evidence_segment ON mi.evidence (segment_id);
-- an embedding model; `vector` indexes up to 2000 dimensions, `halfvec` up to 4000 (pgvector 0.8 HNSW, P10)
CREATE TABLE mi.embedding_model (
    id uuid PRIMARY KEY,
    implementation text NOT NULL CHECK (length(implementation) BETWEEN 1 AND 128),
    weight_sha256 text NOT NULL CHECK (weight_sha256 ~ '^[0-9a-f]{64}$'),
    dims integer NOT NULL CHECK (dims >= 1),
    metric text NOT NULL CHECK (metric IN ('cosine', 'l2', 'ip')),
    storage text NOT NULL CHECK (storage IN ('vector', 'halfvec')),
    modality text NOT NULL CHECK (modality IN ('image', 'text', 'audio')),
    index_name text CHECK (length(index_name) <= 63),
    state text NOT NULL CHECK (state IN ('new', 'indexing', 'ready', 'failed')),
    CHECK ((storage = 'vector' AND dims <= 2000) OR (storage = 'halfvec' AND dims <= 4000)),
    UNIQUE (implementation, weight_sha256, modality)
);
-- face embeddings only after the person switched them on for the project
CREATE TABLE mi.face_consent (
    project_ref text PRIMARY KEY CHECK (length(project_ref) BETWEEN 1 AND 4096),
    enabled boolean NOT NULL DEFAULT false,
    enabled_at timestamptz,
    enabled_by text CHECK (length(enabled_by) <= 256),
    CHECK (NOT enabled OR (enabled_at IS NOT NULL AND enabled_by IS NOT NULL))
);
-- where an `index` task stopped: one row per finished stage; the queue's own `tasks.checkpoint`
-- stays in the `tasks` schema (one schema, one migration owner)
CREATE TABLE mi.job_checkpoint (
    task_id text NOT NULL CHECK (length(task_id) BETWEEN 1 AND 256),
    stage bigint NOT NULL CHECK (stage >= 0),
    asset_id uuid NOT NULL,
    generation bigint NOT NULL,
    detail jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (pg_column_size(detail) <= 65536),
    at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (task_id, stage),
    FOREIGN KEY (asset_id, generation) REFERENCES mi.index_generation (asset_id, generation) ON DELETE CASCADE
);
"#,
        down: "DROP SCHEMA mi CASCADE;",
    },
    // DM-12: what a re-scan found out about a file (moved, rewritten, gone, back); the rows are history,
    // never an input of a search
    Step {
        version: 2,
        up: r#"
CREATE TABLE mi.change_event (
    id bigserial PRIMARY KEY,
    asset_id uuid NOT NULL REFERENCES mi.asset (id) ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('moved', 'content_changed', 'missing', 'restored')),
    old_path text CHECK (length(old_path) BETWEEN 1 AND 4096),
    new_path text CHECK (length(new_path) BETWEEN 1 AND 4096),
    -- `content_changed`: the asset that now holds the path
    successor uuid,
    at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX change_event_asset ON mi.change_event (asset_id, id);
"#,
        down: "DROP TABLE mi.change_event;",
    },
];

const LEDGER: &str = "CREATE SCHEMA IF NOT EXISTS cfa4_store;
CREATE TABLE IF NOT EXISTS cfa4_store.migration (
    component text NOT NULL,
    version integer NOT NULL,
    applied_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (component, version)
);";

/// Serialises migrations of concurrent CFA4 processes (a transaction-scoped advisory lock).
const LOCK: &str = "SELECT pg_advisory_xact_lock(4364100)";

async fn applied(client: &tokio_postgres::Transaction<'_>, component: &str) -> Result<u32, StoreError> {
    let row = client
        .query_one("SELECT COALESCE(MAX(version), 0) FROM cfa4_store.migration WHERE component = $1", &[&component])
        .await
        .map_err(StoreError::postgres)?;
    let v: i32 = row.try_get(0).map_err(StoreError::postgres)?;
    Ok(u32::try_from(v).unwrap_or(0))
}

const LEDGER_OWNER: &str = "cfa4_owner_cfa4_store";

pub(crate) async fn up(store: &Store) -> Result<Vec<(String, u32)>, StoreError> {
    let mut client = store.client().await?;
    let mut done = Vec::new();
    for (component, steps) in components() {
        for step in *steps {
            let tx = client.transaction().await.map_err(StoreError::postgres)?;
            role::assume(&tx, LEDGER_OWNER).await?;
            tx.batch_execute(LEDGER).await.map_err(StoreError::postgres)?;
            tx.execute(LOCK, &[]).await.map_err(StoreError::postgres)?;
            if applied(&tx, component).await? >= step.version {
                tx.rollback().await.map_err(StoreError::postgres)?;
                continue;
            }
            let owner = format!("cfa4_owner_{component}");
            role::assume(&tx, &owner).await?;
            let fail =
                |e: tokio_postgres::Error| StoreError::Migration { component: (*component).into(), version: step.version, detail: crate::postgres_detail(&e) };
            tx.batch_execute(step.up).await.map_err(fail)?;
            role::assume(&tx, LEDGER_OWNER).await?;
            let version = i32::try_from(step.version).unwrap_or(i32::MAX);
            tx.execute("INSERT INTO cfa4_store.migration (component, version) VALUES ($1, $2)", &[component, &version]).await.map_err(fail)?;
            tx.commit().await.map_err(fail)?;
            done.push(((*component).to_owned(), step.version));
        }
        if *component == "mi" {
            ensure_mi_vectors(&mut client).await?;
        }
        ensure_app_privileges(&mut client, component).await?;
    }
    Ok(done)
}

/// `mi.embedding` (CFA4-MEDIA-INTELLIGENCE-001 F1, PG-4): the vectors need the pgvector extension, so
/// the table is created here and not in a numbered step. A cluster without pgvector skips it and
/// the next `migrate` creates it once the extension is there; nothing else in `mi` depends on it.
/// `cfa4-db-setup` creates the extension as superuser (it is not a trusted extension); in a
/// throw-away superuser cluster the `CREATE EXTENSION` below does it.
///
/// A vector is stored at full precision; a `halfvec` model casts it in its index and in its
/// queries (`mi.embedding_model.storage`), so the table needs one column only. The vector has no
/// fixed dimension: models differ, and each model's partial HNSW index casts to its own.
const MI_VECTORS: &str = r#"
DO $do$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'vector')
       AND EXISTS (SELECT 1 FROM pg_available_extensions WHERE name = 'vector') THEN
        BEGIN
            CREATE EXTENSION vector SCHEMA public;
        EXCEPTION WHEN insufficient_privilege THEN
            NULL;
        END;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'vector') THEN
        CREATE TABLE IF NOT EXISTS mi.embedding (
            segment_id uuid NOT NULL REFERENCES mi.segment (id) ON DELETE CASCADE,
            model_id uuid NOT NULL REFERENCES mi.embedding_model (id) ON DELETE CASCADE,
            vec public.vector NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (segment_id, model_id)
        );
    END IF;
END
$do$;
"#;

async fn ensure_mi_vectors(client: &mut Object) -> Result<(), StoreError> {
    let tx = client.transaction().await.map_err(StoreError::postgres)?;
    let row = tx.query_one("SELECT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = 'mi')", &[]).await.map_err(StoreError::postgres)?;
    let ready: bool = row.try_get(0).map_err(StoreError::postgres)?;
    if !ready {
        tx.rollback().await.map_err(StoreError::postgres)?;
        return Ok(());
    }
    role::assume(&tx, "cfa4_owner_mi").await?;
    let fail = |e: tokio_postgres::Error| StoreError::Migration { component: "mi".into(), version: 0, detail: crate::postgres_detail(&e) };
    tx.batch_execute(MI_VECTORS).await.map_err(fail)?;
    tx.commit().await.map_err(StoreError::postgres)?;
    Ok(())
}

/// Table rights for `cfa4_app_<component>` once that role and the schema exist. Idempotent, and
/// not a migration version: a cluster without the role model (the throw-away superuser) skips it.
async fn ensure_app_privileges(client: &mut Object, component: &str) -> Result<(), StoreError> {
    let app = format!("cfa4_app_{component}");
    let owner = format!("cfa4_owner_{component}");
    let tx = client.transaction().await.map_err(StoreError::postgres)?;
    let row = tx
        .query_one(
            "SELECT (SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)) AND (SELECT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = $2))",
            &[&app, &component],
        )
        .await
        .map_err(StoreError::postgres)?;
    let ready: bool = row.try_get(0).map_err(StoreError::postgres)?;
    if !ready {
        tx.rollback().await.map_err(StoreError::postgres)?;
        return Ok(());
    }
    role::assume(&tx, &owner).await?;
    let row = tx
        .query_one(
            "SELECT format('GRANT USAGE ON SCHEMA %I TO %I; GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA %I TO %I; GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA %I TO %I;', $1::text, $2::text, $1::text, $2::text, $1::text, $2::text)",
            &[&component, &app],
        )
        .await
        .map_err(StoreError::postgres)?;
    let sql: String = row.try_get(0).map_err(StoreError::postgres)?;
    if !sql.starts_with("GRANT ") || sql.matches(';').count() != 3 {
        return Err(StoreError::Query { detail: "refusing an unexpected GRANT statement".into() });
    }
    tx.batch_execute(&sql).await.map_err(StoreError::postgres)?;
    if component == "plan" {
        // append-only tables: the app role may INSERT and SELECT only; the sightings column of the
        // session reference is the one update it keeps (plan ch. 5.2). Fixed text, no input.
        tx.batch_execute(
            "REVOKE UPDATE, DELETE ON plan.plan, plan.plan_version, plan.plan_section, plan.audit_event, plan.version_state_event, \
             plan.annotation, plan.annotation_revision, plan.annotation_event, plan.annotation_link, \
             plan.challenge, plan.challenge_use, plan.decision, plan.execution_auth, plan.execution_event, plan.inbox_event FROM cfa4_app_plan; \
             REVOKE UPDATE, DELETE ON plan.agent_session_ref FROM cfa4_app_plan; \
             GRANT UPDATE (last_seen_at) ON plan.agent_session_ref TO cfa4_app_plan;",
        )
        .await
        .map_err(StoreError::postgres)?;
    }
    tx.commit().await.map_err(StoreError::postgres)?;
    Ok(())
}

pub(crate) async fn down(store: &Store, component: &str) -> Result<Option<u32>, StoreError> {
    let Some((_, steps)) = components().iter().find(|(c, _)| *c == component) else {
        return Err(StoreError::Query { detail: format!("unknown component {component}") });
    };
    let mut client = store.client().await?;
    let tx = client.transaction().await.map_err(StoreError::postgres)?;
    role::assume(&tx, LEDGER_OWNER).await?;
    tx.batch_execute(LEDGER).await.map_err(StoreError::postgres)?;
    tx.execute(LOCK, &[]).await.map_err(StoreError::postgres)?;
    let current = applied(&tx, component).await?;
    if current == 0 {
        tx.rollback().await.map_err(StoreError::postgres)?;
        return Ok(None);
    }
    let Some(step) = steps.iter().find(|s| s.version == current) else {
        return Err(StoreError::Migration { component: component.into(), version: current, detail: "applied by a newer CFA4: no down step here".into() });
    };
    let fail = |e: tokio_postgres::Error| StoreError::Migration { component: component.into(), version: current, detail: crate::postgres_detail(&e) };
    let owner = format!("cfa4_owner_{component}");
    role::assume(&tx, &owner).await?;
    tx.batch_execute(step.down).await.map_err(fail)?;
    role::assume(&tx, LEDGER_OWNER).await?;
    let version = i32::try_from(current).unwrap_or(i32::MAX);
    tx.execute("DELETE FROM cfa4_store.migration WHERE component = $1 AND version = $2", &[&component, &version]).await.map_err(fail)?;
    tx.commit().await.map_err(fail)?;
    Ok(Some(current))
}
