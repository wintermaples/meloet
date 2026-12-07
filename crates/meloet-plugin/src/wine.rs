//! Windows plugins on Linux: meloet's own Windows host process (`meloet-plughost.exe`) run
//! under Wine as one more kind of child (docs/architecture.md 20-17).
//!
//! Only the four places where meloet on Linux meets the child inside Wine differ from a
//! native host process: the shared memory (a memfd opened by the child through
//! `Z:\proc\<pid>\fd\<n>`), the wakes (named pipes, FIFOs, whose bytes are tokens), the
//! control socket (the child's standard input, read and written by threads of its own on the
//! Wine side) and the real-time priority of the child's audio threads (given by meloet).
//!
//! - On Linux (meloet's side): [`promote_audio_threads`], [`sweep_stale`].
//! - On Windows (the child's side): [`is_wine`], [`wine_version`], [`unix_path`].

#[cfg(target_os = "linux")]
pub use crate::linux::wine::fifo::sweep_stale;
#[cfg(target_os = "linux")]
pub use crate::linux::wine::rt::{Promoted, promote_audio_threads};

#[cfg(windows)]
pub use crate::windows::wine::{has_unix_paths, is_wine, unix_path, wine_version};
