//! B4 acceptance: a parser/worker crash in the media host does not take down the caller.

use cfa4_media_host_client::client::Host;

fn host_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_cfa4-media-host"))
}

#[test]
fn host_crash_does_not_kill_the_caller() {
    let bin = host_bin();
    let mut host = Host::spawn_with(&bin, &["--allow-crash", "--unprotected"]).expect("start media host");
    host.ping().expect("host answers ping");
    host.crash().expect("host aborts");
    let err = host.ping().expect_err("a crashed host is an error");
    assert!(matches!(err, cfa4_media_host_client::HostError::Crashed | cfa4_media_host_client::HostError::Io(_)), "{err}");
    // the caller is still alive
    assert_eq!(2 + 2, 4);
}

#[test]
fn hostile_open_path_is_rejected() {
    let bin = host_bin();
    let mut host = Host::spawn_with(&bin, &["--unprotected"]).expect("start media host");
    let err = host.open(std::path::Path::new("/media/../etc/passwd")).expect_err("path with ..");
    let msg = err.to_string();
    assert!(msg.contains("..") || msg.contains("path"), "{msg}");
}
