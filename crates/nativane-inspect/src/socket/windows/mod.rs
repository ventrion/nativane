//! What the transport needs of Windows: its Unix sockets, which the standard
//! library does not have, and directories whose access list lets only the user
//! in: one for the applications that run as administrator, which keeps the other
//! processes of the user out, and one for the rest. ADR 0016 has the reasons.

mod calls;

use std::fmt::Display;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Error, ErrorKind, Read, Result as IoResult, Write};
use std::marker::PhantomData;
#[cfg(feature = "application")]
use std::net::Shutdown;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsSocket, BorrowedSocket};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

use socket2::{Domain, SockAddr, Socket, Type};
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;
use windows_sys::Win32::Security::{
    CONTAINER_INHERIT_ACE, INHERIT_ONLY_ACE, NO_PROPAGATE_INHERIT_ACE, OBJECT_INHERIT_ACE,
};
#[cfg(feature = "application")]
use windows_sys::Win32::Storage::FileSystem::READ_CONTROL;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::SystemServices::{
    IO_REPARSE_TAG_AF_UNIX, SECURITY_MANDATORY_HIGH_RID, SECURITY_MANDATORY_MEDIUM_RID,
    SYSTEM_MANDATORY_LABEL_NO_WRITE_UP,
};

use self::calls::Label;
use super::directory::{DirectoryError, Rights};

/// The variables that say where the directory is, for messages.
pub(super) const VARIABLES: &str = "LOCALAPPDATA";

/// What to do about a directory that others can get into.
pub(super) const CLOSED: &str = "remove it, and the next application makes one for you alone";

/// The system itself and the administrators, who can get at everything anyway,
/// like root elsewhere. What an elevated process creates belongs to the latter.
const TRUSTED: [&str; 2] = ["S-1-5-18", "S-1-5-32-544"];

/// The owner of a file, whoever it is, in the list of the file itself and of a
/// directory for what is created inside.
const OWNERS: [&str; 2] = ["S-1-3-4", "S-1-3-0"];

/// The file in the directory that is locked to change it. A directory itself
/// cannot be locked here.
const LOCK: &str = "lock";

/// The integrity levels of the user's normal processes and of those that run as
/// administrator.
const MEDIUM: u32 = SECURITY_MANDATORY_MEDIUM_RID.unsigned_abs();
const HIGH: u32 = SECURITY_MANDATORY_HIGH_RID.unsigned_abs();

/// By how much the clocks for processes and for files may differ: a second, in
/// units of 100 ns.
const TOLERANCE: u64 = 10_000_000;

/// How long the system may take to connect. It does not need the application for
/// that.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);

/// `%LOCALAPPDATA%\nativane`, or the same place in the user's profile if the
/// variable is not an absolute path.
pub(super) fn default_path() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let local = local.filter(|path| path.is_absolute()).or_else(|| {
        let profile = std::env::home_dir()?;
        Some(profile.join("AppData").join("Local"))
    });
    local.unwrap_or_default().join("nativane")
}

/// The rights of this process. An error if it can take no part: one with a low
/// level, such as a program in a sandbox, must not get at the applications of the
/// user, and could not keep others in a sandbox out of its own. One between
/// "medium" and "high" may do more than normal processes, but could not keep them
/// out either.
pub(super) fn rights() -> Result<Rights, DirectoryError> {
    match calls::level().map_err(DirectoryError::UnknownRights)? {
        MEDIUM => Ok(Rights::Normal),
        HIGH.. => Ok(Rights::Elevated),
        level => Err(DirectoryError::IntegrityLevel(level)),
    }
}

/// The security descriptor of a new directory, in its written form: the list lets
/// in only the user and those who are trusted, and the label of one for elevated
/// applications keeps lower processes from writing. Whatever is created inside
/// takes both over, in the same moment.
#[cfg(feature = "application")]
fn closed(user: &str, rights: Rights) -> String {
    let [system, administrators] = TRUSTED;
    let entries = [user, system, administrators].map(|who| format!("(A;OICI;FA;;;{who})"));
    let label = match rights {
        Rights::Normal => "",
        Rights::Elevated => "S:(ML;OICI;NW;;;HI)",
    };
    format!("O:{user}D:P{}{label}", entries.concat())
}

/// What lets others at a file or directory.
enum Gap {
    /// It belongs to somebody else.
    Owner(String),
    /// Somebody else is allowed something.
    Allowed(String),
    /// Processes with fewer rights than it is meant for can write to it.
    Label,
}

/// What is wrong with a file or directory for the sockets of applications with
/// these rights.
fn gap(file: &File, rights: Rights) -> IoResult<Option<Gap>> {
    let user = calls::user()?;
    let access = calls::access(file)?;
    let is_trusted = |who: &str| who == user || TRUSTED.contains(&who);
    if !is_trusted(&access.owner) {
        return Ok(Some(Gap::Owner(access.owner)));
    }
    let is_foreign = |who: &String| !is_trusted(who) && !OWNERS.contains(&who.as_str());
    if let Some(other) = access.allowed.into_iter().find(is_foreign) {
        return Ok(Some(Gap::Allowed(other)));
    }
    let is_directory = file.metadata()?.is_dir();
    let is_protected = is_protected(&access.labels, rights, is_directory);
    Ok((!is_protected).then_some(Gap::Label))
}

/// Whether labels keep out all processes with fewer rights. That of a directory
/// has to pass on to everything inside.
fn is_protected(labels: &[Label], rights: Rights, is_directory: bool) -> bool {
    let keeps_out = |label: &Label, level| {
        label.level >= level && label.policy & SYSTEM_MANDATORY_LABEL_NO_WRITE_UP != 0
    };
    match (rights, labels) {
        // Without one it is as if there were one for "medium".
        (Rights::Normal, labels) => labels.iter().all(|label| keeps_out(label, MEDIUM)),
        // Several are nothing that an application makes.
        (Rights::Elevated, [label]) => {
            let passes_on = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
            let limits = INHERIT_ONLY_ACE | NO_PROPAGATE_INHERIT_ACE;
            let (relevant, expected) = match is_directory {
                true => (passes_on | limits, passes_on),
                false => (INHERIT_ONLY_ACE, 0),
            };
            keeps_out(label, HIGH) && label.flags & relevant == expected
        }
        (Rights::Elevated, _) => false,
    }
}

/// A directory that has passed all checks. While it is open, nobody can rename,
/// delete or replace it, or a directory that it is in. So what was checked is
/// what the path leads to.
pub(super) struct Place {
    path: PathBuf,
    /// The same without a link on the way, which somebody could change.
    real: PathBuf,
    /// Whose sockets are in it.
    #[cfg(feature = "application")]
    rights: Rights,
    _handle: File,
}

/// The volume and the number of a file, to tell a socket from one that has taken
/// its place.
pub(super) type FileId = (u64, u64);

impl Place {
    /// Opens one for the sockets of applications with these rights. `None` if it
    /// does not exist.
    pub fn open(path: &Path, rights: Rights) -> Result<Option<Place>, DirectoryError> {
        let error = |error: Error| DirectoryError::io(path, error);
        // Not to be deleted, which is also what renaming it needs.
        let opened = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path);
        let handle = match opened {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            handle => handle.map_err(error)?,
        };
        let is_directory = handle.metadata().map_err(error)?.is_dir();
        if !is_directory || calls::reparse_tag(&handle).map_err(error)?.is_some() {
            return Err(DirectoryError::NoDirectory(path.into()));
        }
        if let Some(gap) = gap(&handle, rights).map_err(error)? {
            let path = path.into();
            return Err(match gap {
                Gap::Owner(owner) => DirectoryError::ForeignOwner { path, owner },
                Gap::Allowed(access) => DirectoryError::Accessible { path, access },
                Gap::Label => DirectoryError::Unprotected(path),
            });
        }
        let real = calls::final_path(&handle).and_then(|path| local(&path));
        Ok(Some(Place {
            path: path.into(),
            real: real.map_err(error)?,
            #[cfg(feature = "application")]
            rights,
            _handle: handle,
        }))
    }

    /// Creates the directory, for this user only, and for processes with these
    /// rights. Its list takes nothing over from the one that it is in. It is
    /// closed from the first moment, so nobody has it open who could not open it
    /// later.
    #[cfg(feature = "application")]
    pub fn create(path: &Path, rights: Rights) -> IoResult<()> {
        calls::create_directory(path, &closed(&calls::user()?, rights))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The names of all that is in it.
    pub fn names(&self) -> IoResult<Vec<String>> {
        let entries = std::fs::read_dir(&self.real)?;
        let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
        names.collect()
    }

    /// What identifies a socket file. An error if it is something else.
    pub fn socket(&self, name: impl Display) -> IoResult<FileId> {
        let file = open_itself(&self.at(name), FILE_READ_ATTRIBUTES)?;
        match calls::reparse_tag(&file)? {
            Some(IO_REPARSE_TAG_AF_UNIX) => calls::identity(&file),
            _ => Err(Error::new(ErrorKind::InvalidInput, "it is no socket")),
        }
    }

    /// Whether the process that has made a socket is gone. Windows soon gives its
    /// number to another one, which has then started after the socket was made.
    pub fn is_left(&self, name: impl Display, pid: u32) -> bool {
        if !calls::process_exists(pid) {
            return true;
        }
        let file = open_itself(&self.at(name), FILE_READ_ATTRIBUTES);
        // Not when it was created: a file soon after one of the same name takes
        // that time over from it.
        let made = file.and_then(|file| Ok(file.metadata()?.last_write_time()));
        match (calls::process_started(pid), made) {
            (Ok(started), Ok(made)) => started > made.saturating_add(TOLERANCE),
            _ => false,
        }
    }

    pub fn remove(&self, name: impl Display) -> IoResult<()> {
        std::fs::remove_file(self.at(name))
    }

    fn at(&self, name: impl Display) -> PathBuf {
        self.real.join(name.to_string())
    }

    /// Connects to a socket, without waiting for the application.
    pub fn connect(&self, name: impl Display) -> IoResult<UnixStream> {
        UnixStream::connect(self.at(name))
    }

    /// Creates a socket that does not listen yet, so nobody can connect to it.
    ///
    /// Whoever connects needs the right to write to its file. Nobody asks whether
    /// he may go through the directory: Windows lets everybody. The file takes the
    /// list and the label of the directory over when it is created. To set them
    /// afterwards would be too late: whoever has opened the file in between keeps
    /// what he was allowed then, also to change both again. So they are only
    /// checked here, in case this file system does otherwise.
    #[cfg(feature = "application")]
    fn bind(&self, name: impl Display) -> IoResult<Socket> {
        let path = self.at(name);
        let socket = new_socket()?;
        socket.bind(&SockAddr::unix(&path)?)?;
        let found = open_itself(&path, READ_CONTROL | FILE_READ_ATTRIBUTES)
            .and_then(|file| gap(&file, self.rights));
        let error = match found {
            Ok(None) => return Ok(socket),
            Ok(Some(_)) => Error::new(
                ErrorKind::Unsupported,
                "a new file is not as closed as its directory",
            ),
            Err(error) => error,
        };
        let _ = std::fs::remove_file(path);
        Err(error)
    }

    /// Creates a socket for this user only, and listens at it.
    #[cfg(feature = "application")]
    pub fn listen(&self, name: impl Display + Copy) -> IoResult<(UnixListener, FileId)> {
        let socket = self.bind(name)?;
        let file = self.socket(name)?;
        // Nobody can connect before this.
        socket.listen(16)?;
        Ok((UnixListener(socket), file))
    }

    /// Two connected sockets, for this process. Windows cannot make them
    /// without a name.
    #[cfg(feature = "application")]
    pub fn pair(&self) -> IoResult<(UnixStream, UnixStream)> {
        let name = format!("{}.pair", std::process::id());
        // Left by a process that has ended in the middle of this.
        let _ = self.remove(&name);
        let socket = self.bind(&name)?;
        pair(UnixListener(socket), &self.at(name))
    }

    /// Keeps other applications and clients from changing the directory, until
    /// the result is dropped. `None` if one of them does so. The file is as closed
    /// as the sockets from its creation on.
    pub fn try_lock(&self) -> IoResult<Option<Lock<'_>>> {
        let opened = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.at(LOCK));
        let in_use = Some(ERROR_SHARING_VIOLATION.cast_signed());
        let file = match opened {
            // Somebody has opened it for himself alone, which is a lock too.
            Err(error) if error.raw_os_error() == in_use => return Ok(None),
            file => file?,
        };
        match file.try_lock() {
            Ok(()) => Ok(Some(Lock(file, PhantomData))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }
}

/// It borrows the directory, which keeps the file where it is.
pub(super) struct Lock<'a>(File, PhantomData<&'a Place>);

impl Drop for Lock<'_> {
    fn drop(&mut self) {
        // Closing the file does it too, but the system may take its time.
        let _ = self.0.unlock();
    }
}

/// The path as a socket takes it, if it is on this computer: `C:\...` for
/// `\\?\C:\...`.
fn local(path: &Path) -> IoResult<PathBuf> {
    let mut parts = path.components();
    match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(letter) => {
                let disk = format!("{}:", char::from(letter));
                Ok(Path::new(&disk).join(parts.as_path()))
            }
            _ => Err(Error::new(
                ErrorKind::Unsupported,
                "it is not on a disk of this computer",
            )),
        },
        _ => Err(ErrorKind::InvalidFilename.into()),
    }
}

/// A Unix socket that is connected, as in `std::os::unix::net`.
pub(crate) struct UnixStream(Socket);

/// A Unix socket that listens, as in `std::os::unix::net`.
#[cfg(any(test, feature = "application"))]
pub(crate) struct UnixListener(Socket);

/// A socket that programs started by this one do not inherit.
fn new_socket() -> IoResult<Socket> {
    Socket::new(Domain::UNIX, Type::STREAM, None)
}

/// Connects a socket to this one, which does not listen yet, and removes its
/// file.
#[cfg(any(test, feature = "application"))]
fn pair(listener: UnixListener, path: &Path) -> IoResult<(UnixStream, UnixStream)> {
    let listening = listener.0.listen(1);
    let connected = listening
        .and_then(|()| UnixStream::connect(path))
        .and_then(|one| Ok((one, listener.accept()?.0)));
    let removed = std::fs::remove_file(path);
    let pair = connected?;
    removed.map(|()| pair)
}

/// Opens a file, or a directory, and not what it leads to if it is a link.
fn open_itself(path: &Path, rights: u32) -> IoResult<File> {
    OpenOptions::new()
        .access_mode(rights)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
}

impl UnixStream {
    pub fn connect(path: impl AsRef<Path>) -> IoResult<UnixStream> {
        let socket = new_socket()?;
        socket.connect_timeout(&SockAddr::unix(path)?, CONNECT_TIMEOUT)?;
        Ok(UnixStream(socket))
    }

    #[cfg(test)]
    pub fn pair() -> IoResult<(UnixStream, UnixStream)> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("pair");
        let socket = new_socket()?;
        socket.bind(&SockAddr::unix(&path)?)?;
        pair(UnixListener(socket), &path)
    }

    #[cfg(feature = "application")]
    pub fn set_nonblocking(&self, is_nonblocking: bool) -> IoResult<()> {
        self.0.set_nonblocking(is_nonblocking)
    }

    #[cfg(feature = "application")]
    pub fn shutdown(&self, how: Shutdown) -> IoResult<()> {
        self.0.shutdown(how)
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> IoResult<()> {
        self.0.set_read_timeout(timeout.map(whole))
    }

    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> IoResult<()> {
        self.0.set_write_timeout(timeout.map(whole))
    }
}

/// The system counts whole milliseconds, and takes 0 for no limit.
fn whole(timeout: Duration) -> Duration {
    timeout.max(Duration::from_millis(1))
}

#[cfg(any(test, feature = "application"))]
impl UnixListener {
    #[cfg(test)]
    pub fn bind(path: impl AsRef<Path>) -> IoResult<UnixListener> {
        let socket = new_socket()?;
        socket.bind(&SockAddr::unix(path)?)?;
        socket.listen(128)?;
        Ok(UnixListener(socket))
    }

    pub fn accept(&self) -> IoResult<(UnixStream, SockAddr)> {
        let (socket, address) = self.0.accept()?;
        Ok((UnixStream(socket), address))
    }

    #[cfg(feature = "application")]
    pub fn set_nonblocking(&self, is_nonblocking: bool) -> IoResult<()> {
        self.0.set_nonblocking(is_nonblocking)
    }
}

impl Read for &UnixStream {
    fn read(&mut self, buffer: &mut [u8]) -> IoResult<usize> {
        (&self.0).read(buffer)
    }
}

impl Read for UnixStream {
    fn read(&mut self, buffer: &mut [u8]) -> IoResult<usize> {
        (&*self).read(buffer)
    }
}

impl Write for &UnixStream {
    fn write(&mut self, bytes: &[u8]) -> IoResult<usize> {
        (&self.0).write(bytes)
    }

    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

impl Write for UnixStream {
    fn write(&mut self, bytes: &[u8]) -> IoResult<usize> {
        (&*self).write(bytes)
    }

    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

impl AsSocket for UnixStream {
    fn as_socket(&self) -> BorrowedSocket<'_> {
        self.0.as_socket()
    }
}

#[cfg(any(test, feature = "application"))]
impl AsSocket for UnixListener {
    fn as_socket(&self) -> BorrowedSocket<'_> {
        self.0.as_socket()
    }
}

/// Sends what fits, as `write` does.
pub(super) fn send(stream: &UnixStream, bytes: &[u8]) -> IoResult<usize> {
    (&stream.0).write(bytes)
}

/// Whether the process at the other end belongs to the same user. The file of the
/// socket has kept everyone else out, and cannot have been exchanged, so nobody
/// is asked.
pub(super) fn is_own_user(_: &UnixStream) -> bool {
    true
}

#[cfg(all(test, feature = "application"))]
mod tests;
