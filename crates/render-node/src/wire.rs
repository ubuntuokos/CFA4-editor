//! The messages of the render-node protocol and their framing: a 4-byte big-endian length, then one JSON message.
//!
//! Every frame is bounded and every field is hostile (R2.4): a bad frame is a refusal, never a panic.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{Read, Write};

pub const PROTOCOL: u32 = 1;
/// Longest frame before the peer is authenticated.
pub const MAX_FRAME_PRE_AUTH: usize = 4096;
/// Longest frame once it is.
pub const MAX_FRAME: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Message {
    /// The node's first message: the protocol version and a fresh nonce.
    Challenge {
        protocol: u32,
        nonce: String,
    },
    /// First connection: the proof of the pairing code.
    Pair {
        nonce: String,
        proof: String,
    },
    /// The node's answer to a good `Pair`: the new identity, the long-term token and the node's own proof.
    Paired {
        id: String,
        token: String,
        proof: String,
    },
    /// Later connection: the proof of the long-term token.
    Auth {
        id: String,
        nonce: String,
        proof: String,
    },
    /// The node's answer to a good `Auth`: its own proof.
    Ok {
        proof: String,
    },
    Denied {
        reason: String,
    },
    Ping,
    Pong,
    /// Editor to node: a file is coming (`size` bytes, `sha256` in hex). The name is relative to the node folder.
    Put {
        name: String,
        size: u64,
        sha256: String,
    },
    /// Node to editor: the `Put` is accepted, send the chunks.
    PutReady,
    /// A piece of a file, in hex (either direction).
    Chunk {
        hex: String,
    },
    /// Node to editor: the file arrived whole and its checksum matches.
    Stored {
        sha256: String,
    },
    /// Editor to node: send this file back.
    Get {
        name: String,
    },
    /// Node to editor: the file is coming, its size and checksum first.
    Blob {
        size: u64,
        sha256: String,
    },
}

#[derive(Debug)]
pub enum WireError {
    Io(std::io::Error),
    TooLarge(usize),
    Bad(String),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "connection: {e}"),
            Self::TooLarge(n) => write!(f, "frame of {n} bytes is over the limit"),
            Self::Bad(why) => write!(f, "bad message: {why}"),
        }
    }
}

impl std::error::Error for WireError {}

impl From<std::io::Error> for WireError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

pub fn write_frame<W: Write>(w: &mut W, message: &Message) -> Result<(), WireError> {
    let body = serde_json::to_vec(message).map_err(|e| WireError::Bad(e.to_string()))?;
    let len = u32::try_from(body.len()).map_err(|_| WireError::TooLarge(body.len()))?;
    w.write_all(&len.to_be_bytes())?;
    w.write_all(&body)?;
    w.flush()?;
    Ok(())
}

pub fn read_frame<R: Read>(r: &mut R, max: usize) -> Result<Message, WireError> {
    let mut len = [0_u8; 4];
    r.read_exact(&mut len)?;
    let n = usize::try_from(u32::from_be_bytes(len)).unwrap_or(usize::MAX);
    if n > max {
        return Err(WireError::TooLarge(n));
    }
    let mut body = vec![0_u8; n];
    r.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(|e| WireError::Bad(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_through_a_frame_and_back() {
        let m = Message::Auth { id: "a".into(), nonce: "b".into(), proof: "c".into() };
        let mut buf = Vec::new();
        write_frame(&mut buf, &m).unwrap();
        assert_eq!(read_frame(&mut buf.as_slice(), MAX_FRAME).unwrap(), m);
    }

    #[test]
    fn hostile_frames_are_refused_not_allocated() {
        let mut big = (u32::MAX).to_be_bytes().to_vec();
        big.extend_from_slice(b"x");
        assert!(matches!(read_frame(&mut big.as_slice(), MAX_FRAME), Err(WireError::TooLarge(_))));
        let mut junk = 5_u32.to_be_bytes().to_vec();
        junk.extend_from_slice(b"12345");
        assert!(matches!(read_frame(&mut junk.as_slice(), MAX_FRAME), Err(WireError::Bad(_))));
        let mut unknown = Vec::new();
        let body = br#"{"t":"runThis","cmd":"rm -rf /"}"#;
        unknown.extend_from_slice(&(body.len() as u32).to_be_bytes());
        unknown.extend_from_slice(body);
        assert!(matches!(read_frame(&mut unknown.as_slice(), MAX_FRAME), Err(WireError::Bad(_))));
        let short = 10_u32.to_be_bytes().to_vec();
        assert!(matches!(read_frame(&mut short.as_slice(), MAX_FRAME), Err(WireError::Io(_))));
    }
}
