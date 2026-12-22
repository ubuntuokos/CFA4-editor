//! Regression tests for inputs the nightly fuzzer (CFA4-SECURITY-001 B2) found.

use cfa4_vobsub::Idx;

/// A huge hour field in a `.idx` time used to overflow the millisecond sum (panic with overflow
/// checks); the line is now ignored (delay 0), a sane one still parses.
#[test]
fn idx_time_overflow_is_ignored() {
    assert_eq!(Idx::parse(b"delay: 9223372036854775807:0:0:0\n").delay_ms, 0);
    assert_eq!(Idx::parse(b"delay: -9223372036854775807:0:0:0\n").delay_ms, 0);
    assert_eq!(Idx::parse(b"delay: 01:02:03:004\n").delay_ms, 3_723_004);
    assert_eq!(Idx::parse(b"delay: -00:00:01:000\n").delay_ms, -1000);
}
