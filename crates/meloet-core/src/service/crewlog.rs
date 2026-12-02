//! The log line for the engine going back to its audio thread alone (27-41): the first time
//! in a run, then at most once a minute.

use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct CrewLog {
    /// `EngineMeters::crew_backoffs` as last written to the log.
    told: u64,
    told_at: Option<Instant>,
}

impl CrewLog {
    /// The line to write, from `EngineMeters::crew_backoffs` and `crew_pause_s` read at `now`.
    pub fn read(&mut self, now: Instant, backoffs: u64, pause_s: u32) -> Option<String> {
        if backoffs <= self.told || self.told_at.is_some_and(|at| now - at < EVERY) {
            return None;
        }
        (self.told, self.told_at) = (backoffs, Some(now));
        Some(format!(
            "meloet: tracks back on one thread for {pause_s} s: workers were late ({backoffs})"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_back_off_is_told_then_at_most_once_a_minute() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut log = CrewLog::default();
        assert_eq!(log.read(at(0), 0, 0), None);
        assert_eq!(
            log.read(at(1), 1, 5).as_deref(),
            Some("meloet: tracks back on one thread for 5 s: workers were late (1)")
        );
        assert_eq!(log.read(at(2), 1, 5), None);
        // More within the minute wait for it, and are told together.
        assert_eq!(log.read(at(10), 2, 10), None);
        assert_eq!(log.read(at(30), 3, 20), None);
        assert_eq!(log.read(at(60), 3, 20), None);
        assert_eq!(
            log.read(at(61), 3, 20).as_deref(),
            Some("meloet: tracks back on one thread for 20 s: workers were late (3)")
        );
        // Nothing new: nothing told, however long it has been.
        assert_eq!(log.read(at(600), 3, 20), None);
        assert_eq!(
            log.read(at(601), 4, 5).as_deref(),
            Some("meloet: tracks back on one thread for 5 s: workers were late (4)")
        );
    }
}
