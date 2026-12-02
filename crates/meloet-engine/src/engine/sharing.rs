//! When the workers of the crew take part in a block (docs/architecture.md 27-41).
//!
//! While the tracks' work is small the audio thread does it alone: waking threads costs, more
//! cores draw more power, and every thread more is one more that can be late. The work is
//! shared out once it is over a quarter of a block, and done alone again once it has been
//! under 15 % for a second. A worker that keeps the audio thread waiting makes a block late;
//! after three late blocks within a second the audio thread works alone for a while, longer
//! each time. A worker that sleeps for a plugin's answer does not keep it waiting in that
//! sense (alone, the audio thread would sleep for the same answers one after another): that
//! time is taken out of the wait before it comes here (`Ran::excused_ns`).
//!
//! With the `dev-hooks` feature, `MELOET_ENGINE_SHARE=always` makes every engine share every
//! block, as [`Sharing::always`] does: for tests of the whole app with the workers at work.

/// The tracks' work is shared out when it is over this part of a block's length.
const SHARE_OVER: f64 = 0.25;
/// And done alone again when it has stayed under this part for [`ALONE_AFTER_S`].
const ALONE_UNDER: f64 = 0.15;
const ALONE_AFTER_S: f64 = 1.0;
/// As many threads as give each about this part of a block to work for.
const A_THREAD: f64 = 0.30;
/// How much of the newest block is in the smoothed work.
const SMOOTH: f64 = 0.125;
/// A block is late when the audio thread waited for workers for more than this part of it,
/// not counting the time a worker slept for a plugin's answer.
const LATE_OVER: f64 = 0.10;
/// This many late blocks within [`LATE_WITHIN_S`] send the workers off for a while.
const LATE_BLOCKS: usize = 3;
const LATE_WITHIN_S: f64 = 1.0;
/// For how long, the first time and at most: doubled each time, and the first again once
/// [`PAUSE_MOST_S`] have gone by without one.
const PAUSE_FIRST_S: u32 = 5;
const PAUSE_MOST_S: u32 = 60;
#[cfg(feature = "dev-hooks")]
const SHARE_ENV: &str = "MELOET_ENGINE_SHARE";

/// What a block came to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Done {
    /// The audio thread waited long for workers in this block.
    pub late: bool,
    /// The workers are sent off from the next block on.
    pub backed_off: bool,
}

pub(super) struct Sharing {
    /// The workers take part in every block (an export, tests that compare).
    always: bool,
    shared: bool,
    /// The tracks' work of a block, smoothed, in nanoseconds.
    work_ns: f64,
    /// Frames the work has been under [`ALONE_UNDER`] without a break.
    under: u64,
    /// The frames the late blocks before the newest one began on, oldest first.
    late_at: [Option<u64>; LATE_BLOCKS - 1],
    /// The workers are off until this frame.
    pause_until: u64,
    /// How long the next pause is, in seconds.
    pause_s: u32,
    /// How long the latest pause was, in seconds; 0 before the first.
    last_pause_s: u32,
}

impl Sharing {
    pub fn new() -> Sharing {
        #[cfg(feature = "dev-hooks")]
        let always = std::env::var(SHARE_ENV).is_ok_and(|v| v == "always");
        #[cfg(not(feature = "dev-hooks"))]
        let always = false;
        Sharing {
            always,
            shared: false,
            work_ns: 0.0,
            under: 0,
            late_at: [None; LATE_BLOCKS - 1],
            pause_until: 0,
            pause_s: PAUSE_FIRST_S,
            last_pause_s: 0,
        }
    }

    /// How long the workers were sent off for the latest time, in seconds; 0 before the
    /// first.
    pub fn last_pause_s(&self) -> u32 {
        self.last_pause_s
    }

    pub fn always(&mut self) {
        self.always = true;
    }

    /// How many workers are to take part in the block that begins on frame `now` and is
    /// `block_ns` long, of the `fit` that can: 0 for the audio thread alone.
    pub fn workers(&self, now: u64, block_ns: f64, fit: usize) -> usize {
        if fit == 0 {
            return 0;
        }
        if self.always {
            return fit;
        }
        if !self.shared || now < self.pause_until || block_ns <= 0.0 {
            return 0;
        }
        let threads = (self.work_ns / (A_THREAD * block_ns)).ceil() as usize;
        threads.saturating_sub(1).clamp(1, fit)
    }

    /// After the block of `frames` frames at `rate` that began on frame `now`: the tracks'
    /// work in it took `work_ns` (added up over the threads), and the audio thread waited
    /// `waited_ns` for workers that were not asleep for a plugin's answer.
    pub fn done(
        &mut self,
        now: u64,
        frames: usize,
        rate: f64,
        work_ns: u64,
        waited_ns: u64,
    ) -> Done {
        if frames == 0 || rate <= 0.0 {
            return Done::default();
        }
        let block_ns = frames as f64 / rate * 1e9;
        self.work_ns += (work_ns as f64 - self.work_ns) * SMOOTH;
        if !self.shared {
            if self.work_ns > SHARE_OVER * block_ns {
                self.shared = true;
                self.under = 0;
            }
        } else if self.work_ns < ALONE_UNDER * block_ns {
            self.under += frames as u64;
            if self.under as f64 >= ALONE_AFTER_S * rate {
                self.shared = false;
            }
        } else {
            self.under = 0;
        }
        let end = now + frames as u64;
        if end as f64 >= self.pause_until as f64 + f64::from(PAUSE_MOST_S) * rate {
            self.pause_s = PAUSE_FIRST_S;
        }
        let late = waited_ns as f64 > LATE_OVER * block_ns;
        if !late || self.always {
            return Done {
                late,
                backed_off: false,
            };
        }
        let backed_off =
            (self.late_at[0]).is_some_and(|first| (now - first) as f64 <= LATE_WITHIN_S * rate);
        if backed_off {
            self.late_at = [None; LATE_BLOCKS - 1];
            self.pause_until = end + (f64::from(self.pause_s) * rate) as u64;
            self.last_pause_s = self.pause_s;
            self.pause_s = (self.pause_s * 2).min(PAUSE_MOST_S);
        } else {
            self.late_at.rotate_left(1);
            self.late_at[LATE_BLOCKS - 2] = Some(now);
        }
        Done { late, backed_off }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;
    const BLOCK: usize = 256;
    /// 5.333 ms.
    const BLOCK_NS: f64 = BLOCK as f64 / RATE * 1e9;

    /// Blocks one after another.
    struct Stream {
        sharing: Sharing,
        now: u64,
    }

    impl Stream {
        fn new() -> Stream {
            Stream {
                sharing: Sharing::new(),
                now: 0,
            }
        }

        /// One block whose work is `work` of its length and that waited `waited` of it; the
        /// workers that took part in it, and what it came to.
        fn block(&mut self, work: f64, waited: f64) -> (usize, Done) {
            let workers = self.sharing.workers(self.now, BLOCK_NS, 5);
            let (work, waited) = ((work * BLOCK_NS) as u64, (waited * BLOCK_NS) as u64);
            let done = self.sharing.done(self.now, BLOCK, RATE, work, waited);
            self.now += BLOCK as u64;
            (workers, done)
        }

        fn seconds(&mut self, seconds: f64, work: f64) -> Vec<usize> {
            let blocks = (seconds * RATE / BLOCK as f64).ceil() as usize;
            (0..blocks).map(|_| self.block(work, 0.0).0).collect()
        }
    }

    #[test]
    fn a_small_song_stays_on_one_thread() {
        let mut stream = Stream::new();
        assert!(stream.seconds(3.0, 0.24).iter().all(|w| *w == 0));
        // One heavy block in a light song is smoothed away.
        assert!(stream.seconds(1.0, 0.10).iter().all(|w| *w == 0));
        stream.block(0.9, 0.0);
        assert!(stream.seconds(1.0, 0.10).iter().all(|w| *w == 0));
    }

    #[test]
    fn a_dense_song_is_shared_out_among_as_many_as_it_needs() {
        let mut stream = Stream::new();
        let workers = stream.seconds(1.0, 0.5);
        assert_eq!(workers[0], 0);
        // 50 % of a block: two threads of 30 % each.
        assert_eq!(workers.last(), Some(&1));
        let workers = stream.seconds(1.0, 1.4);
        // 140 %: five threads.
        assert_eq!(workers.last(), Some(&4));
        let workers = stream.seconds(1.0, 5.0);
        assert_eq!(workers.last(), Some(&5), "never more than can");
        assert_eq!(Sharing::new().workers(0, BLOCK_NS, 0), 0);
    }

    #[test]
    fn the_border_does_not_flap() {
        let mut stream = Stream::new();
        stream.seconds(1.0, 0.3);
        // Between the two borders it stays as it is, however long.
        assert!(stream.seconds(5.0, 0.2).iter().all(|w| *w == 1));
        // Under the lower one for less than a second, with a break: still shared.
        stream.seconds(0.9, 0.1);
        stream.seconds(0.1, 0.2);
        assert!(stream.seconds(0.9, 0.1).iter().all(|w| *w == 1));
        // For a whole second: alone again, and stays so between the borders.
        let workers = stream.seconds(1.0, 0.1);
        assert_eq!(workers.last(), Some(&0));
        assert!(stream.seconds(5.0, 0.2).iter().all(|w| *w == 0));
    }

    #[test]
    fn three_late_blocks_in_a_second_send_the_workers_off_for_longer_each_time() {
        let mut stream = Stream::new();
        stream.seconds(1.0, 0.6);
        let late = Done {
            late: true,
            backed_off: false,
        };
        // Two late blocks, and a third more than a second after the first: no pause.
        assert_eq!(stream.block(0.6, 0.2).1, late);
        stream.seconds(0.5, 0.6);
        assert_eq!(stream.block(0.6, 0.2).1, late);
        stream.seconds(0.6, 0.6);
        assert_eq!(stream.block(0.6, 0.2).1, late);
        // A wait of a tenth of a block or less is not late.
        assert_eq!(stream.block(0.6, 0.09).1, Done::default());
        stream.seconds(1.5, 0.6);
        // Three in a row, again and again: the pause doubles up to a minute.
        let mut pauses = Vec::new();
        for _ in 0..6 {
            assert_eq!(stream.block(0.6, 0.2), (1, late));
            assert_eq!(stream.block(0.6, 0.2), (1, late));
            let (_, done) = stream.block(0.6, 0.2);
            assert!(done.late && done.backed_off);
            let told = stream.sharing.last_pause_s();
            let mut alone = 0;
            while stream.block(0.6, 0.0).0 == 0 {
                alone += 1;
                assert!(alone < 20_000, "the workers never came back");
            }
            pauses.push((alone as f64 * BLOCK as f64 / RATE).round() as u32);
            assert_eq!(pauses.last(), Some(&told));
        }
        assert_eq!(pauses, [5, 10, 20, 40, 60, 60]);
        // A minute without one: the next pause is the first again.
        stream.seconds(61.0, 0.6);
        for _ in 0..3 {
            stream.block(0.6, 0.2);
        }
        let alone = stream.seconds(20.0, 0.6);
        let pause = alone.iter().take_while(|w| **w == 0).count();
        assert_eq!((pause as f64 * BLOCK as f64 / RATE).round() as u32, 5);
    }

    #[test]
    fn workers_that_always_take_part_are_never_sent_off() {
        let mut stream = Stream::new();
        stream.sharing.always();
        for _ in 0..10 {
            let (workers, done) = stream.block(0.0, 0.5);
            assert_eq!(workers, 5);
            assert!(done.late && !done.backed_off);
        }
    }
}
