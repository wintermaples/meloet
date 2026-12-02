// The performance counter: the same for every process of the PC.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryPerformanceCounter(count: *mut i64) -> i32;
    fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
}

#[inline]
pub(crate) fn monotonic_ns() -> u64 {
    let (mut count, mut frequency) = (0i64, 0i64);
    // SAFETY: both point at live i64s, which the calls only write. They cannot fail on the
    // Windows versions Rust runs on.
    unsafe {
        QueryPerformanceCounter(&mut count);
        QueryPerformanceFrequency(&mut frequency);
    }
    (count.max(0) as u128 * 1_000_000_000 / frequency.max(1) as u128) as u64
}
