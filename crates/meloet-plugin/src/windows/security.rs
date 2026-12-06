//! The security of the objects that have a name here (the pipe of a channel, the semaphores of
//! a mapping's wakes): this user owns them and is the only one let in, with every right
//! ([`only_this_user`]). A name alone would let any process of the session that knows it open
//! them.

use std::ptr::null;

use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;

pub(crate) use meloet_os::user::only_this_user;

/// The attributes of an object nobody opens by a name: this process's default security, and
/// no child inherits the handle.
pub(crate) const UNNAMED: *const SECURITY_ATTRIBUTES = null();
