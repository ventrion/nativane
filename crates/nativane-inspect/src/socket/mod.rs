//! The transport: a Unix socket for each application, in a directory that is
//! private to the user.

pub mod client;
pub mod directory;
#[cfg(feature = "application")]
pub mod server;
#[cfg_attr(unix, path = "unix.rs")]
#[cfg_attr(windows, path = "windows/mod.rs")]
mod system;

use std::io::{ErrorKind, Read, Result};
use std::sync::Arc;
use std::time::Instant;

use system::{UnixStream, is_own_user};

/// How many bytes to read or write at once.
const CHUNK: usize = 16 * 1024;

/// A connection, read by the line.
pub(crate) struct Lines {
    /// The only handle of the connection, which who needs it elsewhere shares. There must
    /// be no second one from `try_clone` that is closed while the connection is in use: if
    /// another process looks at it in that moment, as `lsof` does, macOS takes the whole
    /// socket for closed from then on (`soo_drain` in XNU), and reading fails for good.
    pub stream: Arc<UnixStream>,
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
            stream: Arc::new(stream),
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
            match (&*self.stream).read(&mut chunk) {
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
        for mut bytes in [line.as_bytes(), b"\n"] {
            while !bytes.is_empty() {
                let timeout = remaining(deadline)?;
                self.stream.set_write_timeout(Some(timeout))?;
                // Only so much at once, because the system applies the timeout
                // anew whenever the other side has read a little.
                let next = &bytes[..bytes.len().min(CHUNK)];
                match system::send(&self.stream, next) {
                    Ok(length) => bytes = &bytes[length..],
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(error) => return Err(error),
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
