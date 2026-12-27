//! What the transport asks of Windows that no safe crate offers: who a process
//! runs as and since when, who may use a file, and what a path leads to. Nothing here decides
//! anything, and nothing else in this crate is unsafe.
#![allow(unsafe_code)]

use std::ffi::{OsString, c_void};
use std::fs::File;
use std::io::{Error, ErrorKind, Result};
#[cfg(feature = "application")]
use std::os::windows::ffi::OsStrExt;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
#[cfg(feature = "application")]
use std::path::Path;
use std::path::PathBuf;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, FILETIME, GetLastError, HANDLE, LocalFree, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetSecurityInfo, SE_FILE_OBJECT,
};
#[cfg(feature = "application")]
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
#[cfg(feature = "application")]
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, GetAce, GetSidSubAuthority,
    GetSidSubAuthorityCount, GetTokenInformation, LABEL_SECURITY_INFORMATION,
    OWNER_SECURITY_INFORMATION, PSID, SYSTEM_MANDATORY_LABEL_ACE, TOKEN_INFORMATION_CLASS,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER, TokenIntegrityLevel, TokenUser,
};
#[cfg(feature = "application")]
use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_TAG_INFO, FileAttributeTagInfo,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
};
use windows_sys::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE, SYSTEM_MANDATORY_LABEL_ACE_TYPE,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

/// Memory that a function of Windows has allocated.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: Every pointer that gets in here is documented to be freed
        // with `LocalFree`, by its only owner. Null is allowed.
        unsafe { LocalFree(self.0) };
    }
}

/// Turns the result of a function that says 0 when it has failed into its
/// error.
fn check(result: i32) -> Result<()> {
    match result {
        0 => Err(Error::last_os_error()),
        _ => Ok(()),
    }
}

/// A text as Windows takes it, with a zero at the end.
#[cfg(feature = "application")]
fn wide(text: &std::ffi::OsStr) -> Result<Vec<u16>> {
    let mut wide: Vec<u16> = text.encode_wide().collect();
    if wide.contains(&0) {
        return Err(ErrorKind::InvalidInput.into());
    }
    wide.push(0);
    Ok(wide)
}

/// The written form of the identifier of a user or group, such as `S-1-5-18`.
///
/// # Safety
///
/// `sid` points to a valid SID.
unsafe fn written(sid: PSID) -> Result<String> {
    let mut text = null_mut();
    // SAFETY: The caller vouches for `sid`, and `text` is a place for a pointer.
    check(unsafe { ConvertSidToStringSidW(sid, &mut text) })?;
    let _freed = Local(text.cast());
    let mut length = 0;
    // SAFETY: After a success `text` ends with a zero, which this stops at.
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: So many characters are there, as was just counted, and they live
    // until `_freed` is dropped.
    let text = unsafe { std::slice::from_raw_parts(text, length) };
    Ok(String::from_utf16_lossy(text))
}

/// What the system says about the user of this process, aligned for the
/// structures that it fills in.
fn token_information(class: TOKEN_INFORMATION_CLASS) -> Result<Vec<u64>> {
    let mut token: HANDLE = null_mut();
    // SAFETY: The handle of the own process is always valid, and `token` is a
    // place for a handle.
    check(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) })?;
    // SAFETY: The call has succeeded, so this is an open handle, and nobody
    // else has it.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    // No SID has more than 68 bytes, so this is enough for one and its header.
    let mut information = vec![0_u64; 32];
    let size = u32::try_from(size_of_val(&*information)).map_err(|_| ErrorKind::OutOfMemory)?;
    let mut length = 0;
    // SAFETY: The buffer has `size` bytes that can be written.
    check(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            class,
            information.as_mut_ptr().cast(),
            size,
            &mut length,
        )
    })?;
    Ok(information)
}

/// The user of this process.
pub fn user() -> Result<String> {
    let information = token_information(TokenUser)?;
    // SAFETY: For this class the system has put a TOKEN_USER there, for which
    // the buffer is aligned. Its SID is in the same buffer, which is still alive.
    unsafe { written((*information.as_ptr().cast::<TOKEN_USER>()).User.Sid) }
}

/// The integrity level of this process, such as 0x2000 for "medium".
pub fn level() -> Result<u32> {
    let information = token_information(TokenIntegrityLevel)?;
    // SAFETY: For this class the system has put a TOKEN_MANDATORY_LABEL there,
    // for which the buffer is aligned. Its SID is in the same buffer, valid, and
    // that of a level.
    Ok(unsafe {
        let label = information.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        level_of((*label).Label.Sid)
    })
}

/// The integrity level that a SID stands for.
///
/// # Safety
///
/// `sid` points to a valid SID with at least one part, the last of which is the
/// level.
unsafe fn level_of(sid: PSID) -> u32 {
    // SAFETY: The caller vouches for `sid`, and the index is that of its last
    // part.
    unsafe {
        let parts = u32::from(*GetSidSubAuthorityCount(sid));
        *GetSidSubAuthority(sid, parts.saturating_sub(1))
    }
}

/// Who may use a file or directory.
pub struct Access {
    pub owner: String,
    /// Everyone who is allowed anything, also if it is only for what will be
    /// created inside.
    pub allowed: Vec<String>,
    /// Which processes are kept out whoever they belong to, also if it is only
    /// for what will be created inside. Without any it is as if "medium" kept
    /// lower ones from writing.
    pub labels: Vec<Label>,
}

/// An integrity level of a file or directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    pub level: u32,
    /// What lower processes may not do: `SYSTEM_MANDATORY_LABEL_NO_WRITE_UP` and
    /// the like.
    pub policy: u32,
    /// What it is for: `OBJECT_INHERIT_ACE` and the like.
    pub flags: u32,
}

/// Needs a handle with the right `READ_CONTROL`.
pub fn access(file: &File) -> Result<Access> {
    let mut owner = null_mut();
    let mut list: *mut ACL = null_mut();
    let mut labels: *mut ACL = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: The handle is open, and the other pointers are places for the
    // pointers that are asked for, or null for what is not.
    let error = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut list,
            &mut labels,
            &mut descriptor,
        )
    };
    if error != 0 {
        return Err(Error::from_raw_os_error(error.cast_signed()));
    }
    // `owner`, `list` and `labels` point into it.
    let _freed = Local(descriptor);
    if owner.is_null() {
        return Err(Error::new(ErrorKind::Unsupported, "it has no owner"));
    }
    // SAFETY: It is the valid SID of the owner, in what `_freed` keeps alive.
    let owner = unsafe { written(owner) }?;
    let allowed = if list.is_null() {
        // Without a list everybody may do everything.
        vec!["everyone".into()]
    } else {
        // SAFETY: The list is valid, in what `_freed` keeps alive.
        unsafe { allowed(list) }?
    };
    let labels = if labels.is_null() {
        Vec::new()
    } else {
        // SAFETY: As above.
        unsafe { labels_in(labels) }?
    };
    Ok(Access {
        owner,
        allowed,
        labels,
    })
}

/// The entries of a list, each with its type.
///
/// # Safety
///
/// `list` points to a valid list. The entries live as long as it.
unsafe fn entries(list: *const ACL) -> Result<Vec<(u32, *mut c_void)>> {
    // SAFETY: The caller vouches for the list.
    let count = unsafe { (*list).AceCount };
    let entries = (0..u32::from(count)).map(|index| {
        let mut entry = null_mut();
        // SAFETY: The list is valid, and `entry` is a place for a pointer.
        check(unsafe { GetAce(list, index, &mut entry) })?;
        // SAFETY: Each entry begins with this header.
        let kind = unsafe { (*entry.cast::<ACE_HEADER>()).AceType };
        Ok((u32::from(kind), entry))
    });
    entries.collect()
}

/// Everyone whom a list allows anything.
///
/// # Safety
///
/// `list` points to a valid list.
unsafe fn allowed(list: *const ACL) -> Result<Vec<String>> {
    let mut allowed = Vec::new();
    // SAFETY: The caller vouches for the list.
    for (kind, entry) in unsafe { entries(list) }? {
        match kind {
            ACCESS_DENIED_ACE_TYPE => {}
            ACCESS_ALLOWED_ACE_TYPE => {
                let entry = entry.cast::<ACCESS_ALLOWED_ACE>();
                // SAFETY: An entry of this type has this structure, whose last
                // member is the beginning of a valid SID. No reference to that
                // member is made, as the SID is longer than it.
                let sid = unsafe { &raw mut (*entry).SidStart };
                // SAFETY: As above.
                allowed.push(unsafe { written(sid.cast()) }?);
            }
            // Conditions and the like, which files of a user do not have.
            _ => allowed.push(format!("an entry of type {kind}")),
        }
    }
    Ok(allowed)
}

/// The integrity levels in a list.
///
/// # Safety
///
/// `list` points to a valid list.
unsafe fn labels_in(list: *const ACL) -> Result<Vec<Label>> {
    let mut labels = Vec::new();
    // SAFETY: The caller vouches for the list.
    for (kind, entry) in unsafe { entries(list) }? {
        if kind != SYSTEM_MANDATORY_LABEL_ACE_TYPE {
            continue;
        }
        let entry = entry.cast::<SYSTEM_MANDATORY_LABEL_ACE>();
        // SAFETY: An entry of this type has this structure, whose last member is
        // the beginning of the valid SID of a level. No reference to that member
        // is made, as the SID is longer than it.
        labels.push(unsafe {
            Label {
                level: level_of((&raw mut (*entry).SidStart).cast()),
                policy: (*entry).Mask,
                flags: (*entry).Header.AceFlags.into(),
            }
        });
    }
    Ok(labels)
}

/// A security descriptor from its written form.
#[cfg(feature = "application")]
fn descriptor(text: &str) -> Result<Local> {
    let text = wide(text.as_ref())?;
    let mut descriptor = null_mut();
    // SAFETY: `text` ends with a zero, `descriptor` is a place for a pointer,
    // and nobody asks for the size.
    check(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    })?;
    Ok(Local(descriptor))
}

/// Creates a directory with a security descriptor, given in its written form.
#[cfg(feature = "application")]
pub fn create_directory(path: &Path, security: &str) -> Result<()> {
    let path = wide(path.as_os_str())?;
    let descriptor = descriptor(security)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    // SAFETY: `path` ends with a zero, and the attributes and what they point to
    // live until the call is over.
    check(unsafe { CreateDirectoryW(path.as_ptr(), &attributes) })
}

/// Where an open file or directory is, without any link in the path, in the
/// form that begins with `\\?\`.
pub fn final_path(file: &File) -> Result<PathBuf> {
    // The longest path that Windows has.
    let mut path = vec![0_u16; 1 << 15];
    // SAFETY: The handle is open, and the buffer has the length that is given.
    let length = unsafe {
        let size = path.len() as u32;
        GetFinalPathNameByHandleW(file.as_raw_handle(), path.as_mut_ptr(), size, 0)
    };
    match length as usize {
        0 => Err(Error::last_os_error()),
        length => {
            let path = path.get(..length).ok_or(ErrorKind::InvalidFilename)?;
            Ok(OsString::from_wide(path).into())
        }
    }
}

/// The number of an open file, which no other file has at the same time, with
/// that of its volume.
pub fn identity(file: &File) -> Result<(u64, u64)> {
    let mut found = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: The handle is open, and `found` a place for the answer.
    check(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut found) })?;
    let index = u64::from(found.nFileIndexHigh) << 32 | u64::from(found.nFileIndexLow);
    Ok((found.dwVolumeSerialNumber.into(), index))
}

/// What kind of special file an open file is: a link, a socket or another one.
/// `None` for an ordinary file or directory.
pub fn reparse_tag(file: &File) -> Result<Option<u32>> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        return Ok(None);
    }
    let mut found = FILE_ATTRIBUTE_TAG_INFO::default();
    // SAFETY: The handle is open, and `found` is the structure of this class,
    // with its size.
    check(unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileAttributeTagInfo,
            (&raw mut found).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    })?;
    Ok(Some(found.ReparseTag))
}

/// Whether a process runs. One that has ended may keep its number for as long as
/// another process has a handle to it.
pub fn process_exists(pid: u32) -> bool {
    // SAFETY: It takes any number, and gives null or a handle.
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if process.is_null() {
        // SAFETY: It only reads the error of the call before it. Any other says
        // that the process may not be opened, so there is one.
        return unsafe { GetLastError() } != ERROR_INVALID_PARAMETER;
    }
    // SAFETY: It is an open handle that nobody else has.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    // SAFETY: The handle is open and may be waited for. This does not wait.
    unsafe { WaitForSingleObject(process.as_raw_handle(), 0) != WAIT_OBJECT_0 }
}

/// When a process has started, in the unit of the times of files: 100 ns.
pub fn process_started(pid: u32) -> Result<u64> {
    // SAFETY: It takes any number, and gives null or a handle.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(Error::last_os_error());
    }
    // SAFETY: It is an open handle that nobody else has.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let [mut started, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: The handle is open and has the right that this needs, and the
    // others are places for the answers.
    check(unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut started,
            &mut ended,
            &mut kernel,
            &mut user,
        )
    })?;
    Ok(u64::from(started.dwHighDateTime) << 32 | u64::from(started.dwLowDateTime))
}
