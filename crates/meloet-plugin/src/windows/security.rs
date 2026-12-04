//! The security of the objects that have a name here (the pipe of a channel, the semaphores of
//! a mapping's wakes): this user owns them and is the only one let in, with every right. A
//! name alone would let any process of the session that knows it open them.

use std::io;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::wide;

/// A descriptor made once for the process and never freed.
struct Descriptor(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor's memory is never written or freed after it is made.
unsafe impl Send for Descriptor {}
unsafe impl Sync for Descriptor {}

/// The attributes to make an object with: only this user, and no child inherits the handle.
/// They point at a descriptor that lives as long as the process.
pub(crate) fn only_this_user() -> io::Result<SECURITY_ATTRIBUTES> {
    static MADE: OnceLock<Result<Descriptor, i32>> = OnceLock::new();
    let made = MADE.get_or_init(|| descriptor().map_err(|e| e.raw_os_error().unwrap_or(0)));
    match made {
        Ok(descriptor) => Ok(SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        }),
        Err(code) => Err(io::Error::from_raw_os_error(*code)),
    }
}

fn descriptor() -> io::Result<Descriptor> {
    let user = user_sid_text()?;
    let sddl = wide(&format!("O:{user}D:P(A;;GA;;;{user})"));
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

/// `S-1-5-21-…` of the user this process runs as.
fn user_sid_text() -> io::Result<String> {
    let mut token = null_mut();
    // SAFETY: the pseudo handle of this process needs no closing; `token` is writable.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut len = 0u32;
    // SAFETY: a size query: no buffer, `len` is writable. It fails, saying the size.
    unsafe { GetTokenInformation(token, TokenUser, null_mut(), 0, &mut len) };
    // u64s: TOKEN_USER holds a pointer, so the buffer is aligned for one.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: `buffer` holds at least `len` writable bytes.
    let read =
        unsafe { GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), len, &mut len) };
    let failed = io::Error::last_os_error();
    // SAFETY: the token opened above, closed once.
    unsafe { CloseHandle(token) };
    if read == 0 {
        return Err(failed);
    }
    let mut text = null_mut();
    // SAFETY: on success the buffer starts with a TOKEN_USER whose SID is inside the buffer;
    // `text` is writable.
    let turned = unsafe {
        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        ConvertSidToStringSidW(user.User.Sid, &mut text)
    };
    if turned == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `text` is a NUL-terminated wide string made by LocalAlloc, read and then freed
    // once.
    unsafe {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let made = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        Ok(made)
    }
}

/// The attributes of an object nobody opens by a name: this process's default security, and
/// no child inherits the handle.
pub(crate) const UNNAMED: *const SECURITY_ATTRIBUTES = null();
