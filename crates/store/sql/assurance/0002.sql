-- A person's judgement of a manual rule (CFA4-AUDIT-PROJECT-001, plan 4.1; R5.12). The stored
-- report of the run is not changed: the judgement is listed next to it.
CREATE TABLE cfa4_assurance.verdict (
    id bigserial PRIMARY KEY,
    run_id uuid NOT NULL,
    rule_id text NOT NULL,
    scope text NOT NULL,
    status text NOT NULL CHECK (status IN ('PASS', 'FAIL')),
    note text NOT NULL CHECK (length(note) BETWEEN 1 AND 4096),
    evidence text NOT NULL REFERENCES cfa4_assurance.evidence (sha256),
    actor text NOT NULL CHECK (length(actor) BETWEEN 1 AND 256),
    at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (run_id, rule_id, scope) REFERENCES cfa4_assurance.result (run_id, rule_id, scope)
);
CREATE INDEX verdict_run ON cfa4_assurance.verdict (run_id, id);
