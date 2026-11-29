//! The registered engine is the default second engine (own test binary: the registry is global).

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cfa4_qc::crosscheck::{self, CrossCheck, ReferenceFacts};
use cfa4_qc::{Expectation, Options, QcProfile, Status};

#[derive(Debug)]
struct Refuses;

impl CrossCheck for Refuses {
    fn analyse(&self, _: &Path, _: bool, _: &AtomicBool) -> Result<ReferenceFacts, String> {
        Err("registered engine refused".into())
    }
}

#[test]
fn the_registered_engine_is_used_until_it_is_removed() {
    let p = QcProfile::from_toml(&format!("{}\n[checks.\"crosscheck.streams\"]\n", include_str!("../profiles/delivery-web.toml"))).unwrap();
    let run = || {
        let opts = Options { crosscheck_path: Some("/exports/a.mp4".into()), ..Options::default() };
        let bytes = common::mp4(&common::Spec::default());
        let r = cfa4_qc::check("/exports/a.mp4", common::reader(bytes), &p, &Expectation::default(), opts, &AtomicBool::new(false)).unwrap();
        r.checks.iter().find(|c| c.id == "crosscheck.streams").map(|c| (c.status, c.reason.clone().unwrap_or_default())).unwrap()
    };
    assert!(crosscheck::registered().is_none());
    assert!(run().1.contains("no second decoding engine"));
    crosscheck::register(Arc::new(Refuses));
    assert!(crosscheck::registered().is_some());
    assert_eq!(run(), (Status::NotRun, "registered engine refused".into()));
    crosscheck::unregister();
    assert!(run().1.contains("no second decoding engine"));
}
