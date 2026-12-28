//! SCM_RIGHTS sealed memfd lease and Unix-socket framing (D-SB1).
//!
//! Secrets and passphrases are transferred strictly via sealed anonymous memfd descriptors
//! (MFD_CLOEXEC | MFD_ALLOW_SEALING, sealed with WRITE | SHRINK | GROW | SEAL) over
//! Unix domain socket SCM_RIGHTS ancillary messages — never in JSON payloads, argv, env, or logs.

use std::fs::File;
use std::io::{IoSlice, IoSliceMut, Read, Seek, SeekFrom, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;

use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer, SendAncillaryMessage, SendFlags, recvmsg, sendmsg};
use zeroize::Zeroizing;

use crate::error::{BrokerError, Result};
use crate::types::{MAX_PASSPHRASE_BYTES, MAX_SECRET_BYTES, SecretBytes};

/// Maximum number of file descriptors accepted in a single SCM_RIGHTS message.
pub const MAX_ANCILLARY_FDS: usize = 2;

/// Create a read-only, immutable sealed memfd holding a single secret or passphrase.
pub fn create_sealed_memfd(secret: &[u8]) -> Result<OwnedFd> {
    let fd = memfd_create(c"cfa4-secret-lease", MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING)
        .map_err(|e| BrokerError::Internal(format!("memfd_create failed: {e}")))?;
    let mut file = File::from(fd);
    file.write_all(secret)?;
    file.seek(SeekFrom::Start(0))?;
    let owned = OwnedFd::from(file);
    fcntl_add_seals(&owned, SealFlags::WRITE | SealFlags::SHRINK | SealFlags::GROW | SealFlags::SEAL)
        .map_err(|e| BrokerError::Internal(format!("fcntl F_ADD_SEALS failed: {e}")))?;
    Ok(owned)
}

/// Read a secret from a received OwnedFd into a zeroizing SecretBytes buffer.
pub fn read_secret_from_fd(fd: OwnedFd, max_bytes: usize, is_passphrase: bool) -> Result<SecretBytes> {
    let mut file = File::from(fd);
    // Best-effort rewind in case the sender did not seek back to 0 (pipes ignore seek error).
    let _ = file.seek(SeekFrom::Start(0));
    let mut buf = Zeroizing::new(Vec::new());
    let limit = (max_bytes as u64).saturating_add(1);
    file.take(limit).read_to_end(&mut buf)?;
    if buf.len() > max_bytes {
        return Err(BrokerError::InvalidRequest(format!("FD payload exceeds {max_bytes} bytes")));
    }
    let raw = std::mem::take(&mut *buf);
    if is_passphrase { SecretBytes::new_passphrase(raw) } else { SecretBytes::new(raw) }
}

/// Read a secret value (up to MAX_SECRET_BYTES) from a received OwnedFd.
pub fn read_secret_value_fd(fd: OwnedFd) -> Result<SecretBytes> {
    read_secret_from_fd(fd, MAX_SECRET_BYTES, false)
}

/// Read a passphrase (up to MAX_PASSPHRASE_BYTES) from a received OwnedFd.
pub fn read_passphrase_fd(fd: OwnedFd) -> Result<SecretBytes> {
    read_secret_from_fd(fd, MAX_PASSPHRASE_BYTES, true)
}

/// Send a newline-terminated JSON message along with 0..=2 file descriptors via SCM_RIGHTS.
pub fn send_frame(stream: &UnixStream, json_bytes: &[u8], fds: &[BorrowedFd<'_>]) -> Result<()> {
    if fds.len() > MAX_ANCILLARY_FDS {
        return Err(BrokerError::InvalidRequest("too many ancillary file descriptors".into()));
    }
    let mut payload = Vec::with_capacity(json_bytes.len() + 1);
    payload.extend_from_slice(json_bytes);
    if !payload.ends_with(b"\n") {
        payload.push(b'\n');
    }

    let mut offset = 0usize;
    if !fds.is_empty() {
        let mut cmsg_buf = [MaybeUninit::<u8>::uninit(); rustix::cmsg_space!(ScmRights(MAX_ANCILLARY_FDS))];
        let mut ancillary = SendAncillaryBuffer::new(&mut cmsg_buf);
        if !ancillary.push(SendAncillaryMessage::ScmRights(fds)) {
            return Err(BrokerError::Internal("ancillary buffer too small for SCM_RIGHTS".into()));
        }
        let iov = [IoSlice::new(&payload)];
        let sent = sendmsg(stream.as_fd(), &iov, &mut ancillary, SendFlags::NOSIGNAL).map_err(|e| BrokerError::Io(std::io::Error::from(e)))?;
        if sent == 0 {
            return Err(BrokerError::Io(std::io::Error::new(std::io::ErrorKind::WriteZero, "sendmsg wrote zero bytes")));
        }
        offset = sent;
    }

    while offset < payload.len() {
        let iov = [IoSlice::new(&payload[offset..])];
        let mut empty_buf = [];
        let mut ancillary = SendAncillaryBuffer::new(&mut empty_buf);
        let sent = sendmsg(stream.as_fd(), &iov, &mut ancillary, SendFlags::NOSIGNAL).map_err(|e| BrokerError::Io(std::io::Error::from(e)))?;
        if sent == 0 {
            return Err(BrokerError::Io(std::io::Error::new(std::io::ErrorKind::WriteZero, "sendmsg wrote zero bytes")));
        }
        offset += sent;
    }
    Ok(())
}

/// Receive one newline-terminated JSON line and any accompanying SCM_RIGHTS file descriptors.
pub fn recv_frame(stream: &UnixStream, max_bytes: usize) -> Result<(Vec<u8>, Vec<OwnedFd>)> {
    let mut line = Vec::new();
    let mut fds = Vec::new();
    let mut chunk = [0u8; 4096];

    loop {
        let mut cmsg_buf = [MaybeUninit::<u8>::uninit(); rustix::cmsg_space!(ScmRights(MAX_ANCILLARY_FDS))];
        let mut ancillary = RecvAncillaryBuffer::new(&mut cmsg_buf);
        let mut iov = [IoSliceMut::new(&mut chunk)];
        let msg = recvmsg(stream.as_fd(), &mut iov, &mut ancillary, RecvFlags::CMSG_CLOEXEC).map_err(|e| BrokerError::Io(std::io::Error::from(e)))?;

        for cmsg in ancillary.drain() {
            if let RecvAncillaryMessage::ScmRights(iter) = cmsg {
                for fd in iter {
                    if fds.len() < MAX_ANCILLARY_FDS {
                        fds.push(fd);
                    } else {
                        return Err(BrokerError::InvalidRequest("unexpected extra file descriptors".into()));
                    }
                }
            }
        }

        if msg.bytes == 0 {
            if line.is_empty() {
                return Err(BrokerError::Io(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "peer closed connection before sending frame")));
            }
            break;
        }

        let data = &chunk[..msg.bytes];
        if let Some(pos) = data.iter().position(|&b| b == b'\n') {
            if line.len() + pos > max_bytes {
                return Err(BrokerError::InvalidRequest(format!("frame exceeds {max_bytes} bytes")));
            }
            line.extend_from_slice(&data[..pos]);
            break;
        }
        if line.len() + data.len() > max_bytes {
            return Err(BrokerError::InvalidRequest(format!("frame exceeds {max_bytes} bytes")));
        }
        line.extend_from_slice(data);
    }

    Ok((line, fds))
}
