//! The transport: a Unix socket for each application, in a directory that is
//! private to the user.

pub mod client;
pub mod directory;
pub mod limits;
#[cfg(feature = "application")]
pub mod server;

use std::io::{ErrorKind, Read, Result};
use std::os::unix::net::UnixStream;
use std::time::Instant;

use rustix::net::SendFlags;

/// How many bytes to read or write at once.
const CHUNK: usize = 16 * 1024;

/// A connection, read by the line.
pub(crate) struct Lines {
    pub stream: UnixStream,
    /// Received and not yet returned.
    buffer: Vec<u8>,
    /// Whether the rest of a line that was too long is still to come.
    skipping: bool,
}

pub(crate) enum Line {
    /// Without its line break. The last one of a connection may lack it.
    Message(Vec<u8>),
    /// Longer than allowed. The next call skips the rest of it.
    TooLong,
    /// The other side has closed the connection.
    End,
}

impl Lines {
    pub fn new(stream: UnixStream) -> Lines {
        Lines {
            stream,
            buffer: Vec::new(),
            skipping: false,
        }
    }

    /// Waits for a line until `deadline`, however slowly it arrives.
    pub fn read(&mut self, limit: usize, deadline: Instant) -> Result<Line> {
        let mut searched = 0;
        loop {
            let end = self.buffer[searched..].iter().position(|b| *b == b'\n');
            if let Some(end) = end.map(|end| searched + end) {
                let rest = self.buffer.split_off(end + 1);
                let mut line = std::mem::replace(&mut self.buffer, rest);
                line.truncate(end);
                searched = 0;
                if std::mem::take(&mut self.skipping) {
                    continue;
                }
                return Ok(if end > limit {
                    Line::TooLong
                } else {
                    Line::Message(line)
                });
            }
            if self.skipping {
                self.buffer.clear();
            } else if self.buffer.len() > limit {
                self.buffer = Vec::new();
                self.skipping = true;
                return Ok(Line::TooLong);
            }
            searched = self.buffer.len();

            let mut chunk = [0; CHUNK];
            let timeout = remaining(deadline)?;
            match self.stream.set_read_timeout(Some(timeout)) {
                // What has arrived is still to be read, and nothing waits.
                Err(error) if is_gone(&error) => {}
                set => set?,
            }
            match self.stream.read(&mut chunk) {
                Ok(0) if self.buffer.is_empty() => return Ok(Line::End),
                Ok(0) => return Ok(Line::Message(std::mem::take(&mut self.buffer))),
                Ok(length) => self.buffer.extend(&chunk[..length]),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    }

    /// Sends a line until `deadline`, however slowly the other side reads.
    pub fn write(&mut self, line: &str, deadline: Instant) -> Result<()> {
        let sent = self.send(line, deadline);
        sent.map_err(|error| match is_gone(&error) {
            true => ErrorKind::BrokenPipe.into(),
            false => error,
        })
    }

    fn send(&mut self, line: &str, deadline: Instant) -> Result<()> {
        // A host that is not written in Rust may die of SIGPIPE.
        #[cfg(target_vendor = "apple")]
        let flags = {
            rustix::net::sockopt::set_socket_nosigpipe(&self.stream, true)?;
            SendFlags::empty()
        };
        #[cfg(not(target_vendor = "apple"))]
        let flags = SendFlags::NOSIGNAL;
        for mut bytes in [line.as_bytes(), b"\n"] {
            while !bytes.is_empty() {
                let timeout = remaining(deadline)?;
                self.stream.set_write_timeout(Some(timeout))?;
                // Only so much at once, because the system applies the timeout
                // anew whenever the other side has read a little.
                let next = &bytes[..bytes.len().min(CHUNK)];
                match rustix::net::send(&self.stream, next, flags) {
                    Ok(length) => bytes = &bytes[length..],
                    Err(rustix::io::Errno::INTR) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        Ok(())
    }
}

/// Whether an option of a socket could not be set because the other side has
/// closed the connection. Only Apple's systems refuse that.
fn is_gone(error: &std::io::Error) -> bool {
    cfg!(target_vendor = "apple") && error.kind() == ErrorKind::InvalidInput
}

/// The time left, which is never zero.
fn remaining(deadline: Instant) -> Result<std::time::Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        Err(ErrorKind::TimedOut.into())
    } else {
        Ok(left)
    }
}

/// Whether the process at the other end belongs to the same user. The
/// directory keeps everyone else out already; this also covers a directory
/// that was exchanged. Only Linux tells it through `rustix`.
pub(crate) fn is_own_user(stream: &UnixStream) -> bool {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let peer = rustix::net::sockopt::socket_peercred(stream);
        peer.is_ok_and(|peer| is_same_user(peer.uid.as_raw()))
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        let _ = stream;
        true
    }
}

/// Whether a user id is that of this process.
fn is_same_user(uid: u32) -> bool {
    uid == rustix::process::geteuid().as_raw()
}
