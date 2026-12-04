//! The process heap (Rust's allocator and the C runtime's malloc both take from it), and what
//! Windows says of this process.

use windows_sys::Win32::System::Memory::{GetProcessHeap, HEAP_SUMMARY, HeapSummary};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use crate::memory::MallocCounts;

/// The heap gives free blocks back to Windows by itself (tried: of 96 MB freed in blocks of
/// 96 KB, 6.6 MB stayed committed).
pub(crate) fn trim() {}

/// In use and free come from the heap's summary; big blocks are not told apart there, so
/// `mapped` is 0 (they are counted in `in_use`).
pub(crate) fn malloc_counts() -> Option<MallocCounts> {
    let mut summary = HEAP_SUMMARY {
        cb: size_of::<HEAP_SUMMARY>() as u32,
        ..Default::default()
    };
    // SAFETY: the process heap lives as long as the process; `summary` is writable and says
    // its size.
    if unsafe { HeapSummary(GetProcessHeap(), 0, &mut summary) } == 0 {
        return None;
    }
    Some(MallocCounts {
        in_use: summary.cbAllocated,
        free: summary.cbCommitted.saturating_sub(summary.cbAllocated),
        mapped: 0,
    })
}

/// The working set: what of this process is in RAM now.
pub(crate) fn resident_bytes() -> Option<u64> {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: the pseudo handle of this process needs no closing; `counters` is writable and
    // as large as said.
    let read = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    (read != 0).then_some(counters.WorkingSetSize as u64)
}
