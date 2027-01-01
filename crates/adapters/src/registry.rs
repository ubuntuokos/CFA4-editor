// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! In-memory adapter registry (no database).

use crate::audit::{AdapterAuditEvent, make_event};
use crate::builtin::builtin_descriptors;
use crate::descriptor::{AdapterDescriptor, AdapterKind, LicenseStatus, validate_descriptor};
use crate::error::AdapterError;
use crate::lifecycle::{AdapterState, check_transition, license_allows_enable};

/// One registered adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterRecord {
    pub descriptor: AdapterDescriptor,
    pub state: AdapterState,
    pub reason: String,
    /// `true` when this row is a derived, read-only `ai_worker` view of the AI registries.
    pub derived_read_only: bool,
    /// First worker enable has been approved by `crates/approval`.
    pub worker_approved: bool,
}

/// Registry operations used by tests and, later, by the engine.
pub trait AdapterRegistry {
    fn register(&mut self, descriptor: AdapterDescriptor) -> Result<AdapterRecord, AdapterError>;
    fn register_derived_ai_worker(&mut self, descriptor: AdapterDescriptor) -> Result<AdapterRecord, AdapterError>;
    fn advance_license_check(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
    fn mark_installed(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
    fn record_health_check(&mut self, adapter_id: &str, healthy: bool, reason: &str) -> Result<AdapterRecord, AdapterError>;
    fn enable(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
    fn approve_worker(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
    fn disable(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
    fn get(&self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
    fn list(&self) -> Vec<AdapterRecord>;
    fn candidates_for_capability(&self, capability_id: &str) -> Vec<AdapterRecord>;
    fn audit_log(&self) -> &[AdapterAuditEvent];
}

/// Database-free registry.
#[derive(Debug, Default)]
pub struct InMemoryRegistry {
    records: Vec<AdapterRecord>,
    audit: Vec<AdapterAuditEvent>,
}

impl InMemoryRegistry {
    /// Empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse, validate and register every built-in TOML descriptor, then run the Compatible ones
    /// through the licence gate up to `HealthChecked`. Installation and health are recorded as
    /// present so the in-memory path works without probing the machine (AR-AC-06).
    pub fn load_builtin(&mut self) -> Result<(), AdapterError> {
        for descriptor in builtin_descriptors()? {
            let id = descriptor.adapter_id.clone();
            self.register(descriptor)?;
            self.advance_license_check(&id)?;
            if self.get(&id)?.state == AdapterState::LicenseChecked {
                self.mark_installed(&id)?;
                self.record_health_check(&id, true, "builtin")?;
            }
        }
        Ok(())
    }

    fn index_of(&self, adapter_id: &str) -> Result<usize, AdapterError> {
        self.records.iter().position(|r| r.descriptor.adapter_id == adapter_id).ok_or_else(|| AdapterError::NotFound(adapter_id.to_string()))
    }

    fn push_audit(&mut self, adapter_id: &str, from: AdapterState, to: AdapterState, reason: &str) -> Result<(), AdapterError> {
        self.audit.push(make_event(adapter_id, from, to, reason)?);
        Ok(())
    }

    fn refuse_if_derived(&self, adapter_id: &str) -> Result<(), AdapterError> {
        let rec = self.get(adapter_id)?;
        if rec.derived_read_only { Err(AdapterError::EnableRefused(format!("{adapter_id} is a read-only derived ai_worker descriptor"))) } else { Ok(()) }
    }

    fn transition(&mut self, adapter_id: &str, to: AdapterState, reason: &str) -> Result<AdapterRecord, AdapterError> {
        let idx = self.index_of(adapter_id)?;
        let from = self.records[idx].state;
        let license = self.records[idx].descriptor.license.gpl3_compat;
        if let Err(err) = check_transition(from, to, license) {
            self.push_audit(adapter_id, from, from, err.code())?;
            return Err(err);
        }
        self.records[idx].state = to;
        self.records[idx].reason = reason.to_string();
        self.push_audit(adapter_id, from, to, reason)?;
        Ok(self.records[idx].clone())
    }

    fn insert_validated(&mut self, descriptor: AdapterDescriptor, derived_read_only: bool) -> Result<AdapterRecord, AdapterError> {
        validate_descriptor(&descriptor)?;
        if self.records.iter().any(|r| r.descriptor.adapter_id == descriptor.adapter_id) {
            let id = descriptor.adapter_id.clone();
            let _ = self.push_audit(&id, AdapterState::Declared, AdapterState::Declared, "ADAPTER_DUPLICATE_ID");
            return Err(AdapterError::DuplicateId(id));
        }
        let id = descriptor.adapter_id.clone();
        self.records.push(AdapterRecord { descriptor, state: AdapterState::Declared, reason: "registered".into(), derived_read_only, worker_approved: false });
        self.push_audit(&id, AdapterState::Declared, AdapterState::Declared, "registered")?;
        self.transition(&id, AdapterState::Validated, "schema valid")
    }
}

impl AdapterRegistry for InMemoryRegistry {
    fn register(&mut self, descriptor: AdapterDescriptor) -> Result<AdapterRecord, AdapterError> {
        if descriptor.kind.is_derived_ai_worker() {
            return Err(AdapterError::SchemaInvalid(
                "ai_worker is a read-only derived descriptor from cfa4-ai-model-registry / ai.runtime_provider; use register_derived_ai_worker".into(),
            ));
        }
        self.insert_validated(descriptor, false)
    }

    fn register_derived_ai_worker(&mut self, descriptor: AdapterDescriptor) -> Result<AdapterRecord, AdapterError> {
        if descriptor.kind != AdapterKind::AiWorker {
            return Err(AdapterError::SchemaInvalid("register_derived_ai_worker requires kind ai_worker".into()));
        }
        self.insert_validated(descriptor, true)
    }

    fn advance_license_check(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        self.refuse_if_derived(adapter_id)?;
        let idx = self.index_of(adapter_id)?;
        let from = self.records[idx].state;
        if from != AdapterState::Validated {
            return Err(AdapterError::InvalidTransition {
                from: from.as_str().into(),
                to: AdapterState::LicenseChecked.as_str().into(),
                why: "licence check runs only from Validated".into(),
            });
        }
        match self.records[idx].descriptor.license.gpl3_compat {
            LicenseStatus::Compatible => self.transition(adapter_id, AdapterState::LicenseChecked, "license compatible"),
            LicenseStatus::Incompatible | LicenseStatus::PendingReview => {
                let detail = self.records[idx].descriptor.license.gpl3_compat.as_str().to_string();
                self.records[idx].state = AdapterState::BlockedByLicense;
                self.records[idx].reason = "ADAPTER_LICENSE_BLOCKED".into();
                self.push_audit(adapter_id, from, AdapterState::BlockedByLicense, "ADAPTER_LICENSE_BLOCKED")?;
                Err(AdapterError::LicenseBlocked(format!("{adapter_id}: {detail}")))
            }
        }
    }

    fn mark_installed(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        self.refuse_if_derived(adapter_id)?;
        self.transition(adapter_id, AdapterState::Installed, "installed")
    }

    fn record_health_check(&mut self, adapter_id: &str, healthy: bool, reason: &str) -> Result<AdapterRecord, AdapterError> {
        self.refuse_if_derived(adapter_id)?;
        if healthy { self.transition(adapter_id, AdapterState::HealthChecked, reason) } else { self.transition(adapter_id, AdapterState::Unhealthy, reason) }
    }

    fn enable(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        self.refuse_if_derived(adapter_id)?;
        let rec = self.get(adapter_id)?;
        if let Err(err) = license_allows_enable(rec.descriptor.license.gpl3_compat) {
            self.push_audit(adapter_id, rec.state, rec.state, err.code())?;
            return Err(AdapterError::LicenseBlocked(adapter_id.to_string()));
        }
        if rec.state == AdapterState::BlockedByLicense {
            self.push_audit(adapter_id, rec.state, rec.state, "ADAPTER_LICENSE_BLOCKED")?;
            return Err(AdapterError::LicenseBlocked(adapter_id.to_string()));
        }
        if rec.descriptor.kind.is_worker() && !rec.worker_approved {
            if rec.state == AdapterState::HealthChecked {
                self.transition(adapter_id, AdapterState::AwaitingApproval, "ADAPTER_APPROVAL_REQUIRED")?;
            }
            self.push_audit(adapter_id, self.get(adapter_id)?.state, self.get(adapter_id)?.state, "ADAPTER_APPROVAL_REQUIRED")?;
            return Err(AdapterError::ApprovalRequired(adapter_id.to_string()));
        }
        if rec.state == AdapterState::Disabled {
            return Err(AdapterError::EnableRefused("Disabled adapters need a new health check before Enabled".into()));
        }
        self.transition(adapter_id, AdapterState::Enabled, "enabled")
    }

    fn approve_worker(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        self.refuse_if_derived(adapter_id)?;
        let idx = self.index_of(adapter_id)?;
        if !self.records[idx].descriptor.kind.is_worker() {
            return Err(AdapterError::EnableRefused(format!("{adapter_id} is not a worker")));
        }
        if self.records[idx].state != AdapterState::AwaitingApproval {
            return Err(AdapterError::InvalidTransition {
                from: self.records[idx].state.as_str().into(),
                to: AdapterState::Enabled.as_str().into(),
                why: "worker approval runs only from AwaitingApproval".into(),
            });
        }
        self.records[idx].worker_approved = true;
        self.transition(adapter_id, AdapterState::Enabled, "approved")
    }

    fn disable(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        self.refuse_if_derived(adapter_id)?;
        self.transition(adapter_id, AdapterState::Disabled, "disabled")
    }

    fn get(&self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        let idx = self.index_of(adapter_id)?;
        Ok(self.records[idx].clone())
    }

    fn list(&self) -> Vec<AdapterRecord> {
        self.records.clone()
    }

    fn candidates_for_capability(&self, capability_id: &str) -> Vec<AdapterRecord> {
        let mut out: Vec<AdapterRecord> = self
            .records
            .iter()
            .filter(|r| {
                r.state == AdapterState::Enabled
                    && !r.derived_read_only
                    && !r.descriptor.kind.is_derived_ai_worker()
                    && r.descriptor.license.gpl3_compat.may_enable()
                    && r.descriptor.capabilities.iter().any(|c| c.id == capability_id)
            })
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            a.descriptor.fallback_priority.cmp(&b.descriptor.fallback_priority).then_with(|| a.descriptor.adapter_id.cmp(&b.descriptor.adapter_id))
        });
        out
    }

    fn audit_log(&self) -> &[AdapterAuditEvent] {
        &self.audit
    }
}
