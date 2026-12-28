//! Linux process hardening for cfa4-secret-broker (D-SB2).
//!
//! Disables core dumps (RLIMIT_CORE = 0, PR_SET_DUMPABLE = 0) and restricts default file
//! creation permissions (umask(0o077)) using safe rustix syscall wrappers (no unsafe).

use rustix::fs::Mode;
use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit, umask};

use crate::error::{BrokerError, Result};

/// Summary of applied process hardening controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HardeningReport {
    pub rlimit_core_zero: bool,
    pub dumpable_disabled: bool,
    pub umask_077: bool,
}

/// Apply all broker process hardening controls at startup.
///
/// 1. umask(0o077) so newly created files and sockets are owner-only by default.
/// 2. setrlimit(RLIMIT_CORE, 0, 0) so no core dump can spill decrypted vault memory.
/// 3. prctl(PR_SET_DUMPABLE, 0) so non-root ptrace and /proc/<pid>/mem reads are blocked.
pub fn harden_process() -> Result<HardeningReport> {
    let _prev_mask = umask(Mode::from_raw_mode(0o077));

    setrlimit(Resource::Core, Rlimit { current: Some(0), maximum: Some(0) })
        .map_err(|e| BrokerError::Internal(format!("setrlimit(RLIMIT_CORE, 0) failed: {e}")))?;

    set_dumpable_behavior(DumpableBehavior::NotDumpable).map_err(|e| BrokerError::Internal(format!("prctl(PR_SET_DUMPABLE, 0) failed: {e}")))?;

    Ok(HardeningReport { rlimit_core_zero: true, dumpable_disabled: true, umask_077: true })
}
