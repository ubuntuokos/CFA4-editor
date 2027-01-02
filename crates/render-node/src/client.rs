//! The editor side of the render-node link: pair once, then reconnect with the stored token.

use crate::pairing;
use crate::tls;
use crate::wire::{self, MAX_FRAME, MAX_FRAME_PRE_AUTH, Message, PROTOCOL, WireError};
use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};
use std::fmt;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

#[derive(Debug)]
pub enum ClientError {
    Connect(String),
    Wire(WireError),
    /// The node is not the one that was paired (or the one that showed the code).
    WrongNode,
    Denied(String),
    Protocol(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(why) => write!(f, "cannot connect: {why}"),
            Self::Wire(e) => write!(f, "{e}"),
            Self::WrongNode => f.write_str("this is not the paired render node (certificate or proof differs)"),
            Self::Denied(why) => write!(f, "the node refused the connection: {why}"),
            Self::Protocol(why) => write!(f, "protocol: {why}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<WireError> for ClientError {
    fn from(e: WireError) -> Self {
        Self::Wire(e)
    }
}

/// What the editor stores after pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedNode {
    pub id: String,
    pub token: String,
    pub fingerprint: String,
}

pub enum Credentials {
    /// First connection, with the code the node shows.
    Pair {
        code: String,
    },
    Paired(PairedNode),
}

pub struct Session {
    tls: StreamOwned<ClientConnection, TcpStream>,
    /// Set after a successful `Pair`: keep it.
    pub paired: Option<PairedNode>,
    /// The node's certificate fingerprint as seen in the handshake.
    pub fingerprint: String,
}

/// TLS handshake and the node's `Challenge`, before any proof. For tests and for `connect`.
pub fn open(addr: SocketAddr, timeout: Duration) -> Result<(Session, String), ClientError> {
    let stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| ClientError::Connect(e.to_string()))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let config = tls::client_config().map_err(ClientError::Connect)?;
    let name = ServerName::try_from(tls::NODE_NAME).map_err(|e| ClientError::Connect(e.to_string()))?;
    let conn = ClientConnection::new(config, name).map_err(|e| ClientError::Connect(e.to_string()))?;
    let mut tls = StreamOwned::new(conn, stream);
    let challenge = wire::read_frame(&mut tls, MAX_FRAME_PRE_AUTH)?;
    let Message::Challenge { protocol, nonce } = challenge else {
        return Err(ClientError::Protocol("the node did not start with a challenge".into()));
    };
    if protocol != PROTOCOL {
        return Err(ClientError::Protocol(format!("protocol {protocol}, this editor speaks {PROTOCOL}")));
    }
    let fingerprint = tls.conn.peer_certificates().and_then(|c| c.first()).map(|c| pairing::fingerprint(c.as_ref())).ok_or(ClientError::WrongNode)?;
    Ok((Session { tls, paired: None, fingerprint }, nonce))
}

pub fn connect(addr: SocketAddr, credentials: &Credentials, timeout: Duration) -> Result<Session, ClientError> {
    let (mut session, server_nonce) = open(addr, timeout)?;
    let client_nonce = pairing::random_hex(16).map_err(ClientError::Connect)?;
    let fp = session.fingerprint.clone();
    match credentials {
        Credentials::Pair { code } => {
            let code = pairing::normalise(code).ok_or_else(|| ClientError::Denied("that is not a pairing code".into()))?;
            let proof = pairing::proof(code.as_bytes(), "pair", &fp, &server_nonce, &client_nonce);
            session.send(&Message::Pair { nonce: client_nonce.clone(), proof })?;
            match session.recv_pre_auth()? {
                Message::Paired { id, token, proof } => {
                    let expected = pairing::proof(code.as_bytes(), "pair-node", &fp, &server_nonce, &client_nonce);
                    if !pairing::same(&expected, &proof) {
                        return Err(ClientError::WrongNode);
                    }
                    session.paired = Some(PairedNode { id, token, fingerprint: fp });
                }
                Message::Denied { reason } => return Err(ClientError::Denied(reason)),
                _ => return Err(ClientError::Protocol("unexpected answer to pairing".into())),
            }
        }
        Credentials::Paired(node) => {
            if !pairing::same(&node.fingerprint, &fp) {
                return Err(ClientError::WrongNode);
            }
            let proof = pairing::proof(node.token.as_bytes(), "auth", &fp, &server_nonce, &client_nonce);
            session.send(&Message::Auth { id: node.id.clone(), nonce: client_nonce.clone(), proof })?;
            match session.recv_pre_auth()? {
                Message::Ok { proof } => {
                    let expected = pairing::proof(node.token.as_bytes(), "auth-node", &fp, &server_nonce, &client_nonce);
                    if !pairing::same(&expected, &proof) {
                        return Err(ClientError::WrongNode);
                    }
                }
                Message::Denied { reason } => return Err(ClientError::Denied(reason)),
                _ => return Err(ClientError::Protocol("unexpected answer to authentication".into())),
            }
        }
    }
    Ok(session)
}

impl Session {
    pub fn send(&mut self, message: &Message) -> Result<(), ClientError> {
        Ok(wire::write_frame(&mut self.tls, message)?)
    }

    fn recv_pre_auth(&mut self) -> Result<Message, ClientError> {
        Ok(wire::read_frame(&mut self.tls, MAX_FRAME_PRE_AUTH)?)
    }

    pub fn recv(&mut self) -> Result<Message, ClientError> {
        Ok(wire::read_frame(&mut self.tls, MAX_FRAME)?)
    }

    pub fn ping(&mut self) -> Result<(), ClientError> {
        self.send(&Message::Ping)?;
        match self.recv()? {
            Message::Pong => Ok(()),
            Message::Denied { reason } => Err(ClientError::Denied(reason)),
            _ => Err(ClientError::Protocol("no pong".into())),
        }
    }
}
