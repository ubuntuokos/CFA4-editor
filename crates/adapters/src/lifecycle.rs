// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Adapter lifecycle states and the closed transition table.

use serde::{Deserialize, Serialize};

use crate::descriptor::LicenseStatus;
use crate::error::AdapterError;

/// Lifecycle state of a registered adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AdapterState {
    Declared,
    Validated,
    LicenseChecked,
    Installed,
    HealthChecked,
    Enabled,
    Disabled,
    Unhealthy,
    Rejected,
}

impl AdapterState {
    /// Canonical name used in audit events.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Declared => "Declared",
            Self::Validated => "Validated",
            Self::LicenseChecked => "LicenseChecked",
            Self::Installed => "Installed",
            Self::HealthChecked => "HealthChecked",
            Self::Enabled => "Enabled",
            Self::Disabled => "Disabled",
            Self::Unhealthy => "Unhealthy",
            Self::Rejected => "Rejected",
        }
    }
}

/// Whether `from → to` is allowed, ignoring the licence gate (that is checked separately).
pub fn transition_allowed(from: AdapterState, to: AdapterState) -> bool {
    use AdapterState::*;
    if from == to {
        return false;
    }
    if to == Rejected {
        return from != Rejected;
    }
    if to == Unhealthy {
        return matches!(from, Installed | HealthChecked | Enabled | Disabled);
    }
    matches!(
        (from, to),
        (Declared, Validated)
            | (Validated, LicenseChecked)
            | (LicenseChecked, Installed)
            | (Installed, HealthChecked)
            | (HealthChecked, Enabled)
            | (Enabled, Disabled)
            | (Disabled, Enabled)
            | (Unhealthy, HealthChecked)
    )
}

/// Apply the licence gate: `Enabled` is impossible unless the licence is `Compatible`.
pub fn license_allows_enable(status: LicenseStatus) -> Result<(), AdapterError> {
    match status {
        LicenseStatus::Compatible => Ok(()),
        LicenseStatus::Incompatible => Err(AdapterError::LicenseIncompatible(status.as_str().into())),
        LicenseStatus::PendingReview => Err(AdapterError::LicensePendingReview(status.as_str().into())),
    }
}

/// Check a transition, including the licence gate for `Enabled`.
pub fn check_transition(from: AdapterState, to: AdapterState, license: LicenseStatus) -> Result<(), AdapterError> {
    if to == AdapterState::Enabled {
        license_allows_enable(license)?;
    }
    if transition_allowed(from, to) {
        Ok(())
    } else {
        Err(AdapterError::InvalidStateTransition { from: from.as_str().into(), to: to.as_str().into(), why: "transition is not in the closed table".into() })
    }
}
