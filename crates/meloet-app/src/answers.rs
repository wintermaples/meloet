//! Whether the page answers, and what closing the window comes to when it does not, the same on
//! every OS (`linux/webprocess.rs`, `windows/webprocess.rs`). Closing the window asks the page
//! about unsaved changes; with no page to ask, meloet writes the recovery file and ends without
//! asking, as when the PC ends (`crate::end_without_asking`).

use std::time::Duration;

/// A page that has not answered this long counts as gone.
pub const SILENT_GONE: Duration = Duration::from_secs(5);

/// Whether there is no page that could answer: it is not loaded again any more (`gave_up`), or
/// what it was asked at `silent_since_us` (0: nothing waits for its answer) has waited
/// `SILENT_GONE` at `now_us`, both on the same clock of microseconds.
pub fn page_gone(gave_up: bool, silent_since_us: u64, now_us: u64) -> bool {
    gave_up
        || (silent_since_us != 0
            && now_us.saturating_sub(silent_since_us) >= SILENT_GONE.as_micros() as u64)
}

/// A close of the window that asked the page, looked at again until it is settled.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// The page answered a question asked after the close: it has the close's question too.
    Asked,
    /// No page answers: the recovery file is written and meloet ends without asking.
    End,
    /// Neither yet: look again.
    Wait,
}

/// What a close at `closed_us` comes to at `now_us`: [`page_gone`] of `gave_up` and
/// `silent_since_us` ends meloet; an answer to a question asked at `answered_us`, after the
/// close, settles it (0: the page has not answered since it began to load). Such a page is never
/// silent (`silent_since_us` stays 0), so a close then only waits.
#[cfg(any(windows, test))]
pub fn closing(
    gave_up: bool,
    silent_since_us: u64,
    answered_us: u64,
    closed_us: u64,
    now_us: u64,
) -> Closing {
    if page_gone(gave_up, silent_since_us, now_us) {
        Closing::End
    } else if answered_us > closed_us {
        Closing::Asked
    } else {
        Closing::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    #[test]
    fn a_page_is_gone_once_given_up_or_silent_for_a_while() {
        assert!(!page_gone(false, 0, 100 * S), "it answers");
        assert!(page_gone(true, 0, 100 * S), "not loaded again");
        assert!(!page_gone(false, 98 * S, 100 * S), "silent for a moment");
        assert!(page_gone(false, 95 * S, 100 * S));
        assert!(
            !page_gone(false, 101 * S, 100 * S),
            "a clock read before the silence"
        );
    }

    #[test]
    fn a_close_while_the_page_answers_is_left_to_the_page() {
        // Closed at 100 s; the question of 99 s was answered, the one of 101 s is.
        let closed = 100 * S;
        assert_eq!(closing(false, 0, 99 * S, closed, closed), Closing::Wait);
        assert_eq!(
            closing(false, 101 * S, 99 * S, closed, 101 * S),
            Closing::Wait,
            "asked, not answered yet"
        );
        assert_eq!(closing(false, 0, 101 * S, closed, 102 * S), Closing::Asked);
        assert_eq!(
            closing(false, 0, closed, closed, 101 * S),
            Closing::Wait,
            "a question asked with the close may have been answered before it"
        );
    }

    #[test]
    fn a_close_ends_meloet_once_the_page_has_not_answered_for_5_s() {
        // The page answered what was asked at 99 s; asked again at 100 s, it never answers.
        let (answered, asked) = (99 * S, 100 * S);
        assert_eq!(
            closing(false, asked, answered, 101 * S, 101 * S),
            Closing::Wait
        );
        assert_eq!(
            closing(false, asked, answered, 101 * S, 104 * S),
            Closing::Wait
        );
        assert_eq!(
            closing(false, asked, answered, 101 * S, 105 * S),
            Closing::End
        );
        // Closed long after it went silent: at once.
        assert_eq!(
            closing(false, asked, answered, 160 * S, 160 * S),
            Closing::End
        );
        assert_eq!(closing(true, 0, answered, 101 * S, 101 * S), Closing::End);
    }

    #[test]
    fn a_close_before_the_page_ever_answered_only_waits() {
        for now in [0, S, 30 * S, 3600 * S] {
            assert_eq!(closing(false, 0, 0, 0, now), Closing::Wait, "{now}");
            assert_eq!(closing(false, 0, 0, S, now), Closing::Wait, "{now}");
        }
    }
}
