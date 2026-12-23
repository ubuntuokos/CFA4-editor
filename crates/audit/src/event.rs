//! The audit event as a value: validation and the hashable form (same contract as Python `cfa4_audit.event`).
//!
//! Fields the writer assigns (`seq`, `recorded_at`, `prev_hash`) are not part of [`AuditEvent`];
//! [`AuditEvent::hashable`] adds them. Persistence is the caller's (`cfa4-store` EF-R1).

use std::io::Read;

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Map, Value, json};

use crate::{AuditError, canonical_bytes, to_hex};

/// Event schema version hashed with [`crate::HASH_DOMAIN_V1`].
pub const SCHEMA_VER: i64 = 1;

/// Registry lifecycle (`adapter.state_changed`, master plan §4.4).
pub const ACTION_ADAPTER_STATE_CHANGED: &str = "adapter.state_changed";
/// Worker started.
pub const ACTION_WORKER_STARTED: &str = "worker.started";
/// Worker finished successfully.
pub const ACTION_WORKER_FINISHED: &str = "worker.finished";
/// Worker failed.
pub const ACTION_WORKER_FAILED: &str = "worker.failed";
/// Approval granted.
pub const ACTION_APPROVAL_GRANTED: &str = "approval.granted";
/// Approval rejected.
pub const ACTION_APPROVAL_REJECTED: &str = "approval.rejected";
/// Network use requested.
pub const ACTION_NETWORK_REQUESTED: &str = "network.requested";
/// Network use denied.
pub const ACTION_NETWORK_DENIED: &str = "network.denied";

/// Who acted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorKind {
    OsUser,
    Identity,
    System,
    Agent,
}

impl ActorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ActorKind::OsUser => "os_user",
            ActorKind::Identity => "identity",
            ActorKind::System => "system",
            ActorKind::Agent => "agent",
        }
    }

    pub fn parse(s: &str) -> Result<Self, AuditError> {
        match s {
            "os_user" => Ok(ActorKind::OsUser),
            "identity" => Ok(ActorKind::Identity),
            "system" => Ok(ActorKind::System),
            "agent" => Ok(ActorKind::Agent),
            _ => Err(AuditError::InvalidEvent(format!("unknown actor_kind {s}"))),
        }
    }
}

/// How the action ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Rejected,
    Failed,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Success => "success",
            Outcome::Rejected => "rejected",
            Outcome::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Result<Self, AuditError> {
        match s {
            "success" => Ok(Outcome::Success),
            "rejected" => Ok(Outcome::Rejected),
            "failed" => Ok(Outcome::Failed),
            _ => Err(AuditError::InvalidEvent(format!("unknown outcome {s}"))),
        }
    }
}

/// Event families the EF-R1 writer must accept on the canonical schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventFamily {
    Registry,
    Worker,
    Approval,
    Network,
}

impl EventFamily {
    pub fn prefix(self) -> &'static str {
        match self {
            EventFamily::Registry => "adapter.",
            EventFamily::Worker => "worker.",
            EventFamily::Approval => "approval.",
            EventFamily::Network => "network.",
        }
    }

    pub fn of_action(action: &str) -> Option<Self> {
        if action.starts_with("adapter.") {
            Some(EventFamily::Registry)
        } else if action.starts_with("worker.") {
            Some(EventFamily::Worker)
        } else if action.starts_with("approval.") {
            Some(EventFamily::Approval)
        } else if action.starts_with("network.") {
            Some(EventFamily::Network)
        } else {
            None
        }
    }
}

/// Stable event identifier: a hyphenated UUIDv7.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EventId(String);

impl EventId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn parse(s: &str) -> Result<Self, AuditError> {
        if !is_uuid(s) {
            return Err(AuditError::InvalidEvent("event_id must be a UUID".into()));
        }
        if uuid_version(s) != Some(7) {
            return Err(AuditError::InvalidEvent("event_id must be a UUIDv7".into()));
        }
        Ok(EventId(s.to_ascii_lowercase()))
    }
}

impl std::fmt::Display for EventId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What happened, to what, by whom; validated on construction.
#[derive(Clone, Debug, PartialEq)]
pub struct AuditEvent {
    pub app: String,
    pub action: String,
    pub actor_kind: ActorKind,
    pub actor_ref: String,
    pub subject_type: String,
    pub subject_id: String,
    pub outcome: Outcome,
    pub occurred_at: DateTime<Utc>,
    pub event_id: EventId,
    pub command_id: Option<String>,
    pub on_behalf_of: Option<String>,
    pub scope: Value,
    pub change: Option<Value>,
    pub reason_code: Option<String>,
    pub correlation_id: Option<String>,
    pub causation_id: Option<String>,
    pub trace_id: Option<String>,
    pub schema_ver: i64,
}

impl AuditEvent {
    /// Build and validate an event. `event_id` is generated when `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        app: impl Into<String>,
        action: impl Into<String>,
        actor_kind: ActorKind,
        actor_ref: impl Into<String>,
        subject_type: impl Into<String>,
        subject_id: impl Into<String>,
        outcome: Outcome,
        occurred_at: DateTime<Utc>,
        event_id: Option<EventId>,
    ) -> Result<Self, AuditError> {
        let event = AuditEvent {
            app: app.into(),
            action: action.into(),
            actor_kind,
            actor_ref: actor_ref.into(),
            subject_type: subject_type.into(),
            subject_id: subject_id.into(),
            outcome,
            occurred_at,
            event_id: match event_id {
                Some(id) => id,
                None => EventId::parse(&uuid7()?)?,
            },
            command_id: None,
            on_behalf_of: None,
            scope: json!({}),
            change: None,
            reason_code: None,
            correlation_id: None,
            causation_id: None,
            trace_id: None,
            schema_ver: SCHEMA_VER,
        };
        event.validate()?;
        Ok(event)
    }

    /// Registry, worker, approval or network event on the canonical schema.
    pub fn logged(
        family: EventFamily,
        action: &str,
        actor_kind: ActorKind,
        actor_ref: impl Into<String>,
        subject_type: impl Into<String>,
        subject_id: impl Into<String>,
        outcome: Outcome,
        occurred_at: DateTime<Utc>,
        reason_code: Option<String>,
        scope: Value,
    ) -> Result<Self, AuditError> {
        if !action.starts_with(family.prefix()) {
            return Err(AuditError::InvalidEvent(format!("action {action} is not a {} event", family.prefix())));
        }
        let event = AuditEvent {
            app: "cfa4".into(),
            action: action.into(),
            actor_kind,
            actor_ref: actor_ref.into(),
            subject_type: subject_type.into(),
            subject_id: subject_id.into(),
            outcome,
            occurred_at,
            event_id: EventId::parse(&uuid7()?)?,
            command_id: None,
            on_behalf_of: None,
            scope,
            change: None,
            reason_code,
            correlation_id: None,
            causation_id: None,
            trace_id: None,
            schema_ver: SCHEMA_VER,
        };
        event.validate()?;
        Ok(event)
    }

    pub fn validate(&self) -> Result<(), AuditError> {
        if !is_action(&self.action) {
            return Err(AuditError::InvalidEvent("action must be dotted lower-case, e.g. production.created".into()));
        }
        if let Some(code) = &self.reason_code
            && !is_reason(code)
        {
            return Err(AuditError::InvalidEvent("reason_code must be UPPER_SNAKE_CASE".into()));
        }
        for (name, value) in [("app", &self.app), ("actor_ref", &self.actor_ref), ("subject_type", &self.subject_type)] {
            if value.is_empty() {
                return Err(AuditError::InvalidEvent(format!("{name} must not be empty")));
            }
        }
        if !is_uuid(&self.subject_id) {
            return Err(AuditError::InvalidEvent("subject_id must be a UUID".into()));
        }
        if self.schema_ver != SCHEMA_VER {
            return Err(AuditError::InvalidEvent("unknown schema_ver".into()));
        }
        if self.outcome != Outcome::Success && self.reason_code.is_none() {
            return Err(AuditError::InvalidEvent("a rejected or failed outcome needs a reason_code".into()));
        }
        if let Some(id) = &self.correlation_id
            && !is_uuid(id)
        {
            return Err(AuditError::InvalidEvent("correlation_id must be a UUID".into()));
        }
        if let Some(id) = &self.causation_id
            && !is_uuid(id)
        {
            return Err(AuditError::InvalidEvent("causation_id must be a UUID".into()));
        }
        canonical_bytes(&self.scope)?;
        if let Some(change) = &self.change {
            canonical_bytes(change)?;
        }
        Ok(())
    }

    /// The event object that is hashed and stored (without `hash`). Matches Python `AuditEvent.hashable`.
    pub fn hashable(&self, seq: i64, recorded_at: DateTime<Utc>, prev_hash: &[u8; 32]) -> Result<Value, AuditError> {
        if seq < 1 {
            return Err(AuditError::InvalidEvent("seq starts at 1".into()));
        }
        self.validate()?;
        let mut map = Map::new();
        map.insert("seq".into(), json!(seq));
        map.insert("event_id".into(), json!(self.event_id.as_str()));
        map.insert("schema_ver".into(), json!(self.schema_ver));
        map.insert("occurred_at".into(), json!(format_timestamp(self.occurred_at)));
        map.insert("recorded_at".into(), json!(format_timestamp(recorded_at)));
        map.insert("app".into(), json!(self.app));
        map.insert("action".into(), json!(self.action));
        map.insert("command_id".into(), opt_str(&self.command_id));
        map.insert("actor_kind".into(), json!(self.actor_kind.as_str()));
        map.insert("actor_ref".into(), json!(self.actor_ref));
        map.insert("on_behalf_of".into(), opt_str(&self.on_behalf_of));
        map.insert("subject_type".into(), json!(self.subject_type));
        map.insert("subject_id".into(), json!(self.subject_id.to_ascii_lowercase()));
        map.insert("scope".into(), self.scope.clone());
        map.insert("change".into(), self.change.clone().unwrap_or(Value::Null));
        map.insert("outcome".into(), json!(self.outcome.as_str()));
        map.insert("reason_code".into(), opt_str(&self.reason_code));
        map.insert("correlation_id".into(), opt_str(&self.correlation_id));
        map.insert("causation_id".into(), opt_str(&self.causation_id));
        map.insert("trace_id".into(), opt_str(&self.trace_id));
        map.insert("prev_hash".into(), json!(to_hex(prev_hash)));
        Ok(Value::Object(map))
    }

    /// JSON stored in the local outbox (no chain fields yet).
    pub fn to_outbox_value(&self) -> Result<Value, AuditError> {
        self.validate()?;
        Ok(json!({
            "app": self.app,
            "action": self.action,
            "actor_kind": self.actor_kind.as_str(),
            "actor_ref": self.actor_ref,
            "subject_type": self.subject_type,
            "subject_id": self.subject_id.to_ascii_lowercase(),
            "outcome": self.outcome.as_str(),
            "occurred_at": format_timestamp(self.occurred_at),
            "event_id": self.event_id.as_str(),
            "command_id": self.command_id,
            "on_behalf_of": self.on_behalf_of,
            "scope": self.scope,
            "change": self.change,
            "reason_code": self.reason_code,
            "correlation_id": self.correlation_id,
            "causation_id": self.causation_id,
            "trace_id": self.trace_id,
            "schema_ver": self.schema_ver,
        }))
    }

    pub fn from_outbox_value(value: &Value) -> Result<Self, AuditError> {
        let obj = value.as_object().ok_or_else(|| AuditError::InvalidEvent("outbox row must be an object".into()))?;
        let occurred = parse_timestamp(req_str(obj, "occurred_at")?)?;
        let mut event = AuditEvent {
            app: req_str(obj, "app")?.to_owned(),
            action: req_str(obj, "action")?.to_owned(),
            actor_kind: ActorKind::parse(req_str(obj, "actor_kind")?)?,
            actor_ref: req_str(obj, "actor_ref")?.to_owned(),
            subject_type: req_str(obj, "subject_type")?.to_owned(),
            subject_id: req_str(obj, "subject_id")?.to_owned(),
            outcome: Outcome::parse(req_str(obj, "outcome")?)?,
            occurred_at: occurred,
            event_id: EventId::parse(req_str(obj, "event_id")?)?,
            command_id: opt_owned(obj, "command_id")?,
            on_behalf_of: opt_owned(obj, "on_behalf_of")?,
            scope: obj.get("scope").cloned().unwrap_or_else(|| json!({})),
            change: match obj.get("change") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.clone()),
            },
            reason_code: opt_owned(obj, "reason_code")?,
            correlation_id: opt_owned(obj, "correlation_id")?,
            causation_id: opt_owned(obj, "causation_id")?,
            trace_id: opt_owned(obj, "trace_id")?,
            schema_ver: obj.get("schema_ver").and_then(Value::as_i64).unwrap_or(SCHEMA_VER),
        };
        event.subject_id = event.subject_id.to_ascii_lowercase();
        event.validate()?;
        Ok(event)
    }
}

/// RFC 3339, UTC, `Z`, microsecond precision (PostgreSQL `timestamptz`).
pub fn format_timestamp(moment: DateTime<Utc>) -> String {
    moment.to_rfc3339_opts(SecondsFormat::Micros, true)
}

pub fn parse_timestamp(text: &str) -> Result<DateTime<Utc>, AuditError> {
    DateTime::parse_from_rfc3339(text).map(|dt| dt.with_timezone(&Utc)).map_err(|_| AuditError::InvalidEvent(format!("timestamp is not RFC 3339: {text}")))
}

/// A UUIDv7 (RFC 9562) from the clock and `/dev/urandom`.
pub fn uuid7() -> Result<String, AuditError> {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let ms = u64::try_from(ms).unwrap_or(u64::MAX);
    let mut rnd = [0u8; 10];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut rnd)).map_err(|e| AuditError::NoRandom(e.to_string()))?;
    let mut b = [0u8; 16];
    let ts = ms.to_be_bytes();
    let ts_tail = ts.get(2..).ok_or_else(|| AuditError::NoRandom("timestamp bytes".into()))?;
    b.get_mut(..6).ok_or_else(|| AuditError::NoRandom("uuid prefix".into()))?.copy_from_slice(ts_tail);
    b.get_mut(6..).ok_or_else(|| AuditError::NoRandom("uuid suffix".into()))?.copy_from_slice(&rnd);
    if let Some(v) = b.get_mut(6) {
        *v = (*v & 0x0f) | 0x70;
    }
    if let Some(v) = b.get_mut(8) {
        *v = (*v & 0x3f) | 0x80;
    }
    format_uuid(&b)
}

fn format_uuid(b: &[u8; 16]) -> Result<String, AuditError> {
    let h = to_hex(b);
    let p0 = h.get(..8).ok_or_else(|| AuditError::InvalidEvent("uuid hex".into()))?;
    let p1 = h.get(8..12).ok_or_else(|| AuditError::InvalidEvent("uuid hex".into()))?;
    let p2 = h.get(12..16).ok_or_else(|| AuditError::InvalidEvent("uuid hex".into()))?;
    let p3 = h.get(16..20).ok_or_else(|| AuditError::InvalidEvent("uuid hex".into()))?;
    let p4 = h.get(20..).ok_or_else(|| AuditError::InvalidEvent("uuid hex".into()))?;
    Ok(format!("{p0}-{p1}-{p2}-{p3}-{p4}"))
}

fn opt_str(value: &Option<String>) -> Value {
    match value {
        Some(s) => json!(s),
        None => Value::Null,
    }
}

fn req_str<'a>(obj: &'a Map<String, Value>, key: &str) -> Result<&'a str, AuditError> {
    obj.get(key).and_then(Value::as_str).ok_or_else(|| AuditError::InvalidEvent(format!("{key} must be a string")))
}

fn opt_owned(obj: &Map<String, Value>, key: &str) -> Result<Option<String>, AuditError> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(AuditError::InvalidEvent(format!("{key} must be a string or null"))),
    }
}

fn is_action(action: &str) -> bool {
    let mut parts = action.split('.');
    let Some(first) = parts.next() else { return false };
    if !is_action_part(first) {
        return false;
    }
    let mut n = 1usize;
    for part in parts {
        if !is_action_part(part) {
            return false;
        }
        n = n.saturating_add(1);
    }
    n >= 2
}

fn is_action_part(part: &str) -> bool {
    let mut chars = part.chars();
    let Some(first) = chars.next() else { return false };
    first.is_ascii_lowercase() && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_reason(code: &str) -> bool {
    let mut chars = code.chars();
    let Some(first) = chars.next() else { return false };
    first.is_ascii_uppercase() && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn is_uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() })
}

fn uuid_version(s: &str) -> Option<u8> {
    let hex = s.get(14..15)?;
    u8::from_str_radix(hex, 16).ok()
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use serde_json::json;

    use super::*;
    use crate::{GENESIS_PREV_HASH, event_hash, to_hex};

    fn sample() -> AuditEvent {
        let at = Utc.with_ymd_and_hms(2026, 12, 22, 8, 0, 0).single().expect("time");
        AuditEvent::new(
            "cfa4",
            "adapter.state_changed",
            ActorKind::System,
            "cfa4-audit",
            "adapter",
            "00000000-0000-7000-8000-000000000001",
            Outcome::Success,
            at,
            Some(EventId::parse("00000000-0000-7000-8000-0000000000aa").expect("id")),
        )
        .expect("event")
    }

    #[test]
    fn hashable_matches_python_field_set_and_is_stable() {
        let event = sample();
        let recorded = event.occurred_at;
        let body = event.hashable(1, recorded, &GENESIS_PREV_HASH).expect("hashable");
        let hash = event_hash(&body).expect("hash");
        let again = event.hashable(1, recorded, &GENESIS_PREV_HASH).expect("hashable");
        assert_eq!(event_hash(&again).expect("hash"), hash);
        assert_eq!(body["prev_hash"], json!(to_hex(&GENESIS_PREV_HASH)));
        assert_eq!(body["occurred_at"], json!("2026-12-22T08:00:00.000000Z"));
        for key in [
            "seq",
            "event_id",
            "schema_ver",
            "occurred_at",
            "recorded_at",
            "app",
            "action",
            "command_id",
            "actor_kind",
            "actor_ref",
            "on_behalf_of",
            "subject_type",
            "subject_id",
            "scope",
            "change",
            "outcome",
            "reason_code",
            "correlation_id",
            "causation_id",
            "trace_id",
            "prev_hash",
        ] {
            assert!(body.get(key).is_some(), "{key}");
        }
        assert!(body.get("hash").is_none());
    }

    #[test]
    fn registry_worker_approval_and_network_events_validate() {
        let at = Utc.with_ymd_and_hms(2026, 12, 22, 8, 0, 0).single().expect("time");
        let subject = "00000000-0000-7000-8000-000000000001";
        let cases = [
            (EventFamily::Registry, ACTION_ADAPTER_STATE_CHANGED, Outcome::Success, None),
            (EventFamily::Worker, ACTION_WORKER_STARTED, Outcome::Success, None),
            (EventFamily::Worker, ACTION_WORKER_FAILED, Outcome::Failed, Some("WORKER_FAILED".into())),
            (EventFamily::Approval, ACTION_APPROVAL_GRANTED, Outcome::Success, None),
            (EventFamily::Approval, ACTION_APPROVAL_REJECTED, Outcome::Rejected, Some("APPROVAL_REJECTED".into())),
            (EventFamily::Network, ACTION_NETWORK_REQUESTED, Outcome::Success, None),
            (EventFamily::Network, ACTION_NETWORK_DENIED, Outcome::Rejected, Some("NETWORK_DENIED".into())),
        ];
        for (family, action, outcome, reason) in cases {
            let event = AuditEvent::logged(family, action, ActorKind::Agent, "agent-1", "job", subject, outcome, at, reason, json!({"k": 1}))
                .unwrap_or_else(|e| panic!("{action}: {e}"));
            assert_eq!(EventFamily::of_action(&event.action), Some(family));
            event.hashable(1, at, &GENESIS_PREV_HASH).expect("hashable");
        }
    }

    #[test]
    fn outbox_round_trip_keeps_the_event_id() {
        let event = sample();
        let value = event.to_outbox_value().expect("json");
        let back = AuditEvent::from_outbox_value(&value).expect("parse");
        assert_eq!(back.event_id, event.event_id);
        assert_eq!(back.action, event.action);
    }

    #[test]
    fn rejected_outcome_needs_a_reason() {
        let at = Utc.with_ymd_and_hms(2026, 12, 22, 8, 0, 0).single().expect("time");
        let err = AuditEvent::new(
            "cfa4",
            "approval.rejected",
            ActorKind::OsUser,
            "1000",
            "plan",
            "00000000-0000-7000-8000-000000000001",
            Outcome::Rejected,
            at,
            None,
        )
        .expect_err("reason");
        assert_eq!(err.code(), "AUDIT_EVENT_INVALID");
    }

    #[test]
    fn uuid7_sets_version_and_variant() {
        let id = uuid7().expect("uuid");
        assert_eq!(uuid_version(&id), Some(7));
        EventId::parse(&id).expect("v7");
    }
}
