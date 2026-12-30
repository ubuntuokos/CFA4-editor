//! The `cfa4_assurance` schema (CFA4-AUDIT-PROJECT-001, plan ch. 5): runs, results, findings,
//! evidence descriptions and earlier audits. Rows are only added.

use cfa4_assurance::legacy::{self, LegacyRecord};
use cfa4_assurance::{Evidence, Outcome, RuleSet, Run, Status, report};
use serde_json::Value;
use tokio_postgres::Transaction;

use crate::{Store, StoreError};

/// The most runs one listing returns.
const MAX_LIST: i64 = 500;

/// One line of the run history.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRow {
    pub run_id: String,
    pub profile: String,
    pub started_at: String,
    pub status: String,
}

/// A finding with its newest state.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingRow {
    pub finding_id: String,
    pub rule_id: String,
    pub scope: String,
    pub severity: String,
    pub location: String,
    pub message: String,
    pub state: String,
}

/// A person's judgement of a manual rule.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerdictRow {
    pub rule_id: String,
    pub scope: String,
    pub status: String,
    pub note: String,
    pub evidence: String,
    pub actor: String,
}

/// What a person judged, with the evidence already in the evidence store.
#[derive(Debug, Clone)]
pub struct NewVerdict<'a> {
    pub run_id: &'a str,
    pub rule_id: &'a str,
    pub scope: &'a str,
    pub status: Status,
    pub note: &'a str,
    pub actor: &'a str,
    pub evidence: &'a Evidence,
}

#[derive(Clone)]
pub struct AssuranceStore {
    store: Store,
}

fn refused(e: impl std::fmt::Display) -> StoreError {
    StoreError::Query { detail: e.to_string() }
}

impl Store {
    pub fn assurance(&self) -> AssuranceStore {
        AssuranceStore { store: self.clone() }
    }
}

impl AssuranceStore {
    /// Store a finished run, its report, its findings and their new states, in one transaction.
    pub async fn save_run(&self, rules: &RuleSet, run: &Run) -> Result<(), StoreError> {
        let report = report::report(run).map_err(refused)?;
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO cfa4_assurance.run (run_id, profile, actor, started_at, ruleset_sha256, status, report) \
             VALUES ($1::text::uuid, $2, $3, $4, $5, $6, $7)",
            &[&run.meta.run_id, &run.meta.profile, &run.meta.actor, &run.meta.started_at, &run.ruleset_sha256, &run.status().as_str(), &report],
        )
        .await
        .map_err(StoreError::postgres)?;
        for rule in rules.iter() {
            let value = serde_json::to_value(rule).map_err(refused)?;
            tx.execute(
                "INSERT INTO cfa4_assurance.rule_snapshot (ruleset_sha256, rule_id, rule) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
                &[&run.ruleset_sha256, &rule.id, &value],
            )
            .await
            .map_err(StoreError::postgres)?;
        }
        for result in &run.results {
            let evidence: Vec<&str> = result.outcome.evidence().iter().map(|e| e.sha256.as_str()).collect();
            for e in result.outcome.evidence() {
                let bytes = i64::try_from(e.bytes).unwrap_or(i64::MAX);
                tx.execute(
                    "INSERT INTO cfa4_assurance.evidence (sha256, level, kind, source, bytes, captured_at) \
                     VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
                    &[&e.sha256, &e.level.as_str(), &e.kind, &e.source, &bytes, &e.captured_at],
                )
                .await
                .map_err(StoreError::postgres)?;
            }
            let (reason, justification) = match &result.outcome {
                Outcome::Blocked { reason, .. } | Outcome::NotTested { reason, .. } => (Some(reason.as_str()), None),
                Outcome::NotApplicable { justification } => (None, Some(justification.as_str())),
                _ => (None, None),
            };
            tx.execute(
                "INSERT INTO cfa4_assurance.result (run_id, rule_id, scope, status, reason, justification, finding_id, fingerprint, evidence) \
                 VALUES ($1::text::uuid, $2, $3, $4, $5, $6, $7, $8, $9)",
                &[
                    &run.meta.run_id,
                    &result.rule_id,
                    &result.scope,
                    &result.outcome.status().as_str(),
                    &reason,
                    &justification,
                    &result.finding_id,
                    &result.fingerprint,
                    &evidence,
                ],
            )
            .await
            .map_err(StoreError::postgres)?;
            if let (Outcome::Fail { location, message, .. }, Some(id)) = (&result.outcome, &result.finding_id) {
                tx.execute(
                    "INSERT INTO cfa4_assurance.finding (finding_id, rule_id, scope, severity, location, message) \
                     VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
                    &[id, &result.rule_id, &result.scope, &result.severity.as_str(), location, message],
                )
                .await
                .map_err(StoreError::postgres)?;
                match newest_state(&tx, id).await?.as_deref() {
                    None => add_event(&tx, id, "open", &run.meta.run_id).await?,
                    Some("verified" | "fix_claimed") => add_event(&tx, id, "reopened", &run.meta.run_id).await?,
                    _ => {}
                }
            }
            // A finding is closed only by a later run in which its rule passes in that scope.
            if result.outcome.status() == Status::Pass {
                let rows = tx
                    .query("SELECT finding_id FROM cfa4_assurance.finding WHERE rule_id = $1 AND scope = $2", &[&result.rule_id, &result.scope])
                    .await
                    .map_err(StoreError::postgres)?;
                for row in rows {
                    let id: String = row.try_get(0).map_err(StoreError::postgres)?;
                    if newest_state(&tx, &id).await?.is_some_and(|s| s != "verified") {
                        add_event(&tx, &id, "verified", &run.meta.run_id).await?;
                    }
                }
            }
        }
        tx.commit().await.map_err(StoreError::postgres)
    }

    /// The stored report of a run, checked against its own digest.
    pub async fn report(&self, run_id: &str) -> Result<Option<Value>, StoreError> {
        let client = self.store.client().await?;
        let row = client.query_opt("SELECT report FROM cfa4_assurance.run WHERE run_id::text = $1", &[&run_id]).await.map_err(StoreError::postgres)?;
        let Some(row) = row else { return Ok(None) };
        let value: Value = row.try_get(0).map_err(StoreError::postgres)?;
        report::verify(&value).map_err(refused)?;
        Ok(Some(value))
    }

    /// The newest runs first.
    pub async fn runs(&self) -> Result<Vec<RunRow>, StoreError> {
        let client = self.store.client().await?;
        let rows = client
            .query("SELECT run_id::text, profile, started_at, status FROM cfa4_assurance.run ORDER BY started_at DESC, run_id DESC LIMIT $1", &[&MAX_LIST])
            .await
            .map_err(StoreError::postgres)?;
        rows.iter()
            .map(|r| {
                Ok(RunRow {
                    run_id: r.try_get(0).map_err(StoreError::postgres)?,
                    profile: r.try_get(1).map_err(StoreError::postgres)?,
                    started_at: r.try_get(2).map_err(StoreError::postgres)?,
                    status: r.try_get(3).map_err(StoreError::postgres)?,
                })
            })
            .collect()
    }

    /// Add earlier audits; a record that is already there is left alone. The number added.
    pub async fn import_legacy(&self, records: &[LegacyRecord]) -> Result<u64, StoreError> {
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let mut added = 0u64;
        for record in records {
            let key = legacy::record_key(record).map_err(refused)?;
            added = added.saturating_add(
                tx.execute(
                    "INSERT INTO cfa4_assurance.legacy_record (key, sha256, original_status, mapped, reason, validity, original) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
                    &[
                        &key,
                        &record.sha256,
                        &record.original_status,
                        &record.mapped.as_str(),
                        &record.reason.map(cfa4_assurance::Reason::as_str),
                        &record.validity.as_str(),
                        &record.original,
                    ],
                )
                .await
                .map_err(StoreError::postgres)?,
            );
        }
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(added)
    }

    /// Record a judgement of a manual rule about one result of a stored run. Only the GUI's own
    /// `human_only` path calls this (R5.12).
    pub async fn record_verdict(&self, rules: &RuleSet, v: &NewVerdict<'_>) -> Result<(), StoreError> {
        let rule = rules.get(v.rule_id).map_err(refused)?;
        if !rule.manual {
            return Err(refused(format!("{} is judged by the engine, not by a person", v.rule_id)));
        }
        if !matches!(v.status, Status::Pass | Status::Fail) || v.evidence.level < rule.required_level {
            return Err(refused("a judgement is PASS or FAIL, with evidence of the required level"));
        }
        let mut client = self.store.client().await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let e = v.evidence;
        let bytes = i64::try_from(e.bytes).unwrap_or(i64::MAX);
        tx.execute(
            "INSERT INTO cfa4_assurance.evidence (sha256, level, kind, source, bytes, captured_at) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
            &[&e.sha256, &e.level.as_str(), &e.kind, &e.source, &bytes, &e.captured_at],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.execute(
            "INSERT INTO cfa4_assurance.verdict (run_id, rule_id, scope, status, note, evidence, actor) \
             VALUES ($1::text::uuid, $2, $3, $4, $5, $6, $7)",
            &[&v.run_id, &v.rule_id, &v.scope, &v.status.as_str(), &v.note, &e.sha256, &v.actor],
        )
        .await
        .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)
    }

    /// The judgements about a run, oldest first: the last one for a rule and scope counts.
    pub async fn verdicts(&self, run_id: &str) -> Result<Vec<VerdictRow>, StoreError> {
        let client = self.store.client().await?;
        let rows = client
            .query("SELECT rule_id, scope, status, note, evidence, actor FROM cfa4_assurance.verdict WHERE run_id::text = $1 ORDER BY id", &[&run_id])
            .await
            .map_err(StoreError::postgres)?;
        rows.iter()
            .map(|r| {
                Ok(VerdictRow {
                    rule_id: r.try_get(0).map_err(StoreError::postgres)?,
                    scope: r.try_get(1).map_err(StoreError::postgres)?,
                    status: r.try_get(2).map_err(StoreError::postgres)?,
                    note: r.try_get(3).map_err(StoreError::postgres)?,
                    evidence: r.try_get(4).map_err(StoreError::postgres)?,
                    actor: r.try_get(5).map_err(StoreError::postgres)?,
                })
            })
            .collect()
    }

    /// Every finding with its newest state.
    pub async fn findings(&self) -> Result<Vec<FindingRow>, StoreError> {
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT f.finding_id, f.rule_id, f.scope, f.severity, f.location, f.message, \
                 (SELECT e.state FROM cfa4_assurance.finding_event e WHERE e.finding_id = f.finding_id ORDER BY e.id DESC LIMIT 1) \
                 FROM cfa4_assurance.finding f ORDER BY f.rule_id, f.scope, f.finding_id LIMIT $1",
                &[&MAX_LIST],
            )
            .await
            .map_err(StoreError::postgres)?;
        rows.iter()
            .map(|r| {
                Ok(FindingRow {
                    finding_id: r.try_get(0).map_err(StoreError::postgres)?,
                    rule_id: r.try_get(1).map_err(StoreError::postgres)?,
                    scope: r.try_get(2).map_err(StoreError::postgres)?,
                    severity: r.try_get(3).map_err(StoreError::postgres)?,
                    location: r.try_get(4).map_err(StoreError::postgres)?,
                    message: r.try_get(5).map_err(StoreError::postgres)?,
                    state: r.try_get::<_, Option<String>>(6).map_err(StoreError::postgres)?.unwrap_or_default(),
                })
            })
            .collect()
    }

    /// The original records of the imported earlier audits, ordered by content hash.
    pub async fn legacy_originals(&self) -> Result<Vec<Value>, StoreError> {
        let client = self.store.client().await?;
        let rows = client.query("SELECT original FROM cfa4_assurance.legacy_record ORDER BY sha256, key", &[]).await.map_err(StoreError::postgres)?;
        rows.iter().map(|r| r.try_get(0).map_err(StoreError::postgres)).collect()
    }

    /// The imported earlier audits with what each counts as today next to its own status.
    pub async fn legacy_rows(&self) -> Result<Vec<serde_json::Value>, StoreError> {
        let client = self.store.client().await?;
        let rows = client
            .query(
                "SELECT jsonb_build_object('label', original->>'label', \
                 'path', concat_ws(' / ', original->'instances'->0->>'repo', original->'instances'->0->>'path'), \
                 'originalStatus', original_status, 'mapped', mapped, 'validity', validity) \
                 FROM cfa4_assurance.legacy_record ORDER BY sha256, key LIMIT $1",
                &[&MAX_LIST],
            )
            .await
            .map_err(StoreError::postgres)?;
        rows.iter().map(|r| r.try_get(0).map_err(StoreError::postgres)).collect()
    }
}

async fn newest_state(tx: &Transaction<'_>, finding: &str) -> Result<Option<String>, StoreError> {
    let row = tx
        .query_opt("SELECT state FROM cfa4_assurance.finding_event WHERE finding_id = $1 ORDER BY id DESC LIMIT 1", &[&finding])
        .await
        .map_err(StoreError::postgres)?;
    row.map(|r| r.try_get(0).map_err(StoreError::postgres)).transpose()
}

async fn add_event(tx: &Transaction<'_>, finding: &str, state: &str, run_id: &str) -> Result<(), StoreError> {
    tx.execute("INSERT INTO cfa4_assurance.finding_event (finding_id, state, run_id) VALUES ($1, $2, $3::text::uuid)", &[&finding, &state, &run_id])
        .await
        .map_err(StoreError::postgres)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use cfa4_assurance::{Evidence, EvidenceLevel, Outcome, RuleSet, RunBuilder, RunMeta, Status, legacy, report};

    use super::NewVerdict;
    use crate::testdb::{count, setup};

    fn run_of(rules: &RuleSet, n: u8, outcome: Outcome) -> cfa4_assurance::Run {
        let meta = RunMeta {
            run_id: format!("01944f5e-7b1c-7000-8000-0000000000{n:02}"),
            profile: "full".into(),
            actor: "test".into(),
            started_at: format!("2026-12-30T00:00:{n:02}Z"),
            commits: BTreeMap::new(),
        };
        let mut run = RunBuilder::new(rules, meta, ["CAR-SEC-001".to_owned()]).unwrap();
        run.add("CAR-SEC-001", "CFA4-editor", outcome, None).unwrap();
        run.finish().unwrap()
    }

    fn evidence() -> Vec<Evidence> {
        vec![Evidence {
            sha256: "c".repeat(64),
            level: EvidenceLevel::Tested,
            kind: "log".into(),
            source: "ci".into(),
            bytes: 3,
            captured_at: "2026-12-30T00:00:00Z".into(),
        }]
    }

    #[tokio::test]
    async fn runs_are_stored_findings_close_only_by_a_passing_run_and_rows_cannot_change() {
        let Some((_db, store)) = setup().await else { return };
        let rules = RuleSet::builtin().unwrap();
        let fail = || Outcome::Fail { evidence: evidence(), location: "Cargo.lock".into(), message: "advisory".into() };
        let assurance = store.assurance();
        let first = run_of(&rules, 1, fail());
        assurance.save_run(&rules, &first).await.unwrap();
        assurance.save_run(&rules, &run_of(&rules, 2, Outcome::Pass { evidence: evidence() })).await.unwrap();
        assurance.save_run(&rules, &run_of(&rules, 3, fail())).await.unwrap();
        let states = "SELECT count(*) FROM cfa4_assurance.finding_event WHERE state IN ('open', 'verified', 'reopened')";
        assert_eq!(count(&store, states).await, 3);
        assert_eq!(count(&store, "SELECT count(*) FROM cfa4_assurance.finding").await, 1);
        assert_eq!(assurance.runs().await.unwrap().len(), 3);
        assert_eq!(assurance.report(&first.meta.run_id).await.unwrap(), Some(report::report(&first).unwrap()));

        let mut client = store.client().await.unwrap();
        for sql in [
            "UPDATE cfa4_assurance.result SET status = 'PASS'",
            "DELETE FROM cfa4_assurance.run",
            "INSERT INTO cfa4_assurance.result (run_id, rule_id, scope, status) \
             VALUES ('01944f5e-7b1c-7000-8000-000000000001', 'CAR-SEC-002', '*', 'PASS')",
        ] {
            let tx = client.transaction().await.unwrap();
            crate::role::assume(&tx, "cfa4_app_cfa4_assurance").await.unwrap();
            assert!(tx.batch_execute(sql).await.is_err(), "{sql}");
        }
    }

    #[tokio::test]
    async fn only_a_manual_rule_of_a_stored_run_takes_a_judgement() {
        let Some((_db, store)) = setup().await else { return };
        let rules = RuleSet::builtin().unwrap();
        let meta = RunMeta {
            run_id: "01944f5e-7b1c-7000-8000-000000000009".into(),
            profile: "full".into(),
            actor: "test".into(),
            started_at: "2026-12-30T00:00:09Z".into(),
            commits: BTreeMap::new(),
        };
        let mut run = RunBuilder::new(&rules, meta, ["CAR-ARCH-002".to_owned(), "CAR-SEC-001".to_owned()]).unwrap();
        run.add("CAR-SEC-001", "r", Outcome::Pass { evidence: evidence() }, None).unwrap();
        let run = run.finish().unwrap();
        let assurance = store.assurance();
        assurance.save_run(&rules, &run).await.unwrap();
        let proof = evidence().remove(0);
        let verdict = |rule_id| NewVerdict {
            run_id: &run.meta.run_id,
            rule_id,
            scope: "*",
            status: Status::Pass,
            note: "read the vision",
            actor: "owner",
            evidence: &proof,
        };
        assert!(assurance.record_verdict(&rules, &verdict("CAR-SEC-001")).await.is_err());
        assert!(assurance.record_verdict(&rules, &verdict("CAR-INT-001")).await.is_err(), "not part of the run");
        assurance.record_verdict(&rules, &verdict("CAR-ARCH-002")).await.unwrap();
        assert_eq!(assurance.verdicts(&run.meta.run_id).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn earlier_audits_round_trip_and_import_once() {
        let Some((_db, store)) = setup().await else { return };
        let original = serde_json::json!({"sha256": "d".repeat(64), "original_status": "HOLD", "validity": "unknown", "label": "gpu"});
        let inventory = serde_json::json!({"schema": legacy::INVENTORY_SCHEMA, "records": [original.clone()]}).to_string();
        let records = legacy::parse_inventory(&inventory).unwrap();
        let assurance = store.assurance();
        assert_eq!(assurance.import_legacy(&records).await.unwrap(), 1);
        assert_eq!(assurance.import_legacy(&records).await.unwrap(), 0);
        assert_eq!(assurance.legacy_originals().await.unwrap(), vec![original]);
        let row = assurance.legacy_rows().await.unwrap().remove(0);
        assert!(row.get("mapped").and_then(|m| m.as_str()).is_some());
    }
}
