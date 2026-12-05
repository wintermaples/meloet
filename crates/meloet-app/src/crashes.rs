//! The rule for a page whose process keeps ending, the same on every OS: the page is loaded
//! again after each end, until it has ended more than `CRASH_LIMIT` times within
//! `CRASH_WINDOW`; then it is left alone for `CRASH_WINDOW` (`linux/webprocess.rs`,
//! `windows/webprocess.rs`).

use std::time::{Duration, Instant};

pub const CRASH_LIMIT: usize = 3;
pub const CRASH_WINDOW: Duration = Duration::from_secs(30);

/// When the page's process ended, within the last `CRASH_WINDOW`.
pub struct Crashes(Vec<Instant>);

impl Crashes {
    pub const fn new() -> Crashes {
        Crashes(Vec::new())
    }

    /// Counts an end at `now`. Whether the page is loaded again.
    pub fn count(&mut self, now: Instant) -> bool {
        self.0.retain(|t| now.duration_since(*t) < CRASH_WINDOW);
        self.0.push(now);
        self.0.len() <= CRASH_LIMIT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fourth_end_within_30_s_is_not_loaded_again() {
        let s = Duration::from_secs(1);
        let start = Instant::now();
        let mut crashes = Crashes::new();
        assert!(crashes.count(start));
        assert!(crashes.count(start + s));
        assert!(crashes.count(start + 2 * s));
        assert!(!crashes.count(start + 29 * s), "4 within 30 s");
        assert!(
            !crashes.count(start + 30 * s),
            "the first has gone, 4 are left"
        );
        assert!(crashes.count(start + 60 * s), "30 s after the last end");
    }

    #[test]
    fn ends_far_apart_are_always_loaded_again() {
        let start = Instant::now();
        let mut crashes = Crashes::new();
        for i in 0..10 {
            assert!(
                crashes.count(start + Duration::from_secs(11 * i)),
                "end {i}"
            );
        }
    }

    #[test]
    fn ends_at_the_same_moment_count_each() {
        let now = Instant::now();
        let mut crashes = Crashes::new();
        let again: Vec<bool> = (0..5).map(|_| crashes.count(now)).collect();
        assert_eq!(again, [true, true, true, false, false]);
    }
}
