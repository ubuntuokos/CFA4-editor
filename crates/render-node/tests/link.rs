//! End-to-end tests of the render-node link over real TLS on the loopback interface (KDN-14 S5 gate).

use cfa4_render_node::client::{self, ClientError, Credentials, PairedNode};
use cfa4_render_node::wire::{self, Message};
use cfa4_render_node::{Node, NodeConfig, NodeError};
use std::net::SocketAddr;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

struct Rig {
    _state: tempfile::TempDir,
    _folder: tempfile::TempDir,
    state_path: std::path::PathBuf,
    folder_path: std::path::PathBuf,
}

fn rig() -> Rig {
    let state = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    Rig { state_path: state.path().to_path_buf(), folder_path: folder.path().to_path_buf(), _state: state, _folder: folder }
}

fn config(rig: &Rig, enabled: bool) -> NodeConfig {
    NodeConfig { enabled, bind: "127.0.0.1:0".parse().unwrap(), state_dir: rig.state_path.clone(), folder: rig.folder_path.clone() }
}

fn start(rig: &Rig) -> (Node, SocketAddr) {
    let node = Node::start(config(rig, true)).unwrap();
    let addr = node.local_addr();
    (node, addr)
}

fn pair(addr: SocketAddr, code: &str) -> Result<PairedNode, ClientError> {
    let session = client::connect(addr, &Credentials::Pair { code: code.to_string() }, T)?;
    session.paired.ok_or_else(|| ClientError::Protocol("no identity".into()))
}

#[test]
fn a_disabled_node_does_not_start() {
    let r = rig();
    assert!(matches!(Node::start(config(&r, false)), Err(NodeError::Disabled)));
}

#[test]
fn pairing_then_reconnecting_with_the_token_works() {
    let r = rig();
    let (node, addr) = start(&r);
    let code = node.new_pairing_code().unwrap();
    let paired = pair(addr, &code.to_lowercase()).unwrap();
    assert_eq!(paired.fingerprint, node.fingerprint());
    assert_eq!(node.paired_count(), 1);
    let mut again = client::connect(addr, &Credentials::Paired(paired), T).unwrap();
    again.ping().unwrap();
    node.stop();
}

#[test]
fn a_pairing_code_works_once() {
    let r = rig();
    let (node, addr) = start(&r);
    let code = node.new_pairing_code().unwrap();
    pair(addr, &code).unwrap();
    assert!(matches!(pair(addr, &code), Err(ClientError::Denied(_))));
    assert_eq!(node.paired_count(), 1);
    node.stop();
}

#[test]
fn a_wrong_code_is_refused_and_a_few_tries_burn_the_offer() {
    let r = rig();
    let (node, addr) = start(&r);
    let code = node.new_pairing_code().unwrap();
    for _ in 0..5 {
        assert!(matches!(pair(addr, "0000-0000-0000-0000"), Err(ClientError::Denied(_))));
    }
    // the real code no longer works either: the offer is burned
    assert!(matches!(pair(addr, &code), Err(ClientError::Denied(_))));
    assert_eq!(node.paired_count(), 0);
    node.stop();
}

#[test]
fn without_an_offer_nobody_pairs() {
    let r = rig();
    let (node, addr) = start(&r);
    assert!(matches!(pair(addr, "0000-0000-0000-0000"), Err(ClientError::Denied(_))));
    node.stop();
}

#[test]
fn an_unknown_identity_or_wrong_token_is_refused() {
    let r = rig();
    let (node, addr) = start(&r);
    let code = node.new_pairing_code().unwrap();
    let paired = pair(addr, &code).unwrap();
    let wrong_token = PairedNode { token: "00".repeat(32), ..paired.clone() };
    assert!(matches!(client::connect(addr, &Credentials::Paired(wrong_token), T), Err(ClientError::Denied(_))));
    let stranger = PairedNode { id: "ff".repeat(16), ..paired };
    assert!(matches!(client::connect(addr, &Credentials::Paired(stranger), T), Err(ClientError::Denied(_))));
    node.stop();
}

#[test]
fn an_unauthenticated_peer_gets_nothing_but_a_refusal() {
    let r = rig();
    let (node, addr) = start(&r);
    let (mut session, _nonce) = client::open(addr, T).unwrap();
    session.send(&Message::Ping).unwrap();
    assert!(matches!(session.recv().unwrap(), Message::Denied { .. }));
    // a long hostile frame before authentication is not even read in full
    let (mut session2, _) = client::open(addr, T).unwrap();
    session2.send(&Message::Pair { nonce: "a".repeat(10_000), proof: String::new() }).unwrap();
    assert!(session2.recv().is_err());
    node.stop();
}

#[test]
fn a_node_with_another_certificate_is_not_the_paired_node() {
    let (r1, r2) = (rig(), rig());
    let (node1, addr1) = start(&r1);
    let (node2, addr2) = start(&r2);
    let code = node1.new_pairing_code().unwrap();
    let paired = pair(addr1, &code).unwrap();
    // the stored fingerprint belongs to node 1; node 2 cannot take its place
    assert!(matches!(client::connect(addr2, &Credentials::Paired(paired), T), Err(ClientError::WrongNode)));
    // and the code shown by node 1 proves nothing to node 2
    let code2 = node2.new_pairing_code().unwrap();
    assert!(matches!(pair(addr2, &code), Err(ClientError::Denied(_))));
    assert!(pair(addr2, &code2).is_ok());
    node1.stop();
    node2.stop();
}

#[test]
fn the_pairing_survives_a_restart_with_the_same_certificate() {
    let r = rig();
    let (node, addr) = start(&r);
    let code = node.new_pairing_code().unwrap();
    let paired = pair(addr, &code).unwrap();
    node.stop();
    let (again, addr2) = start(&r);
    assert_eq!(again.fingerprint(), paired.fingerprint);
    client::connect(addr2, &Credentials::Paired(paired), T).unwrap().ping().unwrap();
    again.stop();
}

#[test]
fn the_node_never_runs_a_command() {
    // the protocol has no message that names a program, a path or a command
    let body = br#"{"t":"run","cmd":"touch /tmp/cfa4-render-node-pwned"}"#;
    let mut frame = (body.len() as u32).to_be_bytes().to_vec();
    frame.extend_from_slice(body);
    assert!(wire::read_frame(&mut frame.as_slice(), wire::MAX_FRAME).is_err());
    assert!(!std::path::Path::new("/tmp/cfa4-render-node-pwned").exists());
}

#[test]
fn the_key_and_the_pairing_list_are_private_files() {
    use std::os::unix::fs::PermissionsExt;
    let r = rig();
    let (node, addr) = start(&r);
    let code = node.new_pairing_code().unwrap();
    pair(addr, &code).unwrap();
    for name in ["node-key.der", "node-cert.der", "paired.json"] {
        let mode = std::fs::metadata(r.state_path.join(name)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{name}");
    }
    node.stop();
}
