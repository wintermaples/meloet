use std::sync::OnceLock;

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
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
    let mut token = std::ptr::null_mut();
    // SAFETY: the pseudo handle of this process needs no closing; `token` is writable.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let mut len = 0u32;
    // SAFETY: a size query: no buffer, `len` is writable. It fails, saying the size.
    unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len) };
    // u64s: TOKEN_USER holds a pointer, so the buffer is aligned for one.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: `buffer` holds at least `len` writable bytes.
    let read =
        unsafe { GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), len, &mut len) }
            != 0;
    // SAFETY: the token opened above, closed once.
    unsafe { CloseHandle(token) };
    if !read {
        return None;
    }
    // SAFETY: on success the buffer starts with a TOKEN_USER whose SID is in the buffer.
    unsafe {
        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        bytes_of(user.User.Sid).map(<[u8]>::to_vec)
    }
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
}
