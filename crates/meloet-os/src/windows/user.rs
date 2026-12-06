use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, OWNER_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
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
    let made =
        MADE.get_or_init(|| only_this_user_descriptor().map_err(|e| e.raw_os_error().unwrap_or(0)));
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

fn only_this_user_descriptor() -> io::Result<Descriptor> {
    let user = sid_text().ok_or_else(|| io::Error::other("this user's SID cannot be read"))?;
    let sddl: Vec<u16> = (format!("O:{user}D:P(A;;GA;;;{user})").encode_utf16())
        .chain([0])
        .collect();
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
}
