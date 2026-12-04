use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GENERIC_ALL, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
    DACL_SECURITY_INFORMATION, GetAce, GetAclInformation, GetSecurityDescriptorDacl,
    INHERIT_ONLY_ACE, IsWellKnownSid, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
    WinBuiltinAdministratorsSid, WinCreatorOwnerSid, WinLocalSystemSid,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateDirectoryW, CreateFileW, FILE_ALL_ACCESS,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetDiskFreeSpaceExW, GetFileInformationByHandle, OPEN_EXISTING, READ_CONTROL, WRITE_DAC,
};
use windows_sys::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE, ACCESS_DENIED_CALLBACK_ACE_TYPE,
    ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE, ACCESS_DENIED_OBJECT_ACE_TYPE,
};

use super::user;

/// A folder cannot be opened to be synced; NTFS keeps its renames in its own journal.
pub(crate) fn sync_dir(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Only the read-only mark would carry over; a new file keeps what any new file has.
pub(crate) fn keep_mode(_: &std::fs::File, _: &std::fs::Metadata) {}

pub(crate) fn free_bytes_at(place: &Path) -> io::Result<u64> {
    // An empty path would be the disk of the current folder.
    if place.as_os_str().is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let wide = wide(place)?;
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

/// Only the user, the system and the administrators may enter: what the person's own
/// folders under their profile let in (as root may enter a 0700 folder on Linux). The folder
/// does not take the permissions of the folder it is in, which may let others in (a `TEMP`
/// outside the profile); what is made inside takes these.
const PRIVATE: &str = "D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";

pub(crate) fn private_dir(dir: &Path, uid: u32) -> io::Result<bool> {
    let me = user::sid().ok_or_else(|| io::Error::other("the user of this process is unknown"))?;
    let private = Private::of(me)?;
    let path = wide(dir)?;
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
    // The owner may always read and change who may enter; anyone else is refused at once.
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
    let theirs = user::digest(owner) == uid && (uid != user::id() || owner == me);
    if !theirs {
        return Ok(false);
    }
    // SAFETY: the list is inside `security`'s descriptor, alive until it is dropped.
    if unsafe { lets_others_in(security.dacl, me) } {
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

/// Whether the list lets anyone in but the user `me`, the system, the administrators, the
/// creator of what is made inside, and the app packages (which only narrow what a user may
/// do), or keeps `me` from doing everything. No list lets everyone in.
///
/// # Safety
/// `dacl` is null or a whole access list, alive through the call.
unsafe fn lets_others_in(dacl: *const ACL, me: &[u8]) -> bool {
    if dacl.is_null() {
        return true;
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
        return true;
    }
    let mut mine = false;
    for index in 0..size.AceCount {
        let mut ace = std::ptr::null_mut();
        // SAFETY: `index` is below the count; `ace` then points into the list.
        if unsafe { GetAce(dacl, index, &mut ace) } == 0 {
            return true;
        }
        // SAFETY: every entry starts with its header.
        let header = unsafe { *(ace as *const ACE_HEADER) };
        match u32::from(header.AceType) {
            ACCESS_DENIED_ACE_TYPE
            | ACCESS_DENIED_OBJECT_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => continue,
            ACCESS_ALLOWED_ACE_TYPE => {}
            _ => return true,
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
        let Some(bytes) = (unsafe { user::bytes_of(sid) }) else {
            return true;
        };
        if bytes == me {
            let here = u32::from(header.AceFlags) & INHERIT_ONLY_ACE == 0;
            mine |= here && (mask & FILE_ALL_ACCESS == FILE_ALL_ACCESS || mask & GENERIC_ALL != 0);
            continue;
        }
        let app_package = bytes.get(2..8) == Some(&[0, 0, 0, 0, 0, 15]);
        // SAFETY: `sid` is a valid SID (checked above).
        let known = unsafe {
            [
                WinLocalSystemSid,
                WinBuiltinAdministratorsSid,
                WinCreatorOwnerSid,
            ]
            .iter()
            .any(|&kind| IsWellKnownSid(sid, kind) != 0)
        };
        if !app_package && !known {
            return true;
        }
    }
    !mine
}

/// The security descriptor of [`PRIVATE`] for one user, and its access list.
struct Private {
    descriptor: PSECURITY_DESCRIPTOR,
    dacl: *const ACL,
}

impl Private {
    fn of(user: &[u8]) -> io::Result<Private> {
        let mut text = std::ptr::null_mut();
        // SAFETY: `user` is a whole SID; `text` is writable and freed below.
        if unsafe { ConvertSidToStringSidW(user.as_ptr() as PSID, &mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: on success `text` is a NUL-terminated wide string, read before it is freed.
        let sid = unsafe {
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            sid
        };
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
    // SAFETY: `path` is NUL-terminated; no security attributes, no template.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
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
        let handle = open_no_follow(&wide(path).unwrap(), READ_CONTROL).unwrap();
        let security = Security::of(&handle).unwrap();
        // SAFETY: the list is inside `security`, alive through the call.
        unsafe { lets_others_in(security.dacl, user::sid().unwrap()) }
    }

    fn owner(path: &Path) -> Vec<u8> {
        let handle = open_no_follow(&wide(path).unwrap(), READ_CONTROL).unwrap();
        let security = Security::of(&handle).unwrap();
        // SAFETY: the owner is inside `security`, alive through the call.
        unsafe { user::bytes_of(security.owner) }.unwrap().to_vec()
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
        assert_eq!(owner(&place), user::sid().unwrap());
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
