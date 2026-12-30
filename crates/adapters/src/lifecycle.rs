// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Adapter lifecycle states and the closed transition table (`CFA4-ADAPTER-REGISTRY-001` 1.1 §3).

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
    Deprecated,
    Removed,
    BlockedByLicense,
    BlockedByPlatform,
    BlockedByDependency,
    Unhealthy,
    AwaitingApproval,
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
            Self::Deprecated => "Deprecated",
            Self::Removed => "Removed",
            Self::BlockedByLicense => "BlockedByLicense",
            Self::BlockedByPlatform => "BlockedByPlatform",
            Self::BlockedByDependency => "BlockedByDependency",
            Self::Unhealthy => "Unhealthy",
            Self::AwaitingApproval => "AwaitingApproval",
        }
    }
}

/// Whether `from → to` is allowed, ignoring the licence gate (that is checked separately).
pub fn transition_allowed(from: AdapterState, to: AdapterState) -> bool {
    use AdapterState::*;
    if from == to {
        return false;
    }
    matches!(
        (from, to),
        (Declared, Validated)
            | (Declared, BlockedByPlatform)
            | (Validated, LicenseChecked)
            | (Validated, BlockedByLicense)
            | (LicenseChecked, Installed)
            | (LicenseChecked, BlockedByPlatform)
            | (LicenseChecked, BlockedByDependency)
            | (BlockedByDependency, Installed)
            | (Installed, HealthChecked)
            | (Installed, Unhealthy)
            | (HealthChecked, AwaitingApproval)
            | (HealthChecked, Enabled)
            | (HealthChecked, Disabled)
            | (AwaitingApproval, Enabled)
            | (AwaitingApproval, Disabled)
            | (Enabled, Disabled)
            | (Enabled, Unhealthy)
            | (Enabled, Deprecated)
            | (Disabled, HealthChecked)
            | (Unhealthy, HealthChecked)
            | (Unhealthy, Disabled)
            | (Unhealthy, BlockedByLicense)
            | (Deprecated, Disabled)
            | (Deprecated, Removed)
            | (BlockedByLicense, Declared)
            | (BlockedByPlatform, Declared)
            | (Removed, Declared)
    )
}

/// Apply the code/dependency licence gate: `Enabled` is impossible unless the licence is `Compatible`.
///
/// A user-downloaded model weight with an unknown licence is not this gate and does not produce
/// [`AdapterError::LicenseBlocked`].
pub fn license_allows_enable(status: LicenseStatus) -> Result<(), AdapterError> {
    match status {
        LicenseStatus::Compatible => Ok(()),
        LicenseStatus::Incompatible | LicenseStatus::PendingReview => Err(AdapterError::LicenseBlocked(status.as_str().into())),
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
        Err(AdapterError::InvalidTransition { from: from.as_str().into(), to: to.as_str().into(), why: "transition is not in the closed table".into() })
    }
}
