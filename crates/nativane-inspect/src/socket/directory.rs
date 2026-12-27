//! The directory with the sockets, and who may use it.
//!
//! Whoever can connect controls the application, so the directory must belong
//! to the user and be closed to everyone else. How that is checked depends on
//! the system; what is done in the directory does not.

use std::io::{Error as IoError, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::system::{self, Lock, Place, UnixStream};
#[cfg(feature = "application")]
use super::system::{FileId, UnixListener};

/// How long an application waits for another process that tidies up. It takes
/// a moment, unless that process was stopped in the middle of it.
#[cfg(feature = "application")]
const LOCK_TIMEOUT: Duration = Duration::from_secs(2);

/// What an application may do in the name of the user. Those that may do more have
/// a directory of their own, which the others cannot change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rights {
    /// What the user can do.
    Normal,
    /// What an administrator can do. Only Windows has processes with different
    /// rights for the same user.
    #[cfg(windows)]
    Elevated,
}

impl Rights {
    /// Beginning with the most.
    const ALL: &[Rights] = &[
        #[cfg(windows)]
        Rights::Elevated,
        Rights::Normal,
    ];

    /// The directory for applications with these rights, if `path` is that of the
    /// normal ones.
    pub(super) fn directory(self, path: &Path) -> PathBuf {
        match self {
            Rights::Normal => path.into(),
            #[cfg(windows)]
            Rights::Elevated => {
                let mut name = path.file_name().unwrap_or_default().to_owned();
                name.push("-elevated");
                path.with_file_name(name)
            }
        }
    }
}

/// A directory with the sockets of the user's applications: one that has passed
/// all checks.
pub struct Directory {
    pub(super) place: Place,
    /// Whether it is for applications with more rights than this process has. It
    /// can then only see which are there.
    is_above: bool,
}

/// Why the directory cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum DirectoryError {
    /// Its path depends on the working directory.
    #[error(
        "{} is no absolute path; set {} to one",
        .0.display(),
        system::VARIABLES
    )]
    Relative(PathBuf),
    /// It is a link or a file.
    #[error("{} is a symbolic link or no directory; remove it", .0.display())]
    NoDirectory(PathBuf),
    /// It belongs to another user.
    #[error("{} belongs to user {owner}, not to you", path.display())]
    ForeignOwner {
        /// The directory.
        path: PathBuf,
        /// Its owner: the number of the user, or on Windows the identifier,
        /// such as `S-1-5-18`.
        owner: String,
    },
    /// Others can get into it.
    #[error(
        "other users have access to {} ({access}); {}",
        path.display(),
        system::CLOSED
    )]
    Accessible {
        /// The directory.
        path: PathBuf,
        /// What shows it: the permissions, or on Windows somebody who is
        /// allowed something.
        access: String,
    },
    /// The user's processes with fewer rights, on Windows, can get into it. If one
    /// of them has made it, a new label does not help: it may still have it open.
    #[error(
        "processes with fewer rights can write to {}; remove it, and the next application \
         makes one that is closed to them",
        .0.display()
    )]
    Unprotected(PathBuf),
    /// This process cannot be protected from others, or others from it: on
    /// Windows, one with this integrity level.
    #[error(
        "a process with the integrity level {0:#x} can neither inspect applications nor be \
         inspected: that takes medium (0x2000), or high (0x3000) for an administrator"
    )]
    IntegrityLevel(u32),
    /// The operating system does not say which rights this process has.
    #[error("cannot tell the rights of this process")]
    UnknownRights(#[source] IoError),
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
    pub(super) fn io(path: &Path, error: impl Into<IoError>) -> DirectoryError {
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
    ///
    /// On Windows it is `%LOCALAPPDATA%\nativane`, or the same place in the
    /// user's profile if that variable is not set to an absolute path.
    /// Applications that run as administrator use `nativane-elevated` next to it;
    /// clients find them from this path too.
    pub fn default_path() -> PathBuf {
        system::default_path()
    }

    /// Opens and checks the directory. `None` if it does not exist.
    pub fn open(path: &Path) -> Result<Option<Directory>, DirectoryError> {
        Directory::open_for(path, Rights::Normal, system::rights()?)
    }

    /// Opens the directory for the applications with these rights, for a process
    /// that has `own` ones.
    fn open_for(
        path: &Path,
        rights: Rights,
        own: Rights,
    ) -> Result<Option<Directory>, DirectoryError> {
        if !path.is_absolute() {
            return Err(DirectoryError::Relative(path.into()));
        }
        let place = Place::open(&rights.directory(path), rights)?;
        Ok(place.map(|place| Directory {
            place,
            is_above: rights > own,
        }))
    }

    /// Opens all directories in which a client looks, beginning with that of the
    /// applications with the most rights. `path` is that of the normal ones.
    pub(super) fn open_all(path: &Path) -> Result<Vec<Directory>, DirectoryError> {
        let own = system::rights()?;
        let mut directories = Vec::new();
        for &rights in Rights::ALL {
            match Directory::open_for(path, rights, own) {
                Ok(directory) => directories.extend(directory),
                // No application is in there either, as it would refuse it too.
                // This process does not need it, so its own may still be used.
                Err(_) if rights > own => {}
                Err(error) => return Err(error),
            }
        }
        Ok(directories)
    }

    /// Creates the directory for the applications with the rights of this process
    /// if needed, and opens it.
    #[cfg(feature = "application")]
    pub(super) fn own(path: &Path) -> Result<Directory, DirectoryError> {
        let own = system::rights()?;
        if let Some(directory) = Directory::open_for(path, own, own)? {
            return Ok(directory);
        }
        let place = own.directory(path);
        match Place::create(&place, own) {
            // Whoever has created it, it is checked now.
            Err(error) if error.kind() != ErrorKind::AlreadyExists => {
                return Err(DirectoryError::io(&place, error));
            }
            _ => {}
        }
        let missing = || DirectoryError::io(&place, ErrorKind::NotFound);
        Directory::open_for(path, own, own)?.ok_or_else(missing)
    }

    /// The path of the socket for a process.
    #[cfg(feature = "application")]
    pub(crate) fn socket(&self, pid: u32) -> PathBuf {
        self.place.path().join(Name(pid).to_string())
    }

    /// The processes that have a socket.
    pub(crate) fn processes(&self) -> Result<Vec<u32>, DirectoryError> {
        let names = self.place.names();
        let names = names.map_err(|error| DirectoryError::io(self.place.path(), error))?;
        let mut processes = Vec::new();
        for name in names {
            let pid = name.strip_suffix(".sock").and_then(|pid| pid.parse().ok());
            // Nothing that is named differently, such as 007, is ours.
            if let Some(pid) = pid.filter(|pid| Name(*pid).to_string() == name)
                && self.place.socket(Name(pid)).is_ok()
            {
                processes.push(pid);
            }
        }
        processes.sort_unstable();
        Ok(processes)
    }

    /// Connects to the socket of a process, without waiting for it.
    pub(crate) fn connect(&self, pid: u32) -> Result<UnixStream, IoError> {
        self.place.connect(Name(pid))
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
        if self.is_above {
            // This process may neither remove a socket nor ask who listens.
            let mut processes = self.processes()?;
            processes.retain(|&pid| !self.place.is_left(Name(pid), pid));
            return Ok(processes);
        }
        let lock = self.lock(Duration::ZERO)?;
        self.tidy_locked(lock.is_some())
    }

    fn tidy_locked(&self, is_locked: bool) -> Result<Vec<u32>, DirectoryError> {
        let mut processes = self.processes()?;
        // Some systems also refuse a connection when many are waiting.
        processes.retain(|&pid| {
            !self.place.is_left(Name(pid), pid) || !self.is_dead(pid) || {
                if is_locked {
                    let _ = self.place.remove(Name(pid));
                }
                false
            }
        });
        Ok(processes)
    }

    /// Keeps other applications and clients from changing the directory.
    /// `None` if one of them holds the lock for longer than `patience`.
    pub(super) fn lock(&self, patience: Duration) -> Result<Option<Lock<'_>>, DirectoryError> {
        let deadline = Instant::now() + patience;
        loop {
            let lock = self.place.try_lock();
            let lock = lock.map_err(|error| DirectoryError::io(self.place.path(), error))?;
            if lock.is_some() || Instant::now() >= deadline {
                return Ok(lock);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// The name of the socket of a process.
#[derive(Clone, Copy)]
struct Name(u32);

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.sock", self.0)
    }
}

/// The socket at which this process listens. It is removed at the end.
#[cfg(feature = "application")]
pub(crate) struct Socket {
    directory: Directory,
    /// The process that listens.
    pub(super) pid: u32,
    /// To tell it from one that has taken its place.
    file: FileId,
}

#[cfg(feature = "application")]
impl Socket {
    /// Creates the directory if needed, and listens in it: the one for the rights
    /// of this process, if `path` is that of the normal ones.
    pub fn listen(path: &Path) -> Result<(Socket, UnixListener), DirectoryError> {
        Socket::listen_in(Directory::own(path)?, LOCK_TIMEOUT)
    }

    /// Removes the sockets of dead processes, and listens. Waits for the lock
    /// on the directory for as long as `patience`.
    pub(super) fn listen_in(
        directory: Directory,
        patience: Duration,
    ) -> Result<(Socket, UnixListener), DirectoryError> {
        let pid = std::process::id();
        let path = directory.socket(pid);
        let error = |error: IoError| DirectoryError::io(&path, error);
        let Some(lock) = directory.lock(patience)? else {
            return Err(error(ErrorKind::WouldBlock.into()));
        };
        directory.tidy_locked(true)?;
        // Left by an earlier process with the same number.
        if directory.place.socket(Name(pid)).is_ok() {
            if !directory.is_dead(pid) {
                return Err(DirectoryError::InUse(path));
            }
            directory.place.remove(Name(pid)).map_err(error)?;
        }

        let (listener, file) = directory.place.listen(Name(pid)).map_err(error)?;
        drop(lock);
        let socket = Socket {
            directory,
            pid,
            file,
        };
        Ok((socket, listener))
    }

    /// Two connected sockets, for this process.
    pub fn pair(&self) -> Result<(UnixStream, UnixStream), IoError> {
        self.directory.place.pair()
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
        let place = &self.directory.place;
        let found = place.socket(Name(self.pid));
        if self.is_own() && found.is_ok_and(|file| file == self.file) {
            let _ = place.remove(Name(self.pid));
        }
    }
}
