// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! In-memory adapter registry (no database).

use crate::audit::{AdapterAuditEvent, make_event};
use crate::builtin::builtin_descriptors;
use crate::descriptor::{AdapterDescriptor, LicenseStatus, validate_descriptor};
use crate::error::AdapterError;
use crate::lifecycle::{AdapterState, check_transition, license_allows_enable};

/// One registered adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterRecord {
    pub descriptor: AdapterDescriptor,
    pub state: AdapterState,
    pub reason: String,
}

/// Registry operations used by tests and, later, by the engine.
pub trait AdapterRegistry {
    fn register(&mut self, descriptor: AdapterDescriptor) -> Result<AdapterRecord, AdapterError>;
    fn advance_license_check(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
    fn mark_installed(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
    fn record_health_check(&mut self, adapter_id: &str, healthy: bool, reason: &str) -> Result<AdapterRecord, AdapterError>;
    fn enable(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError>;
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
}

impl AdapterRegistry for InMemoryRegistry {
    fn register(&mut self, descriptor: AdapterDescriptor) -> Result<AdapterRecord, AdapterError> {
        validate_descriptor(&descriptor)?;
        if self.records.iter().any(|r| r.descriptor.adapter_id == descriptor.adapter_id) {
            let id = descriptor.adapter_id.clone();
            let _ = self.push_audit(&id, AdapterState::Declared, AdapterState::Declared, "DuplicateAdapterId");
            return Err(AdapterError::DuplicateAdapterId(id));
        }
        let id = descriptor.adapter_id.clone();
        self.records.push(AdapterRecord { descriptor, state: AdapterState::Declared, reason: "registered".into() });
        self.push_audit(&id, AdapterState::Declared, AdapterState::Declared, "registered")?;
        self.transition(&id, AdapterState::Validated, "schema valid")
    }

    fn advance_license_check(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        let idx = self.index_of(adapter_id)?;
        let from = self.records[idx].state;
        if from != AdapterState::Validated {
            return Err(AdapterError::InvalidStateTransition {
                from: from.as_str().into(),
                to: AdapterState::LicenseChecked.as_str().into(),
                why: "licence check runs only from Validated".into(),
            });
        }
        match self.records[idx].descriptor.license.gpl3_compat {
            LicenseStatus::Compatible => self.transition(adapter_id, AdapterState::LicenseChecked, "license compatible"),
            LicenseStatus::Incompatible => {
                self.records[idx].state = AdapterState::Rejected;
                self.records[idx].reason = "LicenseIncompatible".into();
                self.push_audit(adapter_id, from, AdapterState::Rejected, "LicenseIncompatible")?;
                Err(AdapterError::LicenseIncompatible(adapter_id.to_string()))
            }
            LicenseStatus::PendingReview => {
                self.records[idx].state = AdapterState::Rejected;
                self.records[idx].reason = "LicensePendingReview".into();
                self.push_audit(adapter_id, from, AdapterState::Rejected, "LicensePendingReview")?;
                Err(AdapterError::LicensePendingReview(adapter_id.to_string()))
            }
        }
    }

    fn mark_installed(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        self.transition(adapter_id, AdapterState::Installed, "installed")
    }

    fn record_health_check(&mut self, adapter_id: &str, healthy: bool, reason: &str) -> Result<AdapterRecord, AdapterError> {
        if healthy { self.transition(adapter_id, AdapterState::HealthChecked, reason) } else { self.transition(adapter_id, AdapterState::Unhealthy, reason) }
    }

    fn enable(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
        let rec = self.get(adapter_id)?;
        if let Err(err) = license_allows_enable(rec.descriptor.license.gpl3_compat) {
            self.push_audit(adapter_id, rec.state, rec.state, err.code())?;
            return Err(match rec.descriptor.license.gpl3_compat {
                LicenseStatus::PendingReview => AdapterError::LicensePendingReview(adapter_id.to_string()),
                _ => AdapterError::LicenseIncompatible(adapter_id.to_string()),
            });
        }
        if rec.state == AdapterState::Rejected {
            self.push_audit(adapter_id, rec.state, rec.state, "LicenseRejected")?;
            return Err(match rec.descriptor.license.gpl3_compat {
                LicenseStatus::PendingReview => AdapterError::LicensePendingReview(adapter_id.to_string()),
                LicenseStatus::Incompatible => AdapterError::LicenseIncompatible(adapter_id.to_string()),
                LicenseStatus::Compatible => AdapterError::InvalidStateTransition {
                    from: rec.state.as_str().into(),
                    to: AdapterState::Enabled.as_str().into(),
                    why: "Rejected adapters cannot be enabled".into(),
                },
            });
        }
        self.transition(adapter_id, AdapterState::Enabled, "enabled")
    }

    fn disable(&mut self, adapter_id: &str) -> Result<AdapterRecord, AdapterError> {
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
