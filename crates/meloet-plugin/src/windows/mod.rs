mod channel;
mod crt;
pub(crate) mod launch;
pub(crate) mod places;
pub(crate) mod presets;
mod security;
pub(crate) mod shm;
pub(crate) mod wake;

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

use windows_sys::Win32::System::Threading::INFINITE;

/// What the names of the objects one process makes here differ by: no two of them are alike in
/// this process, and with its id in none of another process that runs now.
#[derive(Clone, Copy)]
pub(crate) struct Tag {
    pub(crate) pid: u32,
    pub(crate) serial: u32,
    /// The clock when it was made: a process id is given again after its process ended.
    pub(crate) stamp: u64,
}

impl Tag {
    pub(crate) fn new() -> Tag {
        static SERIAL: AtomicU32 = AtomicU32::new(0);
        Tag {
            pid: std::process::id(),
            serial: SERIAL.fetch_add(1, Relaxed),
            stamp: meloet_os::clock::monotonic_ns(),
        }
    }

    /// `meloet-plughost-<pid>-<serial>-<stamp>`, in hex.
    pub(crate) fn text(&self) -> String {
        format!(
            "meloet-plughost-{:x}-{:x}-{:x}",
            self.pid, self.serial, self.stamp
        )
    }
}

/// A NUL-terminated wide string.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A time limit in the milliseconds a wait takes, rounded up and never without an end.
pub(crate) fn wait_ms(limit: Duration) -> u32 {
    let ms = limit.as_nanos().div_ceil(1_000_000);
    ms.min(u128::from(INFINITE - 1)) as u32
}
pub(crate) mod wine;
