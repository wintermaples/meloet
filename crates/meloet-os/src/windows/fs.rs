use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_DELETE_PENDING, ERROR_INVALID_FUNCTION,
    ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED, ERROR_SHARING_VIOLATION, GENERIC_ALL,
    INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_REVISION, ACL_SIZE_INFORMATION, AclSizeInformation,
    DACL_SECURITY_INFORMATION, GetAce, GetAclInformation, GetSecurityDescriptorControl,
    GetSecurityDescriptorDacl, INHERIT_ONLY_ACE, INHERITED_ACE, InitializeAcl,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SE_DACL_PROTECTED, SECURITY_ATTRIBUTES, UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, CreateFileW, DELETE, FILE_ADD_FILE,
    FILE_ALL_ACCESS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, FILE_BASIC_INFO,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_WRITE,
    FILE_INFO_BY_HANDLE_CLASS, FILE_RENAME_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, FileBasicInfo, FileRenameInfo, FileRenameInfoEx,
    FlushFileBuffers, GetDiskFreeSpaceExW, GetFileInformationByHandle, OPEN_EXISTING, READ_CONTROL,
    ReOpenFile, SYNCHRONIZE, SetFileInformationByHandle, WRITE_DAC,
};
use windows_sys::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE, ACCESS_DENIED_CALLBACK_ACE_TYPE,
    ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE, ACCESS_DENIED_OBJECT_ACE_TYPE,
};
use windows_sys::Win32::System::WindowsProgramming::{
    FILE_RENAME_FLAG_POSIX_SEMANTICS, FILE_RENAME_FLAG_REPLACE_IF_EXISTS,
};

use super::user;

/// Flushes the folder. Windows documents a flush for files and volumes only; on NTFS the
/// rename is in its journal, and this asks for it to be written out. A file system that
/// cannot flush a folder counts as done.
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    let folder = open(
        &verbatim(dir)?,
        FILE_ADD_FILE | SYNCHRONIZE,
        FILE_FLAG_BACKUP_SEMANTICS,
    )?;
    match flush(&folder) {
        Err(e) if is_unknown_here(&e) => Ok(()),
        done => done,
    }
}

/// A flush needs a handle that may write; a read-only file (a copy of a file from a CD keeps
/// the mark) loses its mark for the moment of the flush.
pub(crate) fn sync_file(path: &Path) -> io::Result<()> {
    let refused = match OpenOptions::new().append(true).open(path) {
        Ok(file) => return file.sync_all(),
        Err(e) => e,
    };
    let marks = std::fs::metadata(path)?.file_attributes();
    if refused.raw_os_error() != Some(ERROR_ACCESS_DENIED as i32)
        || marks & FILE_ATTRIBUTE_READONLY == 0
    {
        return Err(refused);
    }
    let marked = OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .open(path)?;
    set_basic(&marked, marks & !FILE_ATTRIBUTE_READONLY, 0)?;
    let synced = OpenOptions::new()
        .append(true)
        .open(path)
        .and_then(|file| file.sync_all());
    synced.and(set_basic(&marked, marks, 0))
}

/// The new file, hidden while it is written, open to be renamed by its own handle (so it is
/// never held up by someone who opened it without delete sharing: no one can).
pub(crate) fn create_new(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .access_mode(FILE_GENERIC_WRITE | DELETE)
        .attributes(FILE_ATTRIBUTE_HIDDEN)
        .open(path)
}

/// The marks of a file a save keeps: read-only, hidden, system.
const KEPT_MARKS: u32 = FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM;

/// Gives `file` the access list of the file at `old` when the person gave that one a list of
/// its own (else only what its folder hands down, as a new file has), and its read-only,
/// hidden and system marks. What fails is left as it is.
pub(crate) fn keep_mode(file: &File, old: &Path, meta: &Metadata) {
    let _ = keep_access_list(file, old);
    if let Ok(now) = file.metadata() {
        let marks = now.file_attributes() | (meta.file_attributes() & KEPT_MARKS);
        let _ = set_basic(file, marks, 0);
    }
}

fn keep_access_list(file: &File, old: &Path) -> io::Result<()> {
    let old = verbatim(old)?;
    let mut dacl = std::ptr::null_mut();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: the path is NUL-terminated; the list points into the descriptor, which `Local`
    // frees. A name is read without opening the file, which a list without this user allows.
    let read = unsafe {
        GetNamedSecurityInfoW(
            old.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    if read != 0 {
        return Err(io::Error::from_raw_os_error(read as i32));
    }
    let descriptor = Local(descriptor);
    let (mut control, mut revision) = (0u16, 0u32);
    // SAFETY: a live descriptor and writable values.
    if unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let protected = control & SE_DACL_PROTECTED != 0;
    // A file with no list lets everyone in: that is not carried over.
    // SAFETY: the list is inside the live descriptor.
    let inherited_only = dacl.is_null() || !(protected || unsafe { has_own_entries(dacl) });
    // SAFETY: a live handle; these rights need no sharing. The list set is merged with what
    // the file has, which is read first.
    let handle = unsafe {
        ReOpenFile(
            file.as_raw_handle(),
            READ_CONTROL | WRITE_DAC,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            0,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle just opened, owned by nothing else.
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    if inherited_only {
        return inherit_only(&handle);
    }
    let inherits = match protected {
        true => PROTECTED_DACL_SECURITY_INFORMATION,
        false => UNPROTECTED_DACL_SECURITY_INFORMATION,
    };
    // SAFETY: the handle may change the list; the list is inside the live descriptor.
    let set = unsafe {
        SetSecurityInfo(
            handle.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | inherits,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            dacl,
            std::ptr::null(),
        )
    };
    match set {
        0 => Ok(()),
        e => Err(io::Error::from_raw_os_error(e as i32)),
    }
}

/// Leaves the file of `handle` only the entries its folder hands down (as `icacls /reset`), when
/// it has a list of its own: one an earlier call gave it.
fn inherit_only(handle: &OwnedHandle) -> io::Result<()> {
    let (mut dacl, mut descriptor) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: the handle may read the list; it points into the descriptor, which `Local` frees.
    let read = unsafe {
        GetSecurityInfo(
            handle.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    if read != 0 {
        return Err(io::Error::from_raw_os_error(read as i32));
    }
    let descriptor = Local(descriptor);
    let (mut control, mut revision) = (0u16, 0u32);
    // SAFETY: a live descriptor and writable values.
    if unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the list is inside the live descriptor.
    let own =
        !dacl.is_null() && (control & SE_DACL_PROTECTED != 0 || unsafe { has_own_entries(dacl) });
    if !own {
        return Ok(());
    }
    let mut empty = ACL::default();
    // SAFETY: `empty` is writable and as large as said.
    if unsafe { InitializeAcl(&mut empty, size_of::<ACL>() as u32, ACL_REVISION) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle may change the list; `empty` lives through the call.
    let set = unsafe {
        SetSecurityInfo(
            handle.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | UNPROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &empty,
            std::ptr::null(),
        )
    };
    match set {
        0 => Ok(()),
        e => Err(io::Error::from_raw_os_error(e as i32)),
    }
}

/// Whether the list has an entry that was not inherited from the folder.
///
/// # Safety
/// `dacl` is a whole access list, alive through the call.
unsafe fn has_own_entries(dacl: *const ACL) -> bool {
    let mut size = ACL_SIZE_INFORMATION::default();
    // SAFETY: `dacl` is a whole list; `size` is writable and as large as said.
    let read = unsafe {
        GetAclInformation(
            dacl,
            (&mut size as *mut ACL_SIZE_INFORMATION).cast(),
            size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    };
    if read == 0 {
        return true;
    }
    (0..size.AceCount).any(|index| {
        let mut ace = std::ptr::null_mut();
        // SAFETY: `index` is below the count; `ace` then points into the list.
        if unsafe { GetAce(dacl, index, &mut ace) } == 0 {
            return true;
        }
        // SAFETY: every entry starts with its header.
        let header = unsafe { *(ace as *const ACE_HEADER) };
        u32::from(header.AceFlags) & INHERITED_ACE == 0
    })
}

/// Memory Windows gave with LocalAlloc, freed when dropped.
struct Local(PSECURITY_DESCRIPTOR);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: null, or memory of LocalAlloc freed once.
        unsafe { LocalFree(self.0) };
    }
}

/// Renames the new file over `path` through its own handle, after giving it the marks of
/// `like` (in place of its own hidden one) and the time `path` was made. The inner result is
/// the flush of the file after the rename, which puts the rename in NTFS's journal on the disk.
pub(crate) fn put_in_place(
    file: File,
    _temp: &Path,
    path: &Path,
    like: &Path,
) -> io::Result<io::Result<()>> {
    let marks = std::fs::metadata(like).map_or(0, |m| m.file_attributes() & KEPT_MARKS);
    let made = std::fs::metadata(path).map_or(0, |m| m.creation_time() as i64);
    let now = file.metadata()?.file_attributes();
    set_basic(&file, (now & !KEPT_MARKS) | marks, made)?;
    let to = verbatim(path)?;
    retrying(crate::fs::WAIT, || rename_handle(&file, &to, RENAMES))?;
    Ok(flush(&file))
}

pub(crate) fn rename(from: &Path, to: &Path, wait: Duration) -> io::Result<()> {
    let (from, to) = (verbatim(from)?, verbatim(to)?);
    retrying(wait, || {
        let handle = open(
            &from,
            DELETE | SYNCHRONIZE,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
        )?;
        rename_handle(&handle, &to, RENAMES)
    })
}

/// The read-only mark of a file that is replaced does not stop it (ntifs.h,
/// `FILE_RENAME_INFORMATION`; Windows 10 1809 and later).
const FILE_RENAME_IGNORE_READONLY_ATTRIBUTE: u32 = 0x40;

/// The renames tried in turn while the one before is not known to the system or the file
/// system: a POSIX rename (a file open elsewhere with delete sharing is replaced, those
/// handles keep the old one) over a read-only file too, then without that, then the rename
/// FAT and older systems have, which an open or read-only file stops.
const RENAMES: &[(FILE_INFO_BY_HANDLE_CLASS, u32)] = &[
    (
        FileRenameInfoEx,
        POSIX | FILE_RENAME_IGNORE_READONLY_ATTRIBUTE,
    ),
    (FileRenameInfoEx, POSIX),
    (FileRenameInfo, 1),
];
const POSIX: u32 = FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS;

/// Renames what `handle` has open (with DELETE) to `to`, a NUL-terminated whole path, over a
/// file there, by the first of `renames` this system takes.
fn rename_handle(
    handle: &impl AsRawHandle,
    to: &[u16],
    renames: &[(FILE_INFO_BY_HANDLE_CLASS, u32)],
) -> io::Result<()> {
    let name = &to[..to.len() - 1];
    let head = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    let size = (head + size_of_val(to)).max(size_of::<FILE_RENAME_INFO>());
    let mut buffer = vec![0u64; size.div_ceil(8)];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    let mut last = io::Error::from(io::ErrorKind::Unsupported);
    for &(class, flags) in renames {
        // SAFETY: the buffer is 8-aligned, zeroed, and holds the head and the name with its NUL.
        unsafe {
            if class == FileRenameInfo {
                (*info).Anonymous.ReplaceIfExists = flags != 0;
            } else {
                (*info).Anonymous.Flags = flags;
            }
            (*info).FileNameLength = size_of_val(name) as u32;
            std::ptr::copy_nonoverlapping(to.as_ptr(), (*info).FileName.as_mut_ptr(), to.len());
        }
        // SAFETY: a live handle, and the buffer is as large as said.
        let renamed = unsafe {
            SetFileInformationByHandle(handle.as_raw_handle(), class, info.cast(), size as u32)
        };
        if renamed != 0 {
            return Ok(());
        }
        last = io::Error::last_os_error();
        if !is_unknown_here(&last) {
            break;
        }
    }
    Err(last)
}

/// What a call gives that this system or file system does not have.
fn is_unknown_here(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error().map(|c| c as u32),
        Some(ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION)
    )
}

/// What a rename gives while another process has the file, the one it replaces, or a file in
/// the folder open for a moment: a handle without delete sharing (32); a file being deleted, a
/// folder with a file open in it, or a file open elsewhere where only the old rename is had
/// (5); a delete pending (303).
fn is_passing(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error().map(|c| c as u32),
        Some(ERROR_SHARING_VIOLATION | ERROR_ACCESS_DENIED | ERROR_DELETE_PENDING)
    )
}

/// `attempt` again after 5, 10, 20, 40, 80, 100, 100 … ms while it fails by [`is_passing`],
/// as long as the next try starts within `wait` of the first; then its last error.
fn retrying<T>(wait: Duration, mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let start = Instant::now();
    let mut pause = Duration::from_millis(5);
    loop {
        match attempt() {
            Err(e) if is_passing(&e) && start.elapsed() + pause <= wait => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

/// Sets the marks of the open file (0 is not possible: plain is NORMAL) and, when not 0, the
/// time it was made (FILETIME); the other times stay.
fn set_basic(file: &File, marks: u32, made: i64) -> io::Result<()> {
    let info = FILE_BASIC_INFO {
        CreationTime: made,
        FileAttributes: if marks == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            marks
        },
        ..Default::default()
    };
    // SAFETY: a live handle that may write attributes, and the struct as large as said.
    match unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileBasicInfo,
            (&info as *const FILE_BASIC_INFO).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn flush(handle: &impl AsRawHandle) -> io::Result<()> {
    // SAFETY: a live handle.
    match unsafe { FlushFileBuffers(handle.as_raw_handle()) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

pub(crate) fn free_bytes_at(place: &Path) -> io::Result<u64> {
    // An empty path would be the disk of the current folder.
    if place.as_os_str().is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    // A share is asked with a backslash at its end; any folder may have one.
    let mut wide = verbatim(place)?;
    if wide.len() > 1 && wide[wide.len() - 2] != u16::from(b'\\') {
        wide.insert(wide.len() - 1, u16::from(b'\\'));
    }
    let mut free = 0u64;
    // SAFETY: `wide` is NUL-terminated and `free` writable; the totals are not asked for.
    let asked = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    match asked {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(free),
    }
}

/// Characters a Windows file name cannot hold, besides `/`, `\`, NUL and control characters.
const NOT_IN_NAMES: [char; 7] = ['<', '>', ':', '"', '|', '?', '*'];

pub(crate) fn may_hold(c: char) -> bool {
    !NOT_IN_NAMES.contains(&c)
}

/// Windows takes a space or a dot off the end of a name.
pub(crate) fn may_end_with(c: char) -> bool {
    !matches!(c, ' ' | '.')
}

/// The length of the device name `name` starts with, when Windows takes the name for that
/// device: CON, PRN, AUX, NUL, COM1–COM9 and LPT1–LPT9 (and COM, LPT with ¹ ² ³), in any case,
/// alone or before spaces or an extension (`nul.tar.gz`).
pub(crate) fn device_name(name: &str) -> Option<usize> {
    let stem = name.split('.').next()?.trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    let numbered = |head: &str| {
        let mut rest = upper.strip_prefix(head).into_iter().flat_map(str::chars);
        let digit = rest
            .next()
            .is_some_and(|d| matches!(d, '1'..='9' | '¹' | '²' | '³'));
        digit && rest.next().is_none()
    };
    let device = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT");
    device.then_some(stem.len())
}

/// Windows takes a space or a dot off the end of a name, so such a name stands for another
/// (`.. ` for the folder above); a device name stands for the device.
pub(crate) fn is_plain_here(name: &str) -> bool {
    !name.contains(NOT_IN_NAMES) && !name.ends_with([' ', '.']) && device_name(name).is_none()
}

/// The marks of a file whose bytes are elsewhere until it is read: OneDrive's "online only"
/// (recalled when its data is read) and the older offline mark. Not `RECALL_ON_OPEN`: it has
/// the bit of `FILE_ATTRIBUTE_EA` (extended attributes), and means "recall on open" only in a
/// folder's listing, while `Metadata` comes from either.
const ELSEWHERE: u32 = FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_OFFLINE;

pub(crate) fn online_only(meta: &Metadata) -> bool {
    meta.file_attributes() & ELSEWHERE != 0
}

/// Only the user, the system and the administrators may enter: what the person's own
/// folders under their profile let in (as root may enter a 0700 folder on Linux). The folder
/// does not take the permissions of the folder it is in, which may let others in (a `TEMP`
/// outside the profile); what is made inside takes these. The user owns it, also when the
/// process is elevated, whose objects would otherwise belong to the Administrators group.
const PRIVATE: &str = "O:{user}D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";

pub(crate) fn private_dir(dir: &Path, uid: u32) -> io::Result<bool> {
    let me = user::sid().ok_or_else(|| io::Error::other("the user of this process is unknown"))?;
    let private = Private::of(me)?;
    let path = verbatim(dir)?;
    let made = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: private.descriptor,
        bInheritHandle: 0,
    };
    // SAFETY: `path` is NUL-terminated and `made` points at a live security descriptor.
    if unsafe { CreateDirectoryW(path.as_ptr(), &made) } == 0 {
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(ERROR_ALREADY_EXISTS as i32) {
            return Err(e);
        }
    }
    // The owner may always read and change who may enter; anyone else only when the list lets
    // them, else they are refused at once.
    let handle = match open_no_follow(&path, READ_CONTROL | WRITE_DAC) {
        Ok(handle) => handle,
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Ok(false),
        Err(e) => return Err(e),
    };
    let attributes = info(&handle)?.dwFileAttributes;
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 || attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Ok(false);
    }
    let security = Security::of(&handle)?;
    // SAFETY: the owner is inside `security`'s descriptor, alive until it is dropped.
    let Some(owner) = (unsafe { user::bytes_of(security.owner) }) else {
        return Ok(false);
    };
    // SAFETY: the list is inside `security`'s descriptor, alive until it is dropped.
    let entries = unsafe { entries(security.dacl) };
    let found = found(owner, entries.as_deref(), uid, me);
    if found == Found::Refused {
        return Ok(false);
    }
    if found == Found::Narrowed {
        // SAFETY: the handle may change who may enter, and `private.dacl` is a live list.
        let set = unsafe {
            SetSecurityInfo(
                handle.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                private.dacl,
                std::ptr::null(),
            )
        };
        if set != 0 {
            return Err(io::Error::from_raw_os_error(set as i32));
        }
    }
    Ok(true)
}

/// The owner's SID as [`user::digest`] numbers it; another SID whose number is this user's
/// gives `u32::MAX`.
pub(crate) fn owner(path: &Path) -> io::Result<u32> {
    let handle = open_no_follow(&verbatim(path)?, READ_CONTROL)?;
    let security = Security::of(&handle)?;
    // SAFETY: the owner is inside `security`'s descriptor, alive until it is dropped.
    let owner = unsafe { user::bytes_of(security.owner) }
        .ok_or_else(|| io::Error::other("no owner in the security descriptor"))?;
    let number = user::digest(owner);
    match number == user::id() && Some(owner) != user::sid() {
        true => Ok(u32::MAX),
        false => Ok(number),
    }
}

pub(crate) fn owned_elevated(path: &Path, uid: u32) -> bool {
    let Some(me) = user::sid() else {
        return false;
    };
    let Ok(handle) = verbatim(path).and_then(|path| open_no_follow(&path, READ_CONTROL)) else {
        return false;
    };
    let Ok(security) = Security::of(&handle) else {
        return false;
    };
    // SAFETY: the owner is inside `security`'s descriptor, alive until it is dropped.
    unsafe { user::bytes_of(security.owner) }.is_some_and(|owner| elevated(owner, uid, me))
}

/// Whether `owner` is the one Windows gives what an elevated process of the user `uid` makes,
/// this user being `me`: the Administrators group, when `uid` is this user.
fn elevated(owner: &[u8], uid: u32, me: &[u8]) -> bool {
    uid == user::digest(me) && owner == ADMINISTRATORS
}

/// The Administrators group (S-1-5-32-544), the system (S-1-5-18) and the creator of what is
/// made inside (S-1-3-0), as bytes.
const ADMINISTRATORS: [u8; 16] = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0];
const SYSTEM: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
const CREATOR_OWNER: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0];

/// What `private_dir` does with a folder that is there.
#[derive(Debug, PartialEq)]
enum Found {
    /// Not this user's: it is left as it is.
    Refused,
    Taken,
    /// Taken once its list lets no one else in.
    Narrowed,
}

/// From the folder's owner and its list (`None`: no list, or one that cannot be read), for the
/// user `uid`, this user being `me`.
///
/// A folder of the Administrators group is taken as this user's when its list lets no one else
/// in, and left as it is otherwise: a meloet of this user that ran as administrator made it
/// (Windows gives what an elevated administrator makes to the group). Only an administrator or
/// the system can make the group an owner, and either can open this user's folders anyway.
fn found(owner: &[u8], entries: Option<&[Entry]>, uid: u32, me: &[u8]) -> Found {
    let mine = uid == user::digest(me);
    let others_in = lets_in(entries, me);
    if user::digest(owner) == uid && (!mine || owner == me) {
        return match others_in {
            true => Found::Narrowed,
            false => Found::Taken,
        };
    }
    match elevated(owner, uid, me) && !others_in {
        true => Found::Taken,
        false => Found::Refused,
    }
}

/// An entry of an access list.
#[derive(Debug, Clone, PartialEq)]
enum Entry {
    /// Lets `sid` do `mask`; `here`: on the folder itself, not only on what is made inside.
    Allows { sid: Vec<u8>, mask: u32, here: bool },
    /// Keeps someone out, which lets no one in.
    Denies,
    /// Any other kind, or one that cannot be read.
    Unknown,
}

/// Whether the list lets anyone in but the user `me`, the system, the administrators, the
/// creator of what is made inside, and the app packages (which only narrow what a user may
/// do), or keeps `me` from doing everything. No list lets everyone in; an entry that cannot be
/// read counts as letting someone in.
fn lets_in(entries: Option<&[Entry]>, me: &[u8]) -> bool {
    let Some(entries) = entries else {
        return true;
    };
    let mut mine = false;
    for entry in entries {
        match entry {
            Entry::Denies => {}
            Entry::Unknown => return true,
            Entry::Allows { sid, mask, here } if sid == me => {
                mine |=
                    *here && (mask & FILE_ALL_ACCESS == FILE_ALL_ACCESS || mask & GENERIC_ALL != 0);
            }
            Entry::Allows { sid, .. } => {
                let app_package = sid.get(2..8) == Some(&[0, 0, 0, 0, 0, 15]);
                let known = [&SYSTEM[..], &ADMINISTRATORS, &CREATOR_OWNER].contains(&&sid[..]);
                if !app_package && !known {
                    return true;
                }
            }
        }
    }
    !mine
}

/// The entries of an access list, in order; `None` when there is no list or it cannot be read.
///
/// # Safety
/// `dacl` is null or a whole access list, alive through the call.
unsafe fn entries(dacl: *const ACL) -> Option<Vec<Entry>> {
    if dacl.is_null() {
        return None;
    }
    let mut size = ACL_SIZE_INFORMATION::default();
    // SAFETY: `dacl` is a whole list; `size` is writable and as large as said.
    let read = unsafe {
        GetAclInformation(
            dacl,
            (&mut size as *mut ACL_SIZE_INFORMATION).cast(),
            size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    };
    if read == 0 {
        return None;
    }
    let entry = |index| {
        let mut ace = std::ptr::null_mut();
        // SAFETY: `index` is below the count; `ace` then points into the list.
        if unsafe { GetAce(dacl, index, &mut ace) } == 0 {
            return Entry::Unknown;
        }
        // SAFETY: every entry starts with its header.
        let header = unsafe { *(ace as *const ACE_HEADER) };
        match u32::from(header.AceType) {
            ACCESS_DENIED_ACE_TYPE
            | ACCESS_DENIED_OBJECT_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => return Entry::Denies,
            ACCESS_ALLOWED_ACE_TYPE => {}
            _ => return Entry::Unknown,
        }
        let allowed = ace as *const ACCESS_ALLOWED_ACE;
        // SAFETY: an entry of this type is an ACCESS_ALLOWED_ACE with its SID at `SidStart`,
        // inside the list.
        let (mask, sid) = unsafe {
            (
                (*allowed).Mask,
                std::ptr::addr_of!((*allowed).SidStart) as PSID,
            )
        };
        // SAFETY: as above.
        match unsafe { user::bytes_of(sid) } {
            Some(sid) => Entry::Allows {
                sid: sid.to_vec(),
                mask,
                here: u32::from(header.AceFlags) & INHERIT_ONLY_ACE == 0,
            },
            None => Entry::Unknown,
        }
    };
    Some((0..size.AceCount).map(entry).collect())
}

/// [`lets_in`] of the list at `dacl`.
///
/// # Safety
/// `dacl` is null or a whole access list, alive through the call.
#[cfg(test)]
unsafe fn lets_others_in(dacl: *const ACL, me: &[u8]) -> bool {
    // SAFETY: as the caller says.
    lets_in(unsafe { entries(dacl) }.as_deref(), me)
}

/// The security descriptor of [`PRIVATE`] for one user, and its access list.
struct Private {
    descriptor: PSECURITY_DESCRIPTOR,
    dacl: *const ACL,
}

impl Private {
    fn of(user: &[u8]) -> io::Result<Private> {
        let sid = user::text_of(user)?;
        let sddl: Vec<u16> = (PRIVATE.replace("{user}", &sid).encode_utf16())
            .chain([0])
            .collect();
        let mut descriptor = std::ptr::null_mut();
        // SAFETY: `sddl` is NUL-terminated; the descriptor made is freed when dropped.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut private = Private {
            descriptor,
            dacl: std::ptr::null(),
        };
        let (mut present, mut defaulted, mut dacl) = (0, 0, std::ptr::null_mut());
        // SAFETY: a live descriptor; the list it gives is inside it.
        let read = unsafe {
            GetSecurityDescriptorDacl(private.descriptor, &mut present, &mut dacl, &mut defaulted)
        };
        if read == 0 || present == 0 || dacl.is_null() {
            return Err(io::Error::other("no access list in the private descriptor"));
        }
        private.dacl = dacl;
        Ok(private)
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        // SAFETY: the descriptor was made by LocalAlloc and is freed once.
        unsafe { LocalFree(self.descriptor) };
    }
}

/// The owner and the access list of an open file or folder.
struct Security {
    descriptor: PSECURITY_DESCRIPTOR,
    owner: PSID,
    dacl: *const ACL,
}

impl Security {
    fn of(handle: &OwnedHandle) -> io::Result<Security> {
        let mut security = Security {
            descriptor: std::ptr::null_mut(),
            owner: std::ptr::null_mut(),
            dacl: std::ptr::null(),
        };
        let mut dacl = std::ptr::null_mut();
        // SAFETY: the handle may read its security; the pointers are writable, and the owner
        // and the list point into the descriptor, which is freed when dropped.
        let read = unsafe {
            GetSecurityInfo(
                handle.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut security.owner,
                std::ptr::null_mut(),
                &mut dacl,
                std::ptr::null_mut(),
                &mut security.descriptor,
            )
        };
        if read != 0 {
            return Err(io::Error::from_raw_os_error(read as i32));
        }
        security.dacl = dacl;
        Ok(security)
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        // SAFETY: null, or the descriptor GetSecurityInfo made by LocalAlloc, freed once.
        unsafe { LocalFree(self.descriptor) };
    }
}

/// `path` NUL-terminated for the wide calls; an error when it holds a NUL.
pub(crate) fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    match wide[..wide.len() - 1].contains(&0) {
        true => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a NUL in the path",
        )),
        false => Ok(wide),
    }
}

/// Opens what is at `path` (a NUL-terminated wide path) itself, a link or a folder too,
/// without following a link.
pub(crate) fn open_no_follow(path: &[u16], access: u32) -> io::Result<OwnedHandle> {
    open(
        path,
        access,
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
    )
}

/// `path` whole and NUL-terminated, as `\\?\C:\…` or `\\?\UNC\server\share\…`, for the wide
/// calls: no 260-character limit, and no current folder.
pub(crate) fn verbatim(path: &Path) -> io::Result<Vec<u16>> {
    let whole = wide(&std::path::absolute(path)?)?;
    let starts =
        |head: &str| (head.encode_utf16().enumerate()).all(|(i, c)| whole.get(i) == Some(&c));
    let (head, rest) = if starts(r"\\?\") || starts(r"\\.\") {
        ("", &whole[..])
    } else if starts(r"\\") {
        (r"\\?\UNC\", &whole[2..])
    } else {
        (r"\\?\", &whole[..])
    };
    Ok(head.encode_utf16().chain(rest.iter().copied()).collect())
}

/// Opens what is at `path` (a NUL-terminated wide path), sharing it with everyone.
fn open(path: &[u16], access: u32, flags: u32) -> io::Result<OwnedHandle> {
    // SAFETY: `path` is NUL-terminated; no security attributes, no template.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            flags,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle just opened, owned by nothing else.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

pub(crate) fn info(handle: &OwnedHandle) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: a live handle and a writable struct.
    match unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut info) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(info),
    }
}

#[cfg(test)]
mod replace_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oscrate-wfs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Who may enter, as Windows writes it.
    fn icacls(path: &Path) -> String {
        let out = Command::new("icacls").arg(path).output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn open_to_users(path: &Path) {
        // The Users group (S-1-5-32-545), for this folder and what is made inside.
        let out = (Command::new("icacls").arg(path))
            .args(["/grant", "*S-1-5-32-545:(OI)(CI)(M)"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }

    fn others_may_enter(path: &Path) -> bool {
        let handle = open_no_follow(&verbatim(path).unwrap(), READ_CONTROL).unwrap();
        let security = Security::of(&handle).unwrap();
        // SAFETY: the list is inside `security`, alive through the call.
        unsafe { lets_others_in(security.dacl, user::sid().unwrap()) }
    }

    fn owner_sid(path: &Path) -> Vec<u8> {
        let handle = open_no_follow(&verbatim(path).unwrap(), READ_CONTROL).unwrap();
        let security = Security::of(&handle).unwrap();
        // SAFETY: the owner is inside `security`, alive through the call.
        unsafe { user::bytes_of(security.owner) }.unwrap().to_vec()
    }

    /// A made-up user of a made-up domain, S-1-5-21-1-2-3-<1000 + n>.
    fn made_up_user(n: u8) -> Vec<u8> {
        let mut sid = vec![1, 5, 0, 0, 0, 0, 0, 5];
        for part in [21u32, 1, 2, 3, 1000 + u32::from(n)] {
            sid.extend_from_slice(&part.to_le_bytes());
        }
        sid
    }

    fn allows(sid: &[u8], mask: u32) -> Entry {
        Entry::Allows {
            sid: sid.to_vec(),
            mask,
            here: true,
        }
    }

    #[test]
    fn a_folder_of_the_administrators_is_this_users_only_while_it_is_closed() {
        let users = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 33, 2, 0, 0];
        let everyone = [1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        let app_packages = [1, 2, 0, 0, 0, 0, 0, 15, 2, 0, 0, 0, 1, 0, 0, 0];
        let (me, other) = (made_up_user(1), made_up_user(2));
        let uid = user::digest(&me);
        let full = FILE_ALL_ACCESS;
        // What `PRIVATE` gives.
        let closed = vec![
            allows(&me, full),
            allows(&SYSTEM, full),
            allows(&ADMINISTRATORS, full),
        ];
        let with = |more: Entry| {
            let mut list = closed.clone();
            list.push(more);
            list
        };
        let found = |owner: &[u8], list: Option<&[Entry]>| found(owner, list, uid, &me);

        // This user's own folder: taken, or shut to the others first.
        assert_eq!(found(&me, Some(&closed)), Found::Taken);
        assert_eq!(
            found(&me, Some(&with(allows(&users, 0x1200a9)))),
            Found::Narrowed
        );
        assert_eq!(found(&me, None), Found::Narrowed, "no list");

        // Made by a meloet of this user that ran as administrator.
        assert_eq!(found(&ADMINISTRATORS, Some(&closed)), Found::Taken);
        let generic = vec![
            allows(&me, GENERIC_ALL),
            allows(&SYSTEM, full),
            Entry::Denies,
        ];
        assert_eq!(found(&ADMINISTRATORS, Some(&generic)), Found::Taken);
        assert_eq!(
            found(&ADMINISTRATORS, Some(&with(allows(&CREATOR_OWNER, full)))),
            Found::Taken
        );
        assert_eq!(
            found(
                &ADMINISTRATORS,
                Some(&with(allows(&app_packages, 0x1200a9)))
            ),
            Found::Taken
        );
        // … and left as it is when anyone else may enter, never narrowed.
        for open in [
            with(allows(&users, 0x1200a9)),
            with(allows(&everyone, full)),
            with(allows(&other, full)),
            with(Entry::Unknown),
        ] {
            assert_eq!(
                found(&ADMINISTRATORS, Some(&open)),
                Found::Refused,
                "{open:?}"
            );
        }
        assert_eq!(found(&ADMINISTRATORS, None), Found::Refused, "no list");
        assert_eq!(
            found(&ADMINISTRATORS, Some(&[])),
            Found::Refused,
            "an empty list"
        );
        // This user may not do everything there, or only inside it.
        let mut short = closed.clone();
        short[0] = allows(&me, 0x1200a9);
        assert_eq!(found(&ADMINISTRATORS, Some(&short)), Found::Refused);
        short[0] = Entry::Allows {
            sid: me.clone(),
            mask: full,
            here: false,
        };
        assert_eq!(found(&ADMINISTRATORS, Some(&short)), Found::Refused);

        // Another owner, or another user's folder asked for.
        for owner in [
            &other[..],
            &SYSTEM[..],
            &users[..],
            &everyone[..],
            &CREATOR_OWNER[..],
        ] {
            assert_eq!(found(owner, Some(&closed)), Found::Refused, "{owner:?}");
        }
        let theirs = user::digest(&other);
        assert_eq!(
            super::found(&ADMINISTRATORS, Some(&closed), theirs, &me),
            Found::Refused
        );
    }

    /// Inside a folder `private_dir` took, what the Administrators group owns is this user's
    /// too; what this user owns is [`owner`]'s to tell.
    #[test]
    fn what_the_administrators_own_is_made_elevated_by_this_user_only() {
        let users = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 33, 2, 0, 0];
        let everyone = [1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        let (me, other) = (made_up_user(1), made_up_user(2));
        let uid = user::digest(&me);
        assert!(elevated(&ADMINISTRATORS, uid, &me));
        for owner in [
            &me[..],
            &other[..],
            &SYSTEM[..],
            &users[..],
            &everyone[..],
            &CREATOR_OWNER[..],
        ] {
            assert!(!elevated(owner, uid, &me), "{owner:?}");
        }
        // Another user's folder asked for.
        assert!(!elevated(&ADMINISTRATORS, user::digest(&other), &me));
    }

    #[test]
    fn the_known_sids_are_the_ones_windows_knows() {
        use windows_sys::Win32::Security::{
            IsWellKnownSid, WinBuiltinAdministratorsSid, WinCreatorOwnerSid, WinLocalSystemSid,
        };
        for (sid, kind) in [
            (&ADMINISTRATORS[..], WinBuiltinAdministratorsSid),
            (&SYSTEM[..], WinLocalSystemSid),
            (&CREATOR_OWNER[..], WinCreatorOwnerSid),
        ] {
            // SAFETY: a whole SID that lives through the call.
            assert_ne!(unsafe { IsWellKnownSid(sid.as_ptr() as PSID, kind) }, 0);
            // SAFETY: as above.
            assert_eq!(unsafe { user::bytes_of(sid.as_ptr() as PSID) }, Some(sid));
        }
    }

    #[test]
    fn the_owner_of_a_folder_of_the_system_is_not_this_user() {
        let system = std::env::var_os("SystemRoot").unwrap();
        let number = owner(Path::new(&system)).unwrap();
        assert_ne!(number, user::id());
        assert_eq!(number, user::digest(&owner_sid(Path::new(&system))));
        assert!(!owned_elevated(Path::new(&system), user::id()));
    }

    #[test]
    fn what_a_meloet_that_ended_left_beside_the_file_is_taken_away_at_the_next_write() {
        let dir = temp_dir("left");
        let gone = {
            let mut child = Command::new("cmd").args(["/c", "exit 0"]).spawn().unwrap();
            child.wait().unwrap();
            child.id()
        };
        let me = std::process::id();
        let left = format!(".meloet-{gone}-7.a.json.tmp");
        let running = format!(".meloet-{me}-999999.a.json.tmp");
        let other_file = format!(".meloet-{gone}-7.b.json.tmp");
        for name in [&left, &running, &other_file] {
            std::fs::write(dir.join(name), b"half").unwrap();
        }
        crate::fs::write_whole(&dir.join("a.json"), b"x").unwrap();
        let names: Vec<String> = (std::fs::read_dir(&dir).unwrap())
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(!names.contains(&left), "{names:?}");
        assert!(
            names.contains(&running) && names.contains(&other_file),
            "{names:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_free_room_of_a_disk_is_more_than_nothing() {
        let dir = temp_dir("room");
        assert!(free_bytes_at(&dir).unwrap() > 0);
        assert!(free_bytes_at(Path::new("")).is_err());
        assert!(crate::fs::free_bytes(&dir.join("not/yet")).unwrap() > 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_private_folder_is_made_once_and_kept_this_users() {
        let dir = temp_dir("private");
        let me = crate::user::id();
        let place = dir.join("p");
        assert!(private_dir(&place, me).unwrap());
        assert!(place.is_dir());
        assert!(!others_may_enter(&place), "{}", icacls(&place));
        assert_eq!(owner_sid(&place), user::sid().unwrap());
        // A second time: the same folder, as it was.
        assert!(private_dir(&place, me).unwrap());
        assert!(!others_may_enter(&place));
        // What is made inside takes the folder's list.
        std::fs::write(place.join("f"), b"x").unwrap();
        assert!(
            !others_may_enter(&place.join("f")),
            "{}",
            icacls(&place.join("f"))
        );

        assert!(
            !private_dir(&place, me.wrapping_add(1)).unwrap(),
            "another user's"
        );
        std::fs::write(dir.join("file"), b"").unwrap();
        assert!(!private_dir(&dir.join("file"), me).unwrap(), "a file");
        assert!(private_dir(&dir.join("no/parent"), me).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An elevated process would give what it makes to the Administrators group: the folder
    /// names its owner itself.
    #[test]
    fn a_private_folder_is_made_with_this_user_as_its_owner() {
        use windows_sys::Win32::Security::GetSecurityDescriptorOwner;

        let me = user::sid().unwrap();
        let private = Private::of(me).unwrap();
        let (mut owner, mut defaulted) = (std::ptr::null_mut(), 0);
        // SAFETY: a live descriptor; `owner` points into it, read while it lives.
        unsafe {
            assert_ne!(
                GetSecurityDescriptorOwner(private.descriptor, &mut owner, &mut defaulted),
                0
            );
            assert_eq!(user::bytes_of(owner), Some(me));
        }
        assert!(Private::of(&[1]).is_err(), "not a SID");
    }

    #[test]
    fn a_private_folder_others_may_enter_is_closed_with_what_is_in_it() {
        let dir = temp_dir("narrow");
        let place = dir.join("p");
        std::fs::create_dir(&place).unwrap();
        std::fs::create_dir(place.join("inner")).unwrap();
        open_to_users(&place);
        assert!(others_may_enter(&place), "{}", icacls(&place));
        assert!(others_may_enter(&place.join("inner")));
        assert!(private_dir(&place, crate::user::id()).unwrap());
        assert!(!others_may_enter(&place), "{}", icacls(&place));
        assert!(
            !others_may_enter(&place.join("inner")),
            "{}",
            icacls(&place.join("inner"))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The person's own folders under the profile let in no one else already.
    #[test]
    fn the_folders_of_the_profile_are_private_already() {
        for dir in [crate::dirs::runtime_dir(), crate::dirs::config_dir()] {
            let dir = dir.unwrap();
            let dir = if dir.is_dir() {
                dir
            } else {
                dir.parent().unwrap().to_path_buf()
            };
            assert!(!others_may_enter(&dir), "{}", icacls(&dir));
        }
        let real = |p: PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
        let temp = real(std::env::temp_dir());
        if temp.starts_with(real(crate::dirs::home_dir().unwrap())) {
            assert!(!others_may_enter(&temp), "{}", icacls(&temp));
        }
    }

    /// A folder with Japanese and spaces in its names, deeper than 260 characters.
    fn long_dir(base: &Path) -> PathBuf {
        let mut dir = base.join("曲 の フォルダ");
        while dir.as_os_str().encode_wide().count() < 300 {
            dir.push("とても長い名前のフォルダ 0123456789");
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_wide_calls_reach_a_long_path_with_japanese_names() {
        let base = temp_dir("long");
        let dir = long_dir(&base);
        let me = crate::user::id();
        assert!(free_bytes_at(&dir).unwrap() > 0);
        assert!(crate::fs::free_bytes(&dir.join("まだ ない")).unwrap() > 0);
        let file = dir.join("音 1.wav");
        std::fs::write(&file, b"x").unwrap();
        assert!(free_bytes_at(&file).is_err(), "a file is no folder");
        assert_eq!(owner(&file).unwrap(), me);
        assert_eq!(owner(&dir).unwrap(), me);
        assert!(owner(&dir.join("ない")).is_err());
        let private = dir.join("ひみつ");
        assert!(private_dir(&private, me).unwrap());
        assert!(private.is_dir());
        assert!(!others_may_enter(&private), "{}", icacls(&private));
        assert!(private_dir(&private, me).unwrap());
        assert!(!private_dir(&file, me).unwrap(), "a file");
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::write(&a, b"x").unwrap();
        std::fs::hard_link(&a, &b).unwrap();
        let id = super::super::socket::file_id(&a).unwrap();
        assert_eq!(super::super::socket::file_id(&b).unwrap(), id);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_drive_and_a_relative_folder_have_free_room() {
        let mut root = std::env::var_os("SystemDrive").unwrap();
        root.push("\\");
        assert!(free_bytes_at(Path::new(&root)).unwrap() > 0);
        assert!(free_bytes_at(Path::new(".")).unwrap() > 0);
    }

    #[test]
    fn a_file_marked_offline_is_online_only() {
        let dir = temp_dir("offline");
        let path = dir.join("曲.wav");
        std::fs::write(&path, b"x").unwrap();
        assert!(!online_only(&std::fs::metadata(&path).unwrap()));
        let out = Command::new("attrib")
            .arg("+O")
            .arg(&path)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(online_only(&std::fs::metadata(&path).unwrap()));
        let entry = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap();
        assert!(
            online_only(&entry.metadata().unwrap()),
            "from the folder's list"
        );
        Command::new("attrib")
            .arg("-O")
            .arg(&path)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_junction_in_place_of_the_folder_is_not_followed() {
        let dir = temp_dir("junction");
        let (target, link) = (dir.join("target"), dir.join("link"));
        std::fs::create_dir(&target).unwrap();
        let out = (Command::new("cmd"))
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!private_dir(&link, crate::user::id()).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }
}
