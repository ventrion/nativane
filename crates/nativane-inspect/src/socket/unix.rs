//! What the transport needs of a Unix system: the sockets of the standard
//! library, and a directory that is reached only through an open handle.

use std::fmt::Display;
use std::io::Result as IoResult;
use std::os::fd::OwnedFd;
#[cfg(feature = "application")]
pub(super) use std::os::unix::net::UnixListener;
pub(super) use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, CWD, Dir, FileType, FlockOperation, Mode, OFlags, Stat};
use rustix::io::Errno;
use rustix::net::{AddressFamily, SendFlags, SocketAddrUnix, SocketType};
use rustix::process::{Pid, geteuid};

use super::directory::{DirectoryError, Rights};

/// The variables that say where the directory is, for messages.
pub(super) const VARIABLES: &str = "XDG_RUNTIME_DIR or TMPDIR";

/// What to do about a directory that others can get into.
pub(super) const CLOSED: &str = "it must have mode 700";

/// `$XDG_RUNTIME_DIR/nativane`, or `nativane-<user id>` in the temporary
/// directory.
pub(super) fn default_path() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    match runtime.filter(|path| path.is_absolute()) {
        Some(path) => path.join("nativane"),
        None => std::env::temp_dir().join(format!("nativane-{}", geteuid().as_raw())),
    }
}

/// The rights of this process. Who runs as root is another user here, with a
/// directory of his own.
pub(super) fn rights() -> Result<Rights, DirectoryError> {
    Ok(Rights::Normal)
}

/// A directory that has passed all checks. It is opened once, without following
/// a symbolic link, and checked through the open handle. Its parent is checked
/// too, so that nobody else can put another directory in its place between the
/// check and the use.
pub(super) struct Place {
    path: PathBuf,
    handle: OwnedFd,
}

/// Device and inode, to tell a socket from one that has taken its place.
pub(super) type FileId = (u64, u64);

impl Place {
    /// `None` if it does not exist.
    pub fn open(path: &Path, _: Rights) -> Result<Option<Place>, DirectoryError> {
        let error = |error: Errno| DirectoryError::io(path, error);
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(DirectoryError::NoDirectory(path.into()));
        };
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let above = match rustix::fs::openat(CWD, parent, flags, Mode::empty()) {
            Err(Errno::NOENT) => return Ok(None),
            above => above.map_err(|error| DirectoryError::io(parent, error))?,
        };
        let stat = rustix::fs::fstat(&above).map_err(error)?;
        // Where others can write, only the sticky bit keeps them from
        // replacing what is not theirs.
        let mode = Mode::from_raw_mode(stat.st_mode);
        let is_closed = !mode.intersects(Mode::WGRP | Mode::WOTH) || mode.contains(Mode::SVTX);
        if !is_closed || !is_trusted(stat.st_uid) {
            return Err(DirectoryError::UnsafeParent(parent.into()));
        }

        let handle = match rustix::fs::openat(&above, name, flags | OFlags::NOFOLLOW, Mode::empty())
        {
            Err(Errno::NOENT) => return Ok(None),
            Err(Errno::LOOP | Errno::NOTDIR) => {
                return Err(DirectoryError::NoDirectory(path.into()));
            }
            handle => handle.map_err(error)?,
        };
        let stat = rustix::fs::fstat(&handle).map_err(error)?;
        if !is_same_user(stat.st_uid) {
            return Err(DirectoryError::ForeignOwner {
                path: path.into(),
                owner: stat.st_uid.to_string(),
            });
        }
        let mode = Mode::from_raw_mode(stat.st_mode);
        if mode.intersects(Mode::RWXG | Mode::RWXO) {
            let mode = mode & (Mode::RWXU | Mode::RWXG | Mode::RWXO);
            return Err(DirectoryError::Accessible {
                path: path.into(),
                access: format!("mode {:o}", mode.as_raw_mode()),
            });
        }
        Ok(Some(Place {
            path: path.into(),
            handle,
        }))
    }

    /// Creates the directory, for this user only.
    #[cfg(feature = "application")]
    pub fn create(path: &Path, _: Rights) -> IoResult<()> {
        Ok(rustix::fs::mkdir(path, Mode::RWXU)?)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The names of all that is in it.
    pub fn names(&self) -> IoResult<Vec<String>> {
        let entries = Dir::read_from(&self.handle)?;
        let names = entries.map(|entry| {
            let name = entry?.file_name().to_string_lossy().into_owned();
            Ok(name)
        });
        names.collect()
    }

    /// What identifies a socket file. An error if it is something else.
    pub fn socket(&self, name: impl Display) -> IoResult<FileId> {
        Ok(identity(&self.stat(name)?))
    }

    fn stat(&self, name: impl Display) -> Result<Stat, Errno> {
        let stat = rustix::fs::statat(&self.handle, name.to_string(), AtFlags::SYMLINK_NOFOLLOW)?;
        if FileType::from_raw_mode(stat.st_mode) == FileType::Socket {
            Ok(stat)
        } else {
            Err(Errno::NOTSOCK)
        }
    }

    /// Whether the process that has made a socket is gone.
    pub fn is_left(&self, _: impl Display, pid: u32) -> bool {
        !process_exists(pid)
    }

    pub fn remove(&self, name: impl Display) -> IoResult<()> {
        let removed = rustix::fs::unlinkat(&self.handle, name.to_string(), AtFlags::empty());
        Ok(removed?)
    }

    fn address(&self, name: impl Display) -> Result<SocketAddrUnix, Errno> {
        SocketAddrUnix::new(self.path.join(name.to_string()))
    }

    /// Connects to a socket, without waiting: an application that does not even
    /// accept connections gives `WouldBlock`.
    pub fn connect(&self, name: impl Display) -> IoResult<UnixStream> {
        let stream = UnixStream::from(new_socket()?);
        stream.set_nonblocking(true)?;
        rustix::net::connect(&stream, &self.address(name)?)?;
        stream.set_nonblocking(false)?;
        Ok(stream)
    }

    /// Creates a socket for this user only, and listens at it.
    #[cfg(feature = "application")]
    pub fn listen(&self, name: impl Display + Copy) -> IoResult<(UnixListener, FileId)> {
        let socket = new_socket()?;
        rustix::net::bind(&socket, &self.address(name)?)?;
        // Both fail if the path does not lead to the directory that was checked.
        let mode = Mode::RUSR | Mode::WUSR;
        rustix::fs::chmodat(&self.handle, name.to_string(), mode, AtFlags::empty())?;
        let file = self.socket(name)?;
        // Nobody can connect before this.
        rustix::net::listen(&socket, 16)?;
        Ok((socket.into(), file))
    }

    /// Two connected sockets, for this process.
    #[cfg(feature = "application")]
    pub fn pair(&self) -> IoResult<(UnixStream, UnixStream)> {
        UnixStream::pair()
    }

    /// Keeps other applications and clients from changing the directory, until
    /// the result is dropped. `None` if one of them does so.
    pub fn try_lock(&self) -> IoResult<Option<Lock<'_>>> {
        loop {
            match rustix::fs::flock(&self.handle, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => return Ok(Some(Lock(self))),
                Err(Errno::WOULDBLOCK) => return Ok(None),
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

pub(super) struct Lock<'a>(&'a Place);

impl Drop for Lock<'_> {
    fn drop(&mut self) {
        let _ = rustix::fs::flock(&self.0.handle, FlockOperation::Unlock);
    }
}

/// Sends what fits, as `write` does. A host that is not written in Rust may die
/// of SIGPIPE, so there is none.
pub(super) fn send(stream: &UnixStream, bytes: &[u8]) -> IoResult<usize> {
    #[cfg(target_vendor = "apple")]
    let flags = {
        rustix::net::sockopt::set_socket_nosigpipe(stream, true)?;
        SendFlags::empty()
    };
    #[cfg(not(target_vendor = "apple"))]
    let flags = SendFlags::NOSIGNAL;
    Ok(rustix::net::send(stream, bytes, flags)?)
}

/// Whether the owner of the parent directory, who can replace what is in it,
/// may be this user.
pub(super) fn is_trusted(owner: u32) -> bool {
    owner == 0 || is_same_user(owner)
}

/// Whether a user id is that of this process.
pub(super) fn is_same_user(uid: u32) -> bool {
    uid == geteuid().as_raw()
}

/// Whether the process at the other end belongs to the same user. The
/// directory keeps everyone else out already; this also covers a directory
/// that was exchanged. Only Linux tells it through `rustix`.
pub(super) fn is_own_user(stream: &UnixStream) -> bool {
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

fn process_exists(pid: u32) -> bool {
    let pid = i32::try_from(pid).ok().and_then(Pid::from_raw);
    pid.is_some_and(|pid| rustix::process::test_kill_process(pid) != Err(Errno::SRCH))
}

/// A socket that programs started by this one do not inherit.
fn new_socket() -> Result<OwnedFd, Errno> {
    #[cfg(not(target_vendor = "apple"))]
    {
        let flags = rustix::net::SocketFlags::CLOEXEC;
        rustix::net::socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)
    }
    #[cfg(target_vendor = "apple")]
    {
        let socket = rustix::net::socket(AddressFamily::UNIX, SocketType::STREAM, None)?;
        rustix::io::fcntl_setfd(&socket, rustix::io::FdFlags::CLOEXEC)?;
        Ok(socket)
    }
}

#[allow(clippy::unnecessary_cast, reason = "the types differ between systems")]
fn identity(stat: &Stat) -> FileId {
    (stat.st_dev as u64, stat.st_ino as u64)
}
