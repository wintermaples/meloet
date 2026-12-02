//! glibc's malloc, and what the kernel says of this process.

use crate::memory::MallocCounts;

pub(crate) fn trim() {
    #[cfg(target_env = "gnu")]
    // SAFETY: malloc_trim takes no pointers and is safe to call from any thread.
    unsafe {
        libc::malloc_trim(0);
    }
}

pub(crate) fn malloc_counts() -> Option<MallocCounts> {
    #[cfg(target_env = "gnu")]
    {
        // SAFETY: mallinfo2 takes nothing and returns a plain struct.
        let info = unsafe { libc::mallinfo2() };
        Some(MallocCounts {
            in_use: info.uordblks + info.hblkhd,
            free: info.fordblks,
            mapped: info.hblkhd,
        })
    }
    #[cfg(not(target_env = "gnu"))]
    None
}

pub(crate) fn resident_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|kb| kb.parse::<u64>().ok())?;
    Some(kb * 1024)
}
