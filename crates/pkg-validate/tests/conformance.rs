//! PV-0 option C: the result states and their JSON form must not drift from the DCP validator's.

use cfa4_dcp_validate as dcp;
use cfa4_pkg_validate as pkg;

fn pairs() -> Vec<(pkg::Status, dcp::Status)> {
    use pkg::Status as P;
    vec![
        (P::Pass, dcp::Status::Pass),
        (P::NotApplicable, dcp::Status::NotApplicable),
        (P::Warning, dcp::Status::Warning),
        (P::Skipped, dcp::Status::Skipped),
        (P::Unchecked, dcp::Status::Unchecked),
        (P::Interrupted, dcp::Status::Interrupted),
        (P::Fail, dcp::Status::Fail),
    ]
}

#[test]
fn status_json_and_order_match() {
    let p = pairs();
    for (a, b) in &p {
        assert_eq!(serde_json::to_string(a).unwrap(), serde_json::to_string(b).unwrap());
    }
    for i in 0..p.len() {
        for j in 0..p.len() {
            assert_eq!(p[i].0.cmp(&p[j].0), p[i].1.cmp(&p[j].1), "ordering of states {i} and {j}");
        }
    }
}

#[test]
fn qc_mapping_matches() {
    for (a, b) in pairs() {
        let (qa, qb) = (a.qc(), b.qc());
        assert_eq!(serde_json::to_string(&qa).unwrap(), serde_json::to_string(&qb).unwrap(), "{a:?}");
    }
}

#[test]
fn finding_json_matches() {
    let a = pkg::Finding::new("X.Y.001", pkg::Status::Fail, "m").at(pkg::Location::file("a/b")).evidence("e");
    let b = dcp::Finding::new("X.Y.001", dcp::Status::Fail, "m").at(dcp::Location::file("a/b")).evidence("e");
    assert_eq!(serde_json::to_value(&a).unwrap(), serde_json::to_value(&b).unwrap());
}

#[test]
fn verdict_json_matches() {
    for (a, b) in [
        (pkg::Verdict::Pass, dcp::Verdict::Pass),
        (pkg::Verdict::Fail, dcp::Verdict::Fail),
        (pkg::Verdict::Incomplete, dcp::Verdict::Incomplete),
        (pkg::Verdict::Interrupted, dcp::Verdict::Interrupted),
    ] {
        assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap());
    }
}
