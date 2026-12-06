use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT, SE_KERNEL_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TOKEN_USER, TokenIntegrityLevel, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::WRITE_OWNER;
use windows_sys::Win32::System::SystemServices::SECURITY_MANDATORY_MEDIUM_RID;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// 32 bits of this user's SID ([`digest`]); `u32::MAX` when it cannot be read.
pub(crate) fn id() -> u32 {
    sid().map_or(u32::MAX, digest)
}

/// The SID of the user this process runs as (the process token's user), as bytes.
pub(crate) fn sid() -> Option<&'static [u8]> {
    static SID: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    SID.get_or_init(read_sid).as_deref()
}

/// `S-1-5-21-…` of this user's SID.
pub(crate) fn sid_text() -> Option<&'static str> {
    static TEXT: OnceLock<Option<String>> = OnceLock::new();
    TEXT.get_or_init(|| text_of(sid()?).ok()).as_deref()
}

/// The text of a whole SID (`S-1-5-21-…`); an error when `sid` is not one.
pub(crate) fn text_of(sid: &[u8]) -> io::Result<String> {
    let whole = (sid.get(1)).is_some_and(|&count| sid.len() == 8 + 4 * usize::from(count));
    // SAFETY: IsValidSid reads the head only, which a whole slice holds.
    if !whole || unsafe { IsValidSid(sid.as_ptr() as PSID) } == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a whole SID",
        ));
    }
    let mut text = null_mut();
    // SAFETY: `sid` is a whole SID, as checked; `text` is writable and freed below.
    if unsafe { ConvertSidToStringSidW(sid.as_ptr() as PSID, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success `text` is a NUL-terminated wide string made by LocalAlloc, read
    // before it is freed once.
    unsafe {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let made = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        Ok(made)
    }
}

/// The SID of a token's user, as bytes.
pub(crate) fn token_sid(token: BorrowedHandle<'_>) -> io::Result<Vec<u8>> {
    let token = token.as_raw_handle();
    let mut len = 0u32;
    // SAFETY: a size query: no buffer, `len` is writable. It fails, saying the size.
    unsafe { GetTokenInformation(token, TokenUser, null_mut(), 0, &mut len) };
    // u64s: TOKEN_USER holds a pointer, so the buffer is aligned for one.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: `buffer` holds at least `len` writable bytes.
    let read =
        unsafe { GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), len, &mut len) };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success the buffer starts with a TOKEN_USER whose SID is in the buffer.
    unsafe {
        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        bytes_of(user.User.Sid)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| io::Error::other("the token has no valid user SID"))
    }
}

/// The integrity level of a token: the one part after `S-1-16-` of its label (`0x2000` medium,
/// `0x1000` low).
pub(crate) fn level_of(token: BorrowedHandle<'_>) -> io::Result<u32> {
    // A TOKEN_MANDATORY_LABEL and its SID, in u64s for the pointer it holds.
    let mut buffer = [0u64; 8];
    let mut len = 0u32;
    // SAFETY: `buffer` holds as many writable bytes as said; `len` is writable.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenIntegrityLevel,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut len,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success the buffer starts with a TOKEN_MANDATORY_LABEL whose SID is in it.
    let label = unsafe { &*(buffer.as_ptr() as *const TOKEN_MANDATORY_LABEL) };
    // SAFETY: the SID is inside the buffer, which lives while it is read.
    match unsafe { bytes_of(label.Label.Sid) } {
        Some(&[1, 1, 0, 0, 0, 0, 0, 16, a, b, c, d]) => Ok(u32::from_le_bytes([a, b, c, d])),
        _ => Err(io::Error::other("not an integrity level")),
    }
}

/// Makes this user the owner of what is at `path` (a link itself, not followed).
pub(crate) fn own(path: &Path) -> io::Result<()> {
    let me = sid().ok_or_else(|| io::Error::other("this user's SID cannot be read"))?;
    let handle = crate::imp::fs::open_no_follow(&crate::imp::fs::verbatim(path)?, WRITE_OWNER)?;
    // SAFETY: a live handle opened to change its owner; the SID is read, never written.
    let set = unsafe {
        SetSecurityInfo(
            handle.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            me.as_ptr() as PSID,
            null_mut(),
            null(),
            null(),
        )
    };
    match set {
        0 => Ok(()),
        e => Err(io::Error::from_raw_os_error(e as i32)),
    }
}

/// The SID of the owner of a kernel object (a pipe, an event …), as bytes.
pub(crate) fn owner_of(object: BorrowedHandle<'_>) -> io::Result<Vec<u8>> {
    let (mut owner, mut descriptor): (PSID, PSECURITY_DESCRIPTOR) = (null_mut(), null_mut());
    // SAFETY: a live handle; the pointers are writable, and the owner points into
    // `descriptor`, freed below.
    let failed = unsafe {
        GetSecurityInfo(
            object.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if failed != 0 {
        return Err(io::Error::from_raw_os_error(failed as i32));
    }
    // SAFETY: on success `owner` points into `descriptor`, freed once after it is read.
    unsafe {
        let bytes = bytes_of(owner).map(<[u8]>::to_vec);
        LocalFree(descriptor);
        bytes.ok_or_else(|| io::Error::other("the object has no valid owner"))
    }
}

/// A descriptor made once for the process and never freed.
struct Descriptor(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor's memory is never written or freed after it is made.
unsafe impl Send for Descriptor {}
unsafe impl Sync for Descriptor {}

/// The attributes to make a named object with that only this user may open: this user owns
/// it and is the only one let in, with every right (`O:<SID>D:P(A;;GA;;;<SID>)`), and no child
/// inherits the handle. They point at a descriptor that lives as long as the process.
pub(crate) fn only_this_user() -> io::Result<SECURITY_ATTRIBUTES> {
    static MADE: OnceLock<Result<Descriptor, i32>> = OnceLock::new();
    attributes(MADE.get_or_init(|| descriptor(false).map_err(|e| e.raw_os_error().unwrap_or(0))))
}

/// [`only_this_user`], with a mandatory label (`S:(ML;;NWNRNX;;;S-1-16-<level>)`) that refuses
/// a process of a lower integrity level everything, even an open asking for no right. Without
/// one, an object counts as medium and refuses a lower level only what writes. The level is this
/// process's, at most medium: a process may not label an object above its own level, and an
/// object of an elevated process stays open to medium, as one without a label is.
pub(crate) fn only_this_user_not_lower() -> io::Result<SECURITY_ATTRIBUTES> {
    static MADE: OnceLock<Result<Descriptor, i32>> = OnceLock::new();
    attributes(MADE.get_or_init(|| descriptor(true).map_err(|e| e.raw_os_error().unwrap_or(0))))
}

/// The medium integrity level.
const MEDIUM: u32 = SECURITY_MANDATORY_MEDIUM_RID as u32;

fn attributes(made: &Result<Descriptor, i32>) -> io::Result<SECURITY_ATTRIBUTES> {
    match made {
        Ok(descriptor) => Ok(SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        }),
        Err(0) => Err(io::Error::other("this user's SID cannot be read")),
        Err(code) => Err(io::Error::from_raw_os_error(*code)),
    }
}

fn descriptor(label: bool) -> io::Result<Descriptor> {
    let user = sid_text().ok_or_else(|| io::Error::other("this user's SID cannot be read"))?;
    let mut sddl = format!("O:{user}D:P(A;;GA;;;{user})");
    if label {
        let level = level_of(process_token()?.as_handle())?.min(MEDIUM);
        sddl.push_str(&format!("S:(ML;;NWNRNX;;;S-1-16-{level})"));
    }
    let sddl: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
    let mut descriptor = null_mut();
    // SAFETY: `sddl` is NUL-terminated and `descriptor` is writable.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Descriptor(descriptor))
}

/// Opens the token of this process for reading.
fn process_token() -> io::Result<OwnedHandle> {
    let mut token = null_mut();
    // SAFETY: the pseudo handle of this process needs no closing; `token` is writable.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a handle just opened, owned by nothing else.
    Ok(unsafe { OwnedHandle::from_raw_handle(token) })
}

/// A SID as a number: FNV-1a over its bytes, never `u32::MAX`. The same in every process and
/// every run.
pub(crate) fn digest(sid: &[u8]) -> u32 {
    let hash = (sid.iter()).fold(0x811c_9dc5u32, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    hash.min(u32::MAX - 1)
}

/// The bytes of the SID at `sid`, which must stay alive and unchanged while they are used.
///
/// # Safety
/// `sid` is null or points at memory that holds a SID or less than one; it lives for `'a`.
pub(crate) unsafe fn bytes_of<'a>(sid: PSID) -> Option<&'a [u8]> {
    // SAFETY: IsValidSid reads only what a SID's own header says it holds; the length it
    // checked is what GetLengthSid gives.
    unsafe {
        if sid.is_null() || IsValidSid(sid) == 0 {
            return None;
        }
        Some(std::slice::from_raw_parts(
            sid as *const u8,
            GetLengthSid(sid) as usize,
        ))
    }
}

fn read_sid() -> Option<Vec<u8>> {
    token_sid(process_token().ok()?.as_handle()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_is_a_sid_and_its_number_stays() {
        let sid = sid().expect("no SID");
        // Revision 1, and as many sub-authorities as its head says.
        assert_eq!(sid[0], 1);
        assert_eq!(sid.len(), 8 + 4 * usize::from(sid[1]));
        assert_eq!(id(), digest(sid));
        assert_ne!(id(), u32::MAX);
        assert_eq!(id(), crate::user::id());
    }

    #[test]
    fn a_digest_tells_sids_apart_and_is_never_the_no_user_number() {
        let system = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
        let admins = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0];
        assert_ne!(digest(&system), digest(&admins));
        assert_eq!(digest(&system), digest(&system.clone()));
        // FNV-1a of nothing is its offset basis.
        assert_eq!(digest(&[]), 0x811c_9dc5);
        // SAFETY: `system` is a whole SID that lives through the call.
        assert_eq!(
            unsafe { bytes_of(system.as_ptr() as PSID) },
            Some(&system[..])
        );
        // SAFETY: null is allowed.
        assert_eq!(unsafe { bytes_of(std::ptr::null_mut()) }, None);
    }

    #[test]
    fn the_text_of_a_sid_is_given_only_for_a_whole_one() {
        let system = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
        assert_eq!(text_of(&system).unwrap(), "S-1-5-18");
        assert_eq!(text_of(sid().unwrap()).ok().as_deref(), sid_text());
        let mut longer = system.to_vec();
        longer.push(0);
        let mut revision_2 = system;
        revision_2[0] = 2;
        for broken in [&[][..], &[1], &system[..11], &longer, &revision_2] {
            let e = text_of(broken).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{broken:?}");
        }
    }

    #[test]
    fn the_text_of_the_sid_reads_back_as_the_sid() {
        use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;

        let text = sid_text().expect("no SID text");
        assert!(text.starts_with("S-1-"), "{text}");
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let mut back = null_mut();
        // SAFETY: `wide` is NUL-terminated; `back` is writable and freed below.
        assert_ne!(
            unsafe { ConvertStringSidToSidW(wide.as_ptr(), &mut back) },
            0
        );
        // SAFETY: `back` is the SID just made, read and then freed once.
        unsafe {
            assert_eq!(bytes_of(back), sid());
            LocalFree(back);
        }
        assert_eq!(
            token_sid(process_token().unwrap().as_handle()).unwrap(),
            sid().unwrap()
        );
    }

    /// An object made with the attributes is this user's, with one entry in its list: this user.
    #[test]
    fn an_object_made_only_for_this_user_lets_only_this_user_in() {
        use windows_sys::Win32::Security::{
            ACL, ACL_SIZE_INFORMATION, AclSizeInformation, DACL_SECURITY_INFORMATION,
            GetAclInformation,
        };
        use windows_sys::Win32::System::Threading::CreateEventW;

        let attributes = only_this_user().unwrap();
        assert_eq!(attributes.bInheritHandle, 0);
        let name: Vec<u16> = (format!(r"Local\oscrate-only-{}", std::process::id()).encode_utf16())
            .chain([0])
            .collect();
        // SAFETY: the attributes point at a live descriptor; `name` is NUL-terminated.
        let event = unsafe { CreateEventW(&attributes, 1, 0, name.as_ptr()) };
        assert!(!event.is_null(), "{}", io::Error::last_os_error());
        // SAFETY: a handle just made, owned by nothing else.
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        let (mut owner, mut dacl, mut descriptor): (PSID, *mut ACL, _) =
            (null_mut(), null_mut(), null_mut());
        // SAFETY: a live handle this process made, which may read its own security; the
        // pointers are writable and point into `descriptor`, freed below.
        let failed = unsafe {
            GetSecurityInfo(
                event.as_raw_handle(),
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                &mut dacl,
                null_mut(),
                &mut descriptor,
            )
        };
        assert_eq!(failed, 0);
        let mut size = ACL_SIZE_INFORMATION::default();
        // SAFETY: `dacl` points into the live descriptor; `size` is writable.
        unsafe {
            assert_eq!(bytes_of(owner), sid());
            assert_ne!(
                GetAclInformation(
                    dacl,
                    (&mut size as *mut ACL_SIZE_INFORMATION).cast(),
                    size_of::<ACL_SIZE_INFORMATION>() as u32,
                    AclSizeInformation,
                ),
                0
            );
            LocalFree(descriptor);
        }
        assert_eq!(size.AceCount, 1);
        assert_eq!(owner_of(event.as_handle()).ok().as_deref(), sid());
    }

    /// The label is this process's level, at most medium, and refuses a lower level
    /// everything: no write up, no read up, no execute up.
    #[test]
    fn an_object_made_not_lower_has_the_label_of_this_level() {
        use windows_sys::Win32::Security::{
            ACE_HEADER, ACL, GetAce, LABEL_SECURITY_INFORMATION, SYSTEM_MANDATORY_LABEL_ACE,
        };
        use windows_sys::Win32::System::SystemServices::{
            SYSTEM_MANDATORY_LABEL_ACE_TYPE, SYSTEM_MANDATORY_LABEL_NO_EXECUTE_UP,
            SYSTEM_MANDATORY_LABEL_NO_READ_UP, SYSTEM_MANDATORY_LABEL_NO_WRITE_UP,
        };
        use windows_sys::Win32::System::Threading::CreateEventW;

        let level = level_of(process_token().unwrap().as_handle()).unwrap();
        assert!((0x1000..=0x4000).contains(&level), "{level:#x}");
        let attributes = only_this_user_not_lower().unwrap();
        assert_eq!(attributes.bInheritHandle, 0);
        let name = format!(r"Local\oscrate-level-{}", std::process::id());
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: the attributes point at a live descriptor; `name` is NUL-terminated.
        let event = unsafe { CreateEventW(&attributes, 1, 0, name.as_ptr()) };
        assert!(!event.is_null(), "{}", io::Error::last_os_error());
        // SAFETY: a handle just made, owned by nothing else.
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        assert_eq!(owner_of(event.as_handle()).ok().as_deref(), sid());
        let (mut sacl, mut descriptor): (*mut ACL, _) = (null_mut(), null_mut());
        // SAFETY: a live handle this process made, which may read its own label; the pointers
        // are writable and point into `descriptor`, freed below.
        let failed = unsafe {
            GetSecurityInfo(
                event.as_raw_handle(),
                SE_KERNEL_OBJECT,
                LABEL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                null_mut(),
                &mut sacl,
                &mut descriptor,
            )
        };
        assert_eq!(failed, 0);
        assert!(!sacl.is_null());
        let mut ace = null_mut();
        // SAFETY: `sacl` points into the live descriptor; the entry read is inside it; the
        // descriptor is freed once, after.
        let (kind, mask, label) = unsafe {
            assert_eq!((*sacl).AceCount, 1);
            assert_ne!(GetAce(sacl, 0, &mut ace), 0);
            let header = *(ace as *const ACE_HEADER);
            let label = ace as *const SYSTEM_MANDATORY_LABEL_ACE;
            let sid = bytes_of(std::ptr::addr_of!((*label).SidStart) as PSID).map(<[u8]>::to_vec);
            let read = (u32::from(header.AceType), (*label).Mask, sid);
            LocalFree(descriptor);
            read
        };
        assert_eq!(kind, SYSTEM_MANDATORY_LABEL_ACE_TYPE);
        assert_eq!(
            mask,
            SYSTEM_MANDATORY_LABEL_NO_WRITE_UP
                | SYSTEM_MANDATORY_LABEL_NO_READ_UP
                | SYSTEM_MANDATORY_LABEL_NO_EXECUTE_UP
        );
        let expected = level.min(MEDIUM).to_le_bytes();
        let mut medium_at_most = vec![1, 1, 0, 0, 0, 0, 0, 16];
        medium_at_most.extend(expected);
        assert_eq!(label, Some(medium_at_most));
    }

    #[test]
    fn what_this_user_makes_it_owns_again() {
        let dir = std::env::temp_dir().join(format!("oscrate-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.wav");
        std::fs::write(&file, b"x").unwrap();
        own(&file).unwrap();
        own(&dir).unwrap();
        assert_eq!(crate::fs::owner(&file).unwrap(), id());
        assert_eq!(crate::fs::owner(&dir).unwrap(), id());
        assert!(own(&dir.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
