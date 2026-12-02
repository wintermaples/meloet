//! Where a key's time comes from: the sequencer stamps every event with its queue's real time
//! when it arrives, and this maps that stamp to CLOCK_MONOTONIC. The time the MIDI thread woke
//! up to read the event is only the upper bound.

const BUCKET_US: u64 = 10_000_000;
const BUCKETS: usize = 6;

/// How long the thread may sleep before it reads the queue's time again, so that the window
/// does not run empty while no key comes.
pub(crate) const SAMPLE_EVERY_MS: i32 = (BUCKET_US / 1000) as i32;

/// An event read this soon after its stamp, by the queue's own time, was read at once.
const AT_ONCE_US: u64 = 50;

/// What the queue said about one event.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stamp {
    /// The queue's time when the event arrived.
    pub stamp_us: u64,
    /// The queue's time read after the event was read, and the monotonic time read right
    /// after that.
    pub queue_us: u64,
    pub after_us: u64,
}

/// Turns the stamps of the sequencer's queue into CLOCK_MONOTONIC microseconds.
///
/// The queue's time is never ahead of the true time, but when its timer tick is handled late it
/// jumps back by that lateness and stays behind until the next tick. So a monotonic time read
/// after the queue's time, minus the queue's time, is the true offset or larger, however long
/// the read took, and the smallest reading of the last minute is taken as the offset.
///
/// A stamp taken while the queue was behind is early by as much with that offset. Such an event
/// is still right when it is counted back from now, as long as the queue did not jump between
/// the stamp and now, which cannot be seen. An event that the queue says was read at once is
/// counted back from now (a jump of just the size of a late read is rare); any other, the one
/// read late, gets the smallest offset.
#[derive(Debug, Default)]
pub(crate) struct KeyClock {
    /// Per bucket of [`BUCKET_US`]: its number and the smallest offset read in it.
    window: [Option<(u64, i64)>; BUCKETS],
    /// The last time given out. Times never go back.
    last_us: u64,
}

impl KeyClock {
    /// One reading of the queue's time `queue_us`, with the monotonic time `after_us` read
    /// right after it.
    pub(crate) fn sample(&mut self, queue_us: u64, after_us: u64) {
        let offset = after_us as i64 - queue_us as i64;
        let bucket = after_us / BUCKET_US;
        let slot = &mut self.window[(bucket % BUCKETS as u64) as usize];
        *slot = match *slot {
            Some((b, smallest)) if b == bucket => Some((bucket, smallest.min(offset))),
            _ => Some((bucket, offset)),
        };
    }

    /// The smallest offset among the buckets that are still inside the window at `now_us`.
    fn offset(&self, now_us: u64) -> Option<i64> {
        let bucket = now_us / BUCKET_US;
        self.window
            .iter()
            .flatten()
            .filter(|(b, _)| *b + BUCKETS as u64 > bucket)
            .map(|(_, offset)| *offset)
            .min()
    }

    /// The time of an event read at `read_us`: where its stamp is on the monotonic clock, never
    /// later than the read and never before an earlier event's time. Without a stamp it is the
    /// read time.
    pub(crate) fn key_time(&mut self, read_us: u64, stamp: Option<Stamp>) -> u64 {
        let mapped = stamp.and_then(|s| {
            self.sample(s.queue_us, s.after_us);
            match s.queue_us.checked_sub(s.stamp_us) {
                Some(ago) if ago <= AT_ONCE_US => Some(s.after_us.saturating_sub(ago)),
                // Read late, or the queue jumped back since the stamp.
                _ => self
                    .offset(s.after_us)
                    .map(|offset| (s.stamp_us as i64).saturating_add(offset).max(0) as u64),
            }
        });
        let t = mapped.map_or(read_us, |m| m.min(read_us)).max(self.last_us);
        self.last_us = t;
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;
    /// The monotonic clock is this far ahead of the queue in these tests.
    const AHEAD: u64 = 5_000 * S;

    fn clock_at(now: u64) -> KeyClock {
        let mut clock = KeyClock::default();
        clock.sample(now - AHEAD, now);
        clock
    }

    /// An event that arrived at `arrived` and was read `late` after it, with the queue `behind`
    /// at the stamp and `behind_now` at the read.
    fn stamp(arrived: u64, late: u64, behind: u64, behind_now: u64) -> (u64, Option<Stamp>) {
        let read = arrived + late;
        let stamp = Stamp {
            stamp_us: arrived - AHEAD - behind,
            queue_us: read + 1 - AHEAD - behind_now,
            after_us: read + 2,
        };
        (read, Some(stamp))
    }

    #[test]
    fn a_key_read_late_gets_the_time_it_arrived() {
        let now = AHEAD + 100 * S;
        let mut clock = clock_at(now);
        let arrived = now + 30_000;
        let (read, stamp) = stamp(arrived, 2_000, 0, 0);
        assert_eq!(clock.key_time(read, stamp), arrived);
    }

    #[test]
    fn a_key_read_late_after_a_late_tick_gets_the_time_it_arrived() {
        let now = AHEAD + 100 * S;
        let mut clock = clock_at(now);
        let arrived = now + S;
        // The wake-up was 500 µs late and the queue is 328 µs behind by now: counted back from
        // now the key would be 328 µs late.
        let (read, stamp) = stamp(arrived, 500, 0, 328);
        assert_eq!(clock.key_time(read, stamp), arrived);
    }

    #[test]
    fn a_key_read_at_once_is_right_while_the_queue_is_behind() {
        let now = AHEAD + 100 * S;
        let mut clock = clock_at(now);
        let arrived = now + S;
        // With the smallest offset it would be 400 µs early.
        let (read, stamp) = stamp(arrived, 12, 400, 400);
        assert_eq!(clock.key_time(read, stamp), arrived + 1);
    }

    #[test]
    fn a_queue_that_jumped_back_past_the_stamp_is_not_counted_back_from() {
        let now = AHEAD + 100 * S;
        let mut clock = clock_at(now);
        let arrived = now + S;
        let (read, stamp) = stamp(arrived, 300, 0, 350);
        assert!(stamp.unwrap().queue_us < stamp.unwrap().stamp_us);
        assert_eq!(clock.key_time(read, stamp), arrived);
    }

    #[test]
    fn a_key_is_never_later_than_its_read() {
        let now = AHEAD + 100 * S;
        let mut clock = KeyClock::default();
        // The only offset known is 300 µs too large: the queue was behind when it was read.
        clock.sample(now - AHEAD - 300, now);
        let arrived = now + 30_000;
        let (read, stamp) = stamp(arrived, 100, 0, 300);
        assert_eq!(clock.key_time(read, stamp), read);
    }

    #[test]
    fn without_a_stamp_it_is_the_read_time() {
        let now = AHEAD + 100 * S;
        assert_eq!(clock_at(now).key_time(now + 2_000, None), now + 2_000);
    }

    #[test]
    fn a_reading_that_took_long_does_not_make_keys_early() {
        let now = AHEAD + 100 * S;
        let mut clock = clock_at(now);
        // Interrupted for 1 ms between the queue's time and the clock read.
        let t = now + S;
        clock.sample(t - AHEAD, t + 1_000);
        let arrived = now + 2 * S;
        let (read, stamp) = stamp(arrived, 2_000, 0, 0);
        assert_eq!(clock.key_time(read, stamp), arrived);
    }

    #[test]
    fn the_window_forgets_an_old_smallest() {
        let now = AHEAD + 100 * S;
        let mut clock = clock_at(now);
        // Two minutes later the clocks have moved apart by 200 µs.
        let later = now + 120 * S;
        clock.sample(later - AHEAD - 200, later);
        assert_eq!(clock.offset(later), Some(AHEAD as i64 + 200));
        let arrived = later + S;
        let (read, stamp) = stamp(arrived, 2_000, 200, 200);
        assert_eq!(clock.key_time(read, stamp), arrived);
    }

    #[test]
    fn the_window_keeps_the_smallest_of_the_last_buckets() {
        let now = AHEAD + 100 * S;
        let mut clock = clock_at(now);
        for i in 1..BUCKETS as u64 {
            let t = now + i * BUCKET_US;
            clock.sample(t - AHEAD - 300, t);
            assert_eq!(clock.offset(t), Some(AHEAD as i64));
        }
        let t = now + BUCKETS as u64 * BUCKET_US;
        assert_eq!(clock.offset(t), Some(AHEAD as i64 + 300));
        assert_eq!(clock.offset(t + BUCKETS as u64 * BUCKET_US), None);
    }

    #[test]
    fn times_never_go_back() {
        let now = AHEAD + 100 * S;
        let mut clock = clock_at(now);
        let (read, first) = stamp(now + 1_000, 10, 0, 0);
        assert_eq!(clock.key_time(read, first), now + 1_001);
        // Arrived 400 µs before the first key's time but read after it.
        let (read, second) = stamp(now + 601, 500, 0, 0);
        assert_eq!(clock.key_time(read, second), now + 1_001);
    }
}
