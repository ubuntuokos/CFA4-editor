CREATE SCHEMA cfa4_assurance;
CREATE TABLE cfa4_assurance.run (
    run_id uuid PRIMARY KEY,
    profile text NOT NULL CHECK (length(profile) BETWEEN 1 AND 64),
    actor text NOT NULL CHECK (length(actor) BETWEEN 1 AND 256),
    started_at text NOT NULL CHECK (length(started_at) BETWEEN 1 AND 40),
    ruleset_sha256 text NOT NULL CHECK (ruleset_sha256 ~ '^[0-9a-f]{64}$'),
    status text NOT NULL CHECK (status IN ('PASS', 'FAIL', 'BLOCKED', 'NOT_TESTED', 'NOT_APPLICABLE')),
    report jsonb NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE cfa4_assurance.rule_snapshot (
    ruleset_sha256 text NOT NULL CHECK (ruleset_sha256 ~ '^[0-9a-f]{64}$'),
    rule_id text NOT NULL CHECK (length(rule_id) BETWEEN 1 AND 32),
    rule jsonb NOT NULL,
    PRIMARY KEY (ruleset_sha256, rule_id)
);
CREATE TABLE cfa4_assurance.evidence (
    sha256 text PRIMARY KEY CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    level text NOT NULL CHECK (level IN ('declared', 'configured', 'tested')),
    kind text NOT NULL CHECK (length(kind) BETWEEN 1 AND 64),
    source text NOT NULL CHECK (length(source) <= 4096),
    bytes bigint NOT NULL CHECK (bytes >= 0),
    captured_at text NOT NULL CHECK (length(captured_at) BETWEEN 1 AND 40)
);
CREATE TABLE cfa4_assurance.result (
    run_id uuid NOT NULL REFERENCES cfa4_assurance.run (run_id),
    rule_id text NOT NULL CHECK (length(rule_id) BETWEEN 1 AND 32),
    scope text NOT NULL CHECK (length(scope) BETWEEN 1 AND 256),
    status text NOT NULL CHECK (status IN ('PASS', 'FAIL', 'BLOCKED', 'NOT_TESTED', 'NOT_APPLICABLE')),
    reason text,
    justification text,
    finding_id text,
    fingerprint text,
    evidence text[] NOT NULL DEFAULT '{}',
    PRIMARY KEY (run_id, rule_id, scope),
    CONSTRAINT pass_and_fail_need_evidence CHECK (status NOT IN ('PASS', 'FAIL') OR cardinality(evidence) > 0),
    CONSTRAINT fail_needs_a_finding CHECK (status <> 'FAIL' OR finding_id IS NOT NULL),
    CONSTRAINT blocked_and_not_tested_need_a_reason CHECK (status NOT IN ('BLOCKED', 'NOT_TESTED') OR reason IS NOT NULL),
    CONSTRAINT not_applicable_needs_a_justification CHECK (status <> 'NOT_APPLICABLE' OR justification IS NOT NULL)
);
CREATE TABLE cfa4_assurance.finding (
    finding_id text PRIMARY KEY CHECK (length(finding_id) BETWEEN 1 AND 64),
    rule_id text NOT NULL,
    scope text NOT NULL,
    severity text NOT NULL CHECK (severity IN ('INFO', 'LOW', 'MEDIUM', 'HIGH', 'BLOCKER')),
    location text NOT NULL CHECK (length(location) <= 4096),
    message text NOT NULL CHECK (length(message) <= 8192)
);
-- the state of a finding is its newest event
CREATE TABLE cfa4_assurance.finding_event (
    id bigserial PRIMARY KEY,
    finding_id text NOT NULL REFERENCES cfa4_assurance.finding (finding_id),
    state text NOT NULL CHECK (state IN ('open', 'fix_claimed', 'verified', 'reopened')),
    run_id uuid REFERENCES cfa4_assurance.run (run_id),
    at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX finding_event_finding ON cfa4_assurance.finding_event (finding_id, id);
CREATE TABLE cfa4_assurance.legacy_record (
    key text PRIMARY KEY CHECK (key ~ '^[0-9a-f]{64}$'),
    sha256 text NOT NULL,
    original_status text,
    mapped text NOT NULL CHECK (mapped IN ('PASS', 'FAIL', 'BLOCKED', 'NOT_TESTED', 'NOT_APPLICABLE')),
    reason text,
    validity text NOT NULL CHECK (validity IN ('valid', 'stale', 'unknown')),
    original jsonb NOT NULL,
    imported_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE cfa4_assurance.exception_note (
    id bigserial PRIMARY KEY,
    finding_id text NOT NULL REFERENCES cfa4_assurance.finding (finding_id),
    reference text NOT NULL CHECK (length(reference) BETWEEN 1 AND 4096),
    expires_on date NOT NULL,
    at timestamptz NOT NULL DEFAULT now()
);
