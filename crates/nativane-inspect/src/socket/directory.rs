//! The directory with the sockets, and who may use it.
//!
//! Whoever can connect controls the application, so the directory must belong
//! to the user and be closed to everyone else. It is opened once, without
//! following a symbolic link, and checked through the open handle. Its parent
//! is checked too, so that nobody else can put another directory in its place
//! between the check and the use.

use std::io::{Error as IoError, ErrorKind};
use std::os::fd::OwnedFd;
#[cfg(feature = "application")]
use std::os::unix::net::UnixListener;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rustix::fs::{AtFlags, CWD, Dir, FileType, FlockOperation, Mode, OFlags, Stat};
use rustix::io::Errno;
use rustix::net::{AddressFamily, SocketAddrUnix, SocketType};
use rustix::process::{Pid, geteuid};

use super::is_same_user;

/// How long an application waits for another process that tidies up. It takes
/// a moment, unless that process was stopped in the middle of it.
#[cfg(feature = "application")]
const LOCK_TIMEOUT: Duration = Duration::from_secs(2);

/// The directory with the sockets of the user's applications: one that has
/// passed all checks.
pub struct Directory {
    path: PathBuf,
    handle: OwnedFd,
}

/// Why the directory cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum DirectoryError {
    /// Its path depends on the working directory.
    #[error(
        "{} is no absolute path; set XDG_RUNTIME_DIR or TMPDIR to one",
        .0.display()
    )]
    Relative(PathBuf),
    /// It is a symbolic link or a file.
    #[error("{} is a symbolic link or no directory; remove it", .0.display())]
    NoDirectory(PathBuf),
    /// It belongs to another user.
    #[error("{} belongs to user {owner}, not to you", path.display())]
    ForeignOwner {
        /// The directory.
        path: PathBuf,
        /// Its owner.
        owner: u32,
    },
    /// Others can get into it.
    #[error(
        "other users have access to {} (mode {mode:o}); it must have mode 700",
        path.display()
    )]
    Accessible {
        /// The directory.
        path: PathBuf,
        /// Its permissions.
        mode: u32,
    },
    /// Others could replace it.
    #[error("other users can replace directories in {}", .0.display())]
    UnsafeParent(PathBuf),
    /// Another process answers at the socket of this one.
    #[error("{} is in use already", .0.display())]
    InUse(PathBuf),
    /// The operating system refused something.
    #[error("{}", path.display())]
    Io {
        /// The file or directory.
        path: PathBuf,
        /// What the system said.
        source: IoError,
    },
}

impl DirectoryError {
    fn io(path: &Path, error: impl Into<IoError>) -> DirectoryError {
        DirectoryError::Io {
            path: path.into(),
            source: error.into(),
        }
    }
}

impl Directory {
    /// Where the directory is: `$XDG_RUNTIME_DIR/nativane`, or `nativane-<user id>`
    /// in the system's temporary directory if that variable is not set to an
    /// absolute path. If `TMPDIR` is not absolute either, the result is not,
    /// and [`open`](Self::open) refuses it.
    pub fn default_path() -> PathBuf {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        match runtime.filter(|path| path.is_absolute()) {
            Some(path) => path.join("nativane"),
            None => std::env::temp_dir().join(format!("nativane-{}", geteuid().as_raw())),
        }
    }

    /// Opens and checks the directory. `None` if it does not exist.
    pub fn open(path: &Path) -> Result<Option<Directory>, DirectoryError> {
        if !path.is_absolute() {
            return Err(DirectoryError::Relative(path.into()));
        }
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
                owner: stat.st_uid,
            });
        }
        let mode = Mode::from_raw_mode(stat.st_mode);
        if mode.intersects(Mode::RWXG | Mode::RWXO) {
            let mode = mode & (Mode::RWXU | Mode::RWXG | Mode::RWXO);
            #[allow(clippy::useless_conversion, reason = "16 bits on some systems")]
            return Err(DirectoryError::Accessible {
                path: path.into(),
                mode: mode.as_raw_mode().into(),
            });
        }
        Ok(Some(Directory {
            path: path.into(),
            handle,
        }))
    }

    /// The path of the socket for a process.
    pub(crate) fn socket(&self, pid: u32) -> PathBuf {
        self.path.join(format!("{pid}.sock"))
    }

    /// The processes that have a socket.
    pub(crate) fn processes(&self) -> Result<Vec<u32>, DirectoryError> {
        let error = |error: Errno| DirectoryError::io(&self.path, error);
        let mut processes = Vec::new();
        for entry in Dir::read_from(&self.handle).map_err(error)? {
            let name = entry.map_err(error)?.file_name().to_owned();
            let name = name.to_string_lossy();
            let pid = name.strip_suffix(".sock").and_then(|pid| pid.parse().ok());
            // Nothing that is named differently, such as 007, is ours.
            let pid = pid.filter(|pid| self.socket(*pid) == self.path.join(&*name));
            if let Some(pid) = pid
                && self.stat(pid).is_ok()
            {
                processes.push(pid);
            }
        }
        processes.sort_unstable();
        Ok(processes)
    }

    /// What identifies the socket file of a process.
    fn stat(&self, pid: u32) -> Result<Stat, Errno> {
        let name = format!("{pid}.sock");
        let stat = rustix::fs::statat(&self.handle, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if FileType::from_raw_mode(stat.st_mode) == FileType::Socket {
            Ok(stat)
        } else {
            Err(Errno::NOTSOCK)
        }
    }

    fn unlink(&self, pid: u32) -> Result<(), Errno> {
        rustix::fs::unlinkat(&self.handle, format!("{pid}.sock"), AtFlags::empty())
    }

    /// Connects to the socket of a process, without waiting: an application
    /// that does not even accept connections gives `WouldBlock`.
    pub(crate) fn connect(&self, pid: u32) -> Result<UnixStream, IoError> {
        let stream = UnixStream::from(new_socket()?);
        stream.set_nonblocking(true)?;
        rustix::net::connect(&stream, &SocketAddrUnix::new(self.socket(pid))?)?;
        stream.set_nonblocking(false)?;
        Ok(stream)
    }

    /// Whether nobody listens at a socket any more. While this process has the
    /// lock, no other is between creating its socket and listening.
    fn is_dead(&self, pid: u32) -> bool {
        let refuses = |error: IoError| error.kind() == ErrorKind::ConnectionRefused;
        self.connect(pid).is_err_and(refuses)
    }

    /// Removes the sockets that dead processes have left, unless another
    /// process is about to change the directory. Returns the others.
    pub(crate) fn tidy(&self) -> Result<Vec<u32>, DirectoryError> {
        let lock = self.lock(Duration::ZERO)?;
        self.tidy_locked(lock.is_some())
    }

    fn tidy_locked(&self, is_locked: bool) -> Result<Vec<u32>, DirectoryError> {
        let mut processes = self.processes()?;
        // Some systems also refuse a connection when many are waiting.
        processes.retain(|&pid| {
            process_exists(pid) || !self.is_dead(pid) || {
                if is_locked {
                    let _ = self.unlink(pid);
                }
                false
            }
        });
        Ok(processes)
    }

    /// Keeps other applications and clients from changing the directory.
    /// `None` if one of them holds the lock for longer than `patience`.
    fn lock(&self, patience: Duration) -> Result<Option<Lock<'_>>, DirectoryError> {
        let deadline = Instant::now() + patience;
        loop {
            match rustix::fs::flock(&self.handle, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => return Ok(Some(Lock(self))),
                Err(Errno::WOULDBLOCK) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(Errno::WOULDBLOCK) => return Ok(None),
                Err(Errno::INTR) => {}
                Err(error) => return Err(DirectoryError::io(&self.path, error)),
            }
        }
    }
}

struct Lock<'a>(&'a Directory);

impl Drop for Lock<'_> {
    fn drop(&mut self) {
        let _ = rustix::fs::flock(&self.0.handle, FlockOperation::Unlock);
    }
}

/// Whether the owner of the parent directory, who can replace what is in it,
/// may be this user.
pub(super) fn is_trusted(owner: u32) -> bool {
    owner == 0 || is_same_user(owner)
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

/// The socket at which this process listens. It is removed at the end.
#[cfg(feature = "application")]
pub(crate) struct Socket {
    directory: Directory,
    /// The process that listens.
    pub(super) pid: u32,
    /// Device and inode, to tell it from one that has taken its place.
    file: (u64, u64),
}

#[cfg(feature = "application")]
impl Socket {
    /// Creates the directory if needed, and listens in it.
    pub fn listen(path: &Path) -> Result<(Socket, UnixListener), DirectoryError> {
        let directory = match Directory::open(path)? {
            Some(directory) => directory,
            None => {
                // Whoever creates it, it is checked afterwards.
                match rustix::fs::mkdir(path, Mode::RWXU) {
                    Ok(()) | Err(Errno::EXIST) => {}
                    Err(error) => return Err(DirectoryError::io(path, error)),
                }
                let missing = || DirectoryError::io(path, ErrorKind::NotFound);
                Directory::open(path)?.ok_or_else(missing)?
            }
        };
        Socket::listen_in(directory, LOCK_TIMEOUT)
    }

    /// Removes the sockets of dead processes, and listens. Waits for the lock
    /// on the directory for as long as `patience`.
    pub(super) fn listen_in(
        directory: Directory,
        patience: Duration,
    ) -> Result<(Socket, UnixListener), DirectoryError> {
        let pid = std::process::id();
        let path = directory.socket(pid);
        let error = |error: Errno| DirectoryError::io(&path, error);
        let Some(lock) = directory.lock(patience)? else {
            return Err(error(Errno::WOULDBLOCK));
        };
        directory.tidy_locked(true)?;
        // Left by an earlier process with the same number.
        if directory.stat(pid).is_ok() {
            if !directory.is_dead(pid) {
                return Err(DirectoryError::InUse(path));
            }
            directory.unlink(pid).map_err(error)?;
        }

        let socket = new_socket().map_err(error)?;
        let address = SocketAddrUnix::new(&path).map_err(error)?;
        rustix::net::bind(&socket, &address).map_err(error)?;
        // Both fail if the path does not lead to the directory that was checked.
        let name = format!("{pid}.sock");
        let mode = Mode::RUSR | Mode::WUSR;
        rustix::fs::chmodat(&directory.handle, name, mode, AtFlags::empty()).map_err(error)?;
        let stat = directory.stat(pid).map_err(error)?;
        // Nobody can connect before this.
        rustix::net::listen(&socket, 16).map_err(error)?;
        drop(lock);
        let file = identity(&stat);
        let socket_file = Socket {
            directory,
            pid,
            file,
        };
        Ok((socket_file, socket.into()))
    }

    pub fn path(&self) -> PathBuf {
        self.directory.socket(self.pid)
    }

    /// Whether this process listens. A fork of it has a copy of this, but
    /// neither the name of the socket nor the thread that listens.
    pub fn is_own(&self) -> bool {
        self.pid == std::process::id()
    }
}

#[cfg(feature = "application")]
impl Drop for Socket {
    fn drop(&mut self) {
        let stat = self.directory.stat(self.pid);
        if self.is_own() && stat.is_ok_and(|stat| identity(&stat) == self.file) {
            let _ = self.directory.unlink(self.pid);
        }
    }
}

#[cfg(feature = "application")]
#[allow(clippy::unnecessary_cast, reason = "the types differ between systems")]
fn identity(stat: &Stat) -> (u64, u64) {
    (stat.st_dev as u64, stat.st_ino as u64)
}
