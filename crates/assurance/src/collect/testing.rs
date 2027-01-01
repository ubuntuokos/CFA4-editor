//! CAR-TEST-*: what has run, and what a test result can be compared with (plan ch. 6.2, group 13).
//! Nothing is built or run here; the gates are read from CI (`CAR-TEST-001`).

use crate::Outcome;
use crate::Reason;
use crate::collect::not_tested;

/// CAR-TEST-002: no coverage is measured anywhere, so there is no number to report.
pub fn coverage() -> Outcome {
    not_tested(Reason::NotRun, "no coverage measurement exists")
}
