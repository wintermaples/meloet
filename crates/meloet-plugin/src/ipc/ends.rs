//! The two ends of a slot: the engine's (meloet's audio thread, or the worker that renders
//! the slot's track) and the plugin's (an audio thread of the host process).

use std::sync::Arc;
use std::sync::atomic::Ordering::{Acquire, Relaxed, SeqCst};

use meloet_os::clock::monotonic_ns;

use super::ring::{Place, Reader, Writer};
use super::{FromPlugin, Mapping, RawEvent, SlotWords, ToPlugin, Transport};

/// Sleeps until `ready(done)` of the slot or the deadline ([`monotonic_ns`]); false at the
/// deadline. One thread at a slot at a time.
///
/// `engine_waiting` tells the plugin's end that a wake is needed, so it can leave the system
/// call out when nobody sleeps. The order matters on both sides: the sleeper raises
/// `engine_waiting` and then looks at `done` again; the waker ([`answer`]) stores `done` and
/// then looks at `engine_waiting`. One of the two always sees the other.
fn await_answer(
    map: &Mapping,
    slot: u32,
    words: &SlotWords,
    deadline_ns: u64,
    mut ready: impl FnMut(u32) -> bool,
) -> bool {
    loop {
        let seen = words.done.load(SeqCst);
        if ready(seen) {
            return true;
        }
        let now = monotonic_ns();
        if now >= deadline_ns {
            return false;
        }
        words.engine_waiting.store(1, SeqCst);
        if words.done.load(SeqCst) == seen {
            (map.wakes).wait_done(slot, &words.done, seen, deadline_ns - now);
        }
        words.engine_waiting.store(0, SeqCst);
    }
}

/// The other half of [`await_answer`].
fn answer(map: &Mapping, slot: u32, words: &SlotWords, done: u32) {
    words.done.store(done, SeqCst);
    if words.engine_waiting.load(SeqCst) != 0 {
        map.wakes.wake_done(slot, &words.done);
    }
}

fn to_plugin_place(map: &Mapping, base: usize) -> Place<'_> {
    let words = map.slot_words(base);
    let geometry = map.geometry();
    Place {
        head: &words.to_plugin_head,
        tail: &words.to_plugin_tail,
        records: map
            .slot_ptr(base, geometry.ring_to_plugin_at())
            .cast::<RawEvent>(),
        capacity: geometry.to_plugin_events,
    }
}

fn from_plugin_place(map: &Mapping, base: usize) -> Place<'_> {
    let words = map.slot_words(base);
    let geometry = map.geometry();
    Place {
        head: &words.from_plugin_head,
        tail: &words.from_plugin_tail,
        records: map
            .slot_ptr(base, geometry.ring_from_plugin_at())
            .cast::<RawEvent>(),
        capacity: geometry.from_plugin_events,
    }
}

/// Copies `src` into a channel of the slot's input or output; what does not fit is left out.
fn write_channel(map: &Mapping, base: usize, area: usize, channel: usize, src: &[f32]) {
    let geometry = map.geometry();
    if channel >= geometry.channels as usize {
        return;
    }
    let frames = src.len().min(geometry.max_frames as usize);
    let at = area + channel * geometry.max_frames as usize * 4;
    // SAFETY: the channel's `max_frames` f32 lie inside the slot (4-aligned: the slot is
    // 64-aligned and `area` is a multiple of 4), `frames` is no more than that, and `src` is
    // this process's own memory.
    unsafe {
        std::ptr::copy_nonoverlapping(src.as_ptr(), map.slot_ptr(base, at).cast::<f32>(), frames);
    }
}

/// Copies a channel of the slot's input or output into `dst`; the rest of `dst` is zeroed.
fn read_channel(map: &Mapping, base: usize, area: usize, channel: usize, dst: &mut [f32]) {
    let geometry = map.geometry();
    if channel >= geometry.channels as usize {
        dst.fill(0.0);
        return;
    }
    let frames = dst.len().min(geometry.max_frames as usize);
    let at = area + channel * geometry.max_frames as usize * 4;
    // SAFETY: as in `write_channel`. Any bit pattern is a valid f32.
    unsafe {
        std::ptr::copy_nonoverlapping(
            map.slot_ptr(base, at).cast::<f32>().cast_const(),
            dst.as_mut_ptr(),
            frames,
        );
    }
    dst[frames..].fill(0.0);
}

/// A request that one audio thread of the host process has held for this long is a plugin that
/// hangs. Long: plugins do slow work in a block now and then (Surge XT reads a patch with a
/// wavetable in 112 ms on a fast PC), and a plugin taken for dead is killed with its process.
pub const HANG_MS: u32 = 5_000;

/// How often a wait without a time limit looks at the host process.
const LOOK_MS: u32 = 50;

/// The engine's end of a slot. Made on the control side before the plugin is loaded into the
/// slot; everything else here is for the audio thread and neither allocates nor locks. The one
/// call that sleeps is [`EngineEnd::wait`], on the slot's `done`, up to the deadline it is
/// given.
/// The thread may be another from block to block (`&mut self`: never two at once); the ends
/// of other slots of the mapping may be used on other threads at the same time.
///
/// One block:
/// `begin` → `write_input` / `push_event` / `set_transport` → `submit` → `wait` →
/// `read_output` / `pop_event`.
///
/// When `wait` times out, the block has no output, and the next `begin` says false for as
/// long as that answer is missing ([`EngineEnd::overdue`]). Each block after waits for it once
/// more ([`EngineEnd::await_overdue`]). When the answer is missing over two time limits in a
/// row and the host process shows no sign of working towards it (see the module's text), the
/// slot is stopped and is never waited for again ([`EngineEnd::stopped`]), and so is every
/// other slot of the same mapping.
pub struct EngineEnd {
    map: Arc<Mapping>,
    slot: u32,
    base: usize,
    seq: u32,
    frames: u32,
    flags: u32,
    /// `seq` was asked for and has not been seen in `done`.
    pending: bool,
    stopped: bool,
    /// The last time limit that passed without the answer, and the host's count of progress
    /// then.
    seen_deadline_ns: u64,
    seen_progress: u32,
    to_plugin: Writer,
    from_plugin: Reader,
}

impl EngineEnd {
    /// Takes the slot over and empties it: call this before the plugin is loaded into it, and
    /// let the end go after it is unloaded. A thread of the host may still be inside the block
    /// of a plugin let go of late: the blocks are counted on from the last one asked, so that
    /// block is still seen as under way, and nothing more is asked of that plugin.
    pub fn new(map: Arc<Mapping>, slot: u32) -> Result<EngineEnd, super::IpcError> {
        let base = map.slot_base(slot)?;
        let words = map.slot_words(base);
        for word in [
            &words.engine_waiting,
            &words.frames,
            &words.flags,
            &words.to_plugin_head,
            &words.to_plugin_tail,
            &words.from_plugin_head,
            &words.from_plugin_tail,
        ] {
            word.store(0, SeqCst);
        }
        let seq = words.request.load(SeqCst);
        Ok(EngineEnd {
            map,
            slot,
            base,
            seq,
            frames: 0,
            flags: 0,
            pending: false,
            stopped: false,
            seen_deadline_ns: 0,
            seen_progress: 0,
            to_plugin: Writer::default(),
            from_plugin: Reader::default(),
        })
    }

    pub fn slot(&self) -> u32 {
        self.slot
    }

    pub fn max_frames(&self) -> usize {
        self.map.geometry().max_frames as usize
    }

    /// Starts a block of `frames` frames (brought into 1..=max_frames). False when the slot is
    /// stopped, or when the answer to the block before is still missing
    /// ([`EngineEnd::overdue`]): then nothing can be asked of it yet.
    pub fn begin(&mut self, frames: usize) -> bool {
        if self.stopped() {
            self.stopped = true;
            return false;
        }
        if self.pending {
            if self.map.slot_words(self.base).done.load(Acquire) != self.seq {
                return false;
            }
            // The answer came after its block was over. Its output is not used.
            self.pending = false;
        }
        self.frames = frames.clamp(1, self.max_frames()) as u32;
        true
    }

    /// The answer to a block before this one is still missing, and the slot is not stopped.
    pub fn overdue(&self) -> bool {
        self.pending
            && !self.stopped()
            && self.map.slot_words(self.base).done.load(Acquire) != self.seq
    }

    /// What the host process shows of the request that is waited for: for how many
    /// milliseconds a thread has held it, if one took it, and the host's count of progress.
    fn signs(&self) -> (Option<u32>, u32) {
        let words = self.map.slot_words(self.base);
        let held = (words.taken.load(Acquire) == self.seq).then(|| {
            let now_ms = (monotonic_ns() / 1_000_000) as u32;
            // A time from the future is a host that writes nonsense: held for no time.
            let held = now_ms.wrapping_sub(words.taken_ms.load(Acquire));
            if held > u32::MAX / 2 { 0 } else { held }
        });
        (held, self.map.header().progress.load(Acquire))
    }

    /// In a block after one that went without an answer: sleeps until that answer is there
    /// or `deadline_ns`. True when it came; its output is not used, and `begin` starts a new
    /// block. False when it is still missing: then either the slot is stopped, and with it
    /// every slot of the mapping ([`EngineEnd::stopped`]), or the host process is busy and the
    /// answer is waited for again in the next block.
    pub fn await_overdue(&mut self, deadline_ns: u64) -> bool {
        if !self.pending {
            return !self.stopped();
        }
        if self.stopped() {
            self.stopped = true;
            return false;
        }
        let words = self.map.slot_words(self.base);
        let seq = self.seq;
        let block_ns = deadline_ns.saturating_sub(self.seen_deadline_ns);
        // A thread that has held the request for a block and a half is in the middle of
        // something long (a synthesizer reading a patch in its audio callback takes 100 ms and
        // more). The answer's sound is lost anyway; sleeping for it block after block would
        // only make every other track late.
        let long = (self.signs().0)
            .is_some_and(|held_ms| u64::from(held_ms) * 2_000_000 >= block_ns.saturating_mul(3));
        let answered = if long {
            words.done.load(Acquire) == seq
        } else {
            await_answer(&self.map, self.slot, words, deadline_ns, |done| done == seq)
        };
        if answered {
            self.pending = false;
            return true;
        }
        let (held, progress) = self.signs();
        // Held by a thread for longer than any plugin may take for one block: the plugin
        // hangs. Taken by none while the host did nothing at all, not even work inside
        // another plugin: the process is gone or frozen.
        let dead = match held {
            Some(held_ms) => held_ms >= HANG_MS,
            None => {
                let now_ms = (monotonic_ns() / 1_000_000) as u32;
                progress == self.seen_progress && !self.map.inside_a_plugin(now_ms, HANG_MS)
            }
        };
        (self.seen_deadline_ns, self.seen_progress) = (deadline_ns, progress);
        if dead {
            self.stopped = true;
            self.map.mark_stopped();
        }
        false
    }

    /// True once two blocks in a row went without an answer, here or in another slot of the
    /// same mapping. It stays true.
    pub fn stopped(&self) -> bool {
        self.stopped || self.map.is_stopped()
    }

    pub fn write_input(&mut self, channel: usize, samples: &[f32]) {
        let area = self.map.geometry().input_at();
        let n = samples.len().min(self.frames as usize);
        write_channel(&self.map, self.base, area, channel, &samples[..n]);
    }

    pub fn set_transport(&mut self, transport: &Transport) {
        let to = self
            .map
            .slot_ptr(self.base, super::SLOT_WORDS_LEN)
            .cast::<Transport>();
        // SAFETY: the transport's 64 bytes lie inside the slot, 64-aligned. The plugin's end
        // reads them only after `submit`.
        unsafe { to.write_volatile(*transport) };
    }

    /// [`super::block_flags`], for the block being prepared.
    pub fn set_flags(&mut self, flags: u32) {
        self.flags |= flags;
    }

    /// False when the ring is full; the event is lost.
    pub fn push_event(&mut self, event: ToPlugin) -> bool {
        self.to_plugin
            .push(to_plugin_place(&self.map, self.base), event.encode())
    }

    /// Hands the block to the host process and wakes its audio thread if it sleeps.
    pub fn submit(&mut self) {
        if self.stopped() || self.pending {
            return;
        }
        let words = self.map.slot_words(self.base);
        // Wakes left for answers that were seen without a sleep are in the way of the host
        // where they pile up (`Wakes::drain_done`); none can be for the block asked now.
        self.map.wakes.drain_done(self.slot);
        // 0 is "nothing asked yet".
        self.seq = self.seq.wrapping_add(1).max(1);
        words.frames.store(self.frames, Relaxed);
        words.flags.store(std::mem::take(&mut self.flags), Relaxed);
        words.request.store(self.seq, SeqCst);
        self.pending = true;
        let header = self.map.header();
        header.bell.fetch_add(1, SeqCst);
        if header.plugin_waiting.load(SeqCst) != 0 {
            self.map.wakes.wake_bell(&header.bell);
        }
    }

    /// Sleeps until the block is answered or `deadline_ns` ([`monotonic_ns`]). True
    /// when the output is there to read.
    pub fn wait(&mut self, deadline_ns: u64) -> bool {
        if self.stopped() || !self.pending {
            return false;
        }
        let words = self.map.slot_words(self.base);
        let seq = self.seq;
        let answered = await_answer(&self.map, self.slot, words, deadline_ns, |done| done == seq);
        if answered {
            self.pending = false;
        } else {
            (self.seen_deadline_ns, self.seen_progress) = (deadline_ns, self.signs().1);
        }
        answered
    }

    /// As [`EngineEnd::wait`], without a time limit: for an export, where a late answer is
    /// waited for and never passed over (docs/architecture.md 22-11). Sleeps until the block
    /// is answered, however long the host process takes, and looks every [`LOOK_MS`] whether
    /// the answer can still come. It cannot when a thread of the host has held the request
    /// for [`HANG_MS`], when nobody took it while the host did nothing at all for that long,
    /// or when the mapping was marked as stopped (the process ended). Then this is false,
    /// and the slot is stopped with every other slot of the mapping.
    pub fn wait_through(&mut self) -> bool {
        if self.stopped() || !self.pending {
            return false;
        }
        let words = self.map.slot_words(self.base);
        let seq = self.seq;
        let mut still = (self.signs().1, monotonic_ns());
        loop {
            let now = monotonic_ns();
            let look = now + u64::from(LOOK_MS) * 1_000_000;
            if await_answer(&self.map, self.slot, words, look, |done| done == seq) {
                self.pending = false;
                return true;
            }
            if self.map.is_stopped() {
                self.stopped = true;
                return false;
            }
            let (held, progress) = self.signs();
            let dead = match held {
                Some(held_ms) => held_ms >= HANG_MS,
                None => {
                    if progress != still.0 {
                        still = (progress, now);
                    }
                    now.saturating_sub(still.1) >= u64::from(HANG_MS) * 1_000_000
                }
            };
            if dead {
                self.stopped = true;
                self.map.mark_stopped();
                return false;
            }
        }
    }

    /// A block was asked for and its answer has not been taken with `wait`.
    pub fn asked(&self) -> bool {
        self.pending
    }

    /// The answered block's output; frames past the block's length are zeroed.
    pub fn read_output(&self, channel: usize, samples: &mut [f32]) {
        let area = self.map.geometry().output_at();
        let n = samples.len().min(self.frames as usize);
        read_channel(&self.map, self.base, area, channel, &mut samples[..n]);
        samples[n..].fill(0.0);
    }

    /// How often the plugin's ring was at a position no ring can be at and was emptied.
    pub fn garbled(&self) -> u32 {
        self.from_plugin.dropped()
    }

    /// What the plugin said since the last call. Records that are not events are passed over.
    pub fn pop_event(&mut self) -> Option<FromPlugin> {
        let place = from_plugin_place(&self.map, self.base);
        for _ in 0..place.capacity {
            match FromPlugin::decode(self.from_plugin.pop(place)?) {
                Some(event) => return Some(event),
                None => continue,
            }
        }
        None
    }
}

/// One block as the plugin's end sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// 1..=max_frames.
    pub frames: usize,
    /// [`super::block_flags`].
    pub flags: u32,
}

/// The plugin's end of a slot, on the host process's audio thread. Made when a plugin is
/// loaded into the slot (after the engine's end exists).
///
/// One block: `take_request` → `read_input` / `pop_event` / `transport` → the plugin runs →
/// `write_output` / `push_event` → `finish`.
pub struct PluginEnd {
    map: Arc<Mapping>,
    slot: u32,
    base: usize,
    /// The request answered last.
    answered: u32,
    current: u32,
    frames: u32,
    to_plugin: Reader,
    from_plugin: Writer,
}

impl PluginEnd {
    pub fn new(map: Arc<Mapping>, slot: u32) -> Result<PluginEnd, super::IpcError> {
        let base = map.slot_base(slot)?;
        let words = map.slot_words(base);
        let answered = words.done.load(SeqCst);
        Ok(PluginEnd {
            to_plugin: Reader::at(words.to_plugin_tail.load(SeqCst)),
            from_plugin: Writer::at(words.from_plugin_head.load(SeqCst)),
            map,
            slot,
            base,
            answered,
            current: answered,
            frames: 0,
        })
    }

    /// As `new`, for a slot whose engine end was just made ([`EngineEnd::new`]) and has asked
    /// nothing yet, and no thread of the host is inside the slot: the plugin's own words are
    /// put where that end starts (its rings empty, every block asked so far answered),
    /// whatever a plugin taken out of the slot late wrote there after it (its last block
    /// ended after the new engine end was made).
    pub fn fresh(map: Arc<Mapping>, slot: u32) -> Result<PluginEnd, super::IpcError> {
        let words = map.slot_words(map.slot_base(slot)?);
        for word in [
            &words.to_plugin_tail,
            &words.from_plugin_head,
            &words.taken_ms,
        ] {
            word.store(0, SeqCst);
        }
        let asked = words.request.load(SeqCst);
        words.done.store(asked, SeqCst);
        words.taken.store(asked, SeqCst);
        PluginEnd::new(map, slot)
    }

    pub fn slot(&self) -> u32 {
        self.slot
    }

    /// The block the engine asked for, if it asked for one since the last `finish`.
    pub fn take_request(&mut self) -> Option<Block> {
        let words = self.map.slot_words(self.base);
        let request = words.request.load(SeqCst);
        if request == self.answered {
            return None;
        }
        self.current = request;
        words
            .taken_ms
            .store((monotonic_ns() / 1_000_000) as u32, SeqCst);
        words.taken.store(request, SeqCst);
        self.map.header().progress.fetch_add(1, SeqCst);
        let max = self.map.geometry().max_frames;
        self.frames = words.frames.load(Relaxed).clamp(1, max);
        Some(Block {
            frames: self.frames as usize,
            flags: words.flags.load(Relaxed),
        })
    }

    /// The block's input; frames past the block's length are zeroed.
    pub fn read_input(&self, channel: usize, samples: &mut [f32]) {
        let area = self.map.geometry().input_at();
        let n = samples.len().min(self.frames as usize);
        read_channel(&self.map, self.base, area, channel, &mut samples[..n]);
        samples[n..].fill(0.0);
    }

    pub fn transport(&self) -> Transport {
        let from = self
            .map
            .slot_ptr(self.base, super::SLOT_WORDS_LEN)
            .cast::<Transport>();
        // SAFETY: inside the slot and aligned; every bit pattern is a valid `Transport`.
        unsafe { from.read_volatile() }
    }

    /// The next event of the block, its frame inside the block.
    pub fn pop_event(&mut self) -> Option<ToPlugin> {
        let place = to_plugin_place(&self.map, self.base);
        for _ in 0..place.capacity {
            match ToPlugin::decode(self.to_plugin.pop(place)?, self.frames) {
                Some(event) => return Some(event),
                None => continue,
            }
        }
        None
    }

    pub fn write_output(&mut self, channel: usize, samples: &[f32]) {
        let area = self.map.geometry().output_at();
        let n = samples.len().min(self.frames as usize);
        write_channel(&self.map, self.base, area, channel, &samples[..n]);
    }

    /// False when the ring is full; the event is lost.
    pub fn push_event(&mut self, event: FromPlugin) -> bool {
        self.from_plugin
            .push(from_plugin_place(&self.map, self.base), event.encode())
    }

    /// Says the block is done and wakes the engine if it sleeps.
    pub fn finish(&mut self) {
        self.answered = self.current;
        let words = self.map.slot_words(self.base);
        self.map.header().progress.fetch_add(1, SeqCst);
        answer(&self.map, self.slot, words, self.answered);
    }
}

/// What the host process's audio thread sleeps on: the engine rings it once for every block
/// it asks of any slot.
pub struct Bell {
    map: Arc<Mapping>,
}

impl Bell {
    pub fn new(map: Arc<Mapping>) -> Bell {
        Bell { map }
    }

    /// Read this before looking at the slots, and hand it to [`Bell::wait`] after.
    pub fn count(&self) -> u32 {
        self.map.header().bell.load(SeqCst)
    }

    /// Sleeps until the bell is rung after `seen` was read, for `timeout_ns` at most. Any
    /// number of threads may sleep here; each ring of the engine wakes one of them.
    pub fn wait(&self, seen: u32, timeout_ns: u64) {
        let header = self.map.header();
        if header.bell.load(SeqCst) != seen {
            return;
        }
        // As `await_answer`, with a count of sleepers in place of its flag: raised
        // before the word is looked at again, so a ring in between is not missed.
        header.plugin_waiting.fetch_add(1, SeqCst);
        if header.bell.load(SeqCst) == seen {
            (self.map.wakes).wait_bell(&header.bell, seen, timeout_ns);
        }
        header.plugin_waiting.fetch_sub(1, SeqCst);
    }

    /// Rings it without a block and wakes every sleeper: another thread of the host process
    /// has something for the audio threads (a plugin to put into a slot, the end).
    pub fn ring(&self) {
        let header = self.map.header();
        header.bell.fetch_add(1, SeqCst);
        let sleeping = header.plugin_waiting.load(SeqCst);
        if sleeping != 0 {
            self.map.wakes.wake_bell_all(&header.bell, sleeping);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::geometry;
    use super::super::{MAX_LATENCY_FRAMES, block_flags};
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    const SOON: u64 = 2_000_000_000;

    fn deadline() -> u64 {
        monotonic_ns() + SOON
    }

    /// A plugin's end on another thread: doubles the input, echoes each note as a parameter.
    fn doubler(
        map: Arc<Mapping>,
        slot: u32,
        quit: Arc<AtomicBool>,
    ) -> std::thread::JoinHandle<u32> {
        std::thread::spawn(move || {
            let bell = Bell::new(map.clone());
            let mut end = PluginEnd::new(map, slot).unwrap();
            let mut buffer = [0.0f32; 256];
            let mut blocks = 0;
            while !quit.load(SeqCst) {
                let seen = bell.count();
                let Some(block) = end.take_request() else {
                    bell.wait(seen, 50_000_000);
                    continue;
                };
                for channel in 0..2 {
                    end.read_input(channel, &mut buffer[..block.frames]);
                    for x in &mut buffer[..block.frames] {
                        *x *= 2.0;
                    }
                    end.write_output(channel, &buffer[..block.frames]);
                }
                while let Some(event) = end.pop_event() {
                    if let ToPlugin::Midi { frame, data } = event {
                        end.push_event(FromPlugin::Param {
                            id: frame,
                            value: f64::from(data[1]) / 127.0,
                        });
                    }
                }
                if block.flags & block_flags::RESET != 0 {
                    end.push_event(FromPlugin::Latency {
                        frames: end.transport().meter_num.into(),
                    });
                }
                blocks += 1;
                end.finish();
            }
            blocks
        })
    }

    #[test]
    fn blocks_go_round_between_two_threads() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 1).unwrap();
        let quit = Arc::new(AtomicBool::new(false));
        let plugin = doubler(map.clone(), 1, quit.clone());

        let mut out = [0.0f32; 256];
        for block in 0..500u32 {
            let frames = 1 + (block as usize * 37) % 256;
            assert!(engine.begin(frames));
            let input: Vec<f32> = (0..frames)
                .map(|i| block as f32 + i as f32 * 0.001)
                .collect();
            engine.write_input(0, &input);
            engine.write_input(1, &input);
            engine.push_event(ToPlugin::Midi {
                frame: 3.min(frames as u32 - 1),
                data: [0x90, 60, 100],
            });
            engine.submit();
            assert!(engine.wait(deadline()), "block {block}");
            for channel in 0..2 {
                out.fill(9.0);
                engine.read_output(channel, &mut out);
                for (i, x) in out.iter().enumerate() {
                    let expected = if i < frames { input[i] * 2.0 } else { 0.0 };
                    assert_eq!(*x, expected, "block {block} frame {i}");
                }
            }
            assert_eq!(
                engine.pop_event(),
                Some(FromPlugin::Param {
                    id: 3.min(frames as u32 - 1),
                    value: 60.0 / 127.0
                })
            );
            assert_eq!(engine.pop_event(), None);
        }

        // The transport and the flags of a block arrive with it.
        assert!(engine.begin(16));
        engine.set_transport(&Transport {
            meter_num: 7,
            ..Transport::default()
        });
        engine.set_flags(block_flags::RESET);
        engine.submit();
        assert!(engine.wait(deadline()));
        assert_eq!(engine.pop_event(), Some(FromPlugin::Latency { frames: 7 }));
        // The flags are for one block only.
        assert!(engine.begin(16));
        engine.submit();
        assert!(engine.wait(deadline()));
        assert_eq!(engine.pop_event(), None);

        quit.store(true, SeqCst);
        Bell::new(map).ring();
        assert_eq!(plugin.join().unwrap(), 502);
        assert!(!engine.stopped());
    }

    #[test]
    fn two_blocks_without_an_answer_stop_the_slot() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        // Nobody is at the plugin's end.
        assert!(engine.begin(64));
        engine.submit();
        let began = monotonic_ns();
        assert!(!engine.wait(began + 5_000_000));
        assert!(monotonic_ns() - began >= 5_000_000);
        assert!(!engine.stopped());
        // The next block cannot ask anything yet, and waits for the missing answer once more.
        assert!(!engine.begin(64));
        assert!(engine.overdue() && !engine.stopped());
        let began = monotonic_ns();
        assert!(!engine.await_overdue(began + 5_000_000));
        assert!(monotonic_ns() - began >= 5_000_000);
        assert!(engine.stopped() && !engine.overdue());
        // Every slot of the mapping stops with it, without a wait of its own.
        let mut other = EngineEnd::new(map.clone(), 1).unwrap();
        assert!(other.stopped() && !other.begin(64));
        // From here on it neither asks nor waits.
        let request = map.slot_words(engine.base).request.load(SeqCst);
        engine.submit();
        assert_eq!(map.slot_words(engine.base).request.load(SeqCst), request);
        let began = monotonic_ns();
        assert!(!engine.wait(began + SOON));
        assert!(monotonic_ns() - began < SOON / 2);
        assert!(!engine.begin(64));
    }

    #[test]
    fn a_busy_host_is_late_and_not_stopped() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut waiting = EngineEnd::new(map.clone(), 0).unwrap();
        let mut other = EngineEnd::new(map.clone(), 1).unwrap();
        let mut plugin = PluginEnd::new(map.clone(), 0).unwrap();
        let mut busy = PluginEnd::new(map.clone(), 1).unwrap();
        let soon = || monotonic_ns() + 3_000_000;
        assert!(waiting.begin(8));
        waiting.submit();
        assert!(!waiting.wait(soon()));
        // Block after block the host works on another slot and does not come to this one.
        for _ in 0..5 {
            assert!(other.begin(8));
            other.submit();
            assert!(busy.take_request().is_some());
            busy.finish();
            assert!(other.wait(monotonic_ns() + SOON));
            assert!(!waiting.begin(8));
            assert!(!waiting.await_overdue(soon()));
            assert!(waiting.overdue() && !waiting.stopped());
        }
        // Then it does, and is not done at the next time limit (a block of 20 ms after the
        // last one): still only late.
        std::thread::sleep(std::time::Duration::from_millis(15));
        assert!(plugin.take_request().is_some());
        assert!(!waiting.await_overdue(soon()));
        assert!(!waiting.stopped());
        plugin.finish();
        assert!(waiting.await_overdue(monotonic_ns() + SOON));
        assert!(waiting.begin(8));
        // A request a thread holds for many blocks is a plugin with slow work in its block
        // (reading a patch): late, not stopped. Blocks of 200 ms here: held for 200 ms at the
        // first time limit, for 400 at the second. The blocks after that do not sleep for it.
        waiting.submit();
        assert!(plugin.take_request().is_some());
        let began = monotonic_ns();
        assert!(!waiting.wait(began + 200_000_000));
        assert!(!waiting.await_overdue(began + 400_000_000));
        assert!(!waiting.stopped());
        let asked = monotonic_ns();
        assert!(!waiting.await_overdue(began + 600_000_000));
        assert!(monotonic_ns() - asked < 100_000_000);
        assert!(waiting.overdue() && !waiting.stopped() && !waiting.begin(8));
        plugin.finish();
        assert!(waiting.await_overdue(began + 800_000_000));
        assert!(waiting.begin(8));
        // Held for longer than any plugin may take for a block: a plugin that hangs.
        waiting.submit();
        assert!(plugin.take_request().is_some());
        let began = monotonic_ns();
        assert!(!waiting.wait(began + 200_000_000));
        assert!(!waiting.await_overdue(began + 400_000_000));
        assert!(!waiting.stopped());
        let taken = &map.slot_words(waiting.base).taken_ms;
        taken.store(taken.load(SeqCst).wrapping_sub(HANG_MS), SeqCst);
        assert!(!waiting.await_overdue(began + 600_000_000));
        assert!(waiting.stopped() && other.stopped());
    }

    #[test]
    fn an_answer_is_slept_for_in_a_block_shorter_than_a_millisecond() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let mut plugin = PluginEnd::new(map.clone(), 0).unwrap();
        // 32 frames at 48 kHz.
        let block = 666_667;
        assert!(engine.begin(32));
        engine.submit();
        assert!(plugin.take_request().is_some());
        let missed = monotonic_ns() + block;
        assert!(!engine.wait(missed));
        // Held for a millisecond at most: less than a block and a half.
        let taken = &map.slot_words(engine.base).taken_ms;
        taken.store((monotonic_ns() / 1_000_000) as u32, SeqCst);
        assert!(!engine.await_overdue(missed + block));
        assert!(monotonic_ns() >= missed + block);
        assert!(!engine.stopped());
    }

    #[test]
    fn a_host_inside_another_slots_plugin_is_busy_until_that_plugin_hangs() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut waiting = EngineEnd::new(map.clone(), 0).unwrap();
        let mut other = EngineEnd::new(map.clone(), 1).unwrap();
        let mut busy = PluginEnd::new(map.clone(), 1).unwrap();
        let soon = || monotonic_ns() + 3_000_000;
        // Every thread of the host is inside the other slot's plugin: nothing is taken or
        // answered for many blocks, and this slot's request waits its turn.
        assert!(other.begin(8));
        other.submit();
        assert!(busy.take_request().is_some());
        assert!(waiting.begin(8));
        waiting.submit();
        assert!(!waiting.wait(soon()));
        for _ in 0..4 {
            assert!(!waiting.await_overdue(soon()));
            assert!(waiting.overdue() && !waiting.stopped());
        }
        // Once that plugin has held its request for longer than any block may take, the
        // process is no longer at work: frozen, or its plugin hangs.
        let taken = &map.slot_words(busy.base).taken_ms;
        taken.store(taken.load(SeqCst).wrapping_sub(HANG_MS), SeqCst);
        assert!(!waiting.await_overdue(soon()));
        assert!(waiting.stopped() && other.stopped());
    }

    /// The place of a plugin let go of while a thread of the host is still inside its block
    /// is given to the next plugin: that block is still seen as under way, and the plugin
    /// let go of is not asked for another one.
    #[test]
    fn a_new_engine_end_leaves_a_block_still_under_way_seen() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut first = EngineEnd::new(map.clone(), 0).unwrap();
        let mut late = PluginEnd::new(map.clone(), 0).unwrap();
        let mut waiting = EngineEnd::new(map.clone(), 1).unwrap();
        let soon = || monotonic_ns() + 3_000_000;
        assert!(first.begin(8));
        first.submit();
        assert!(late.take_request().is_some());
        // Every thread of the host is inside that block; the other slot's request waits.
        assert!(waiting.begin(8));
        waiting.submit();
        assert!(!waiting.wait(soon()));
        drop(first);
        let mut next = EngineEnd::new(map.clone(), 0).unwrap();
        for _ in 0..4 {
            assert!(!waiting.await_overdue(soon()));
            assert!(waiting.overdue() && !waiting.stopped());
        }
        // Its block ends; nothing more is asked of it.
        late.finish();
        assert_eq!(late.take_request(), None);
        drop(late);
        let mut plugin = PluginEnd::fresh(map.clone(), 0).unwrap();
        assert_eq!(plugin.take_request(), None);
        assert!(next.begin(4));
        next.submit();
        assert_eq!(plugin.take_request().map(|b| b.frames), Some(4));
        plugin.finish();
        assert!(next.wait(deadline()));
        assert!(!waiting.stopped());
    }

    /// As above, with the block under way held for longer than any block may take: the
    /// process is found stopped by time all the same.
    #[test]
    fn a_block_still_under_way_in_a_place_given_again_is_found_hanging() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut first = EngineEnd::new(map.clone(), 0).unwrap();
        let mut late = PluginEnd::new(map.clone(), 0).unwrap();
        let mut waiting = EngineEnd::new(map.clone(), 1).unwrap();
        let soon = || monotonic_ns() + 3_000_000;
        assert!(first.begin(8));
        first.submit();
        assert!(late.take_request().is_some());
        assert!(waiting.begin(8));
        waiting.submit();
        assert!(!waiting.wait(soon()));
        drop(first);
        let _next = EngineEnd::new(map.clone(), 0).unwrap();
        assert!(!waiting.await_overdue(soon()));
        assert!(!waiting.stopped());
        let taken = &map.slot_words(late.base).taken_ms;
        taken.store(taken.load(SeqCst).wrapping_sub(HANG_MS), SeqCst);
        assert!(!waiting.await_overdue(soon()));
        assert!(waiting.stopped());
    }

    #[test]
    fn a_wait_without_a_limit_takes_a_slow_answer() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let mut plugin = PluginEnd::new(map, 0).unwrap();
        let slow = std::thread::spawn(move || {
            for _ in 0..2 {
                let block = loop {
                    match plugin.take_request() {
                        Some(block) => break block,
                        None => std::thread::sleep(Duration::from_millis(1)),
                    }
                };
                // Many blocks long.
                std::thread::sleep(Duration::from_millis(300));
                let mut buffer = [0.0f32; 8];
                plugin.read_input(0, &mut buffer[..block.frames]);
                plugin.write_output(0, &buffer.map(|x| x * 2.0)[..block.frames]);
                plugin.finish();
            }
        });
        for round in 1..=2 {
            assert!(engine.begin(8));
            engine.write_input(0, &[round as f32; 8]);
            engine.submit();
            let began = monotonic_ns();
            assert!(engine.wait_through());
            assert!(monotonic_ns() - began >= 290_000_000);
            let mut out = [0.0f32; 8];
            engine.read_output(0, &mut out);
            assert_eq!(out, [round as f32 * 2.0; 8]);
        }
        assert!(!engine.stopped() && !engine.overdue());
        slow.join().unwrap();
    }

    #[test]
    fn a_wait_without_a_limit_ends_at_a_plugin_that_hangs() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let other = EngineEnd::new(map.clone(), 1).unwrap();
        let mut plugin = PluginEnd::new(map.clone(), 0).unwrap();
        assert!(engine.begin(8));
        engine.submit();
        assert!(plugin.take_request().is_some());
        // As if the thread had held the request for all of `HANG_MS` but 0.2 s.
        let taken = &map.slot_words(engine.base).taken_ms;
        taken.store(taken.load(SeqCst).wrapping_sub(HANG_MS - 200), SeqCst);
        let began = monotonic_ns();
        assert!(!engine.wait_through());
        let waited_ms = (monotonic_ns() - began) / 1_000_000;
        assert!((190..1_000).contains(&waited_ms), "{waited_ms} ms");
        assert!(engine.stopped() && other.stopped());
        assert!(!engine.begin(8) && !engine.wait_through());
    }

    #[test]
    fn a_wait_without_a_limit_ends_when_the_process_is_gone() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        assert!(engine.begin(8));
        engine.submit();
        // What the control side does when the process has ended.
        let marker = map.clone();
        let mark = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            marker.mark_stopped();
        });
        let began = monotonic_ns();
        assert!(!engine.wait_through());
        assert!(monotonic_ns() - began < 1_000_000_000);
        assert!(engine.stopped());
        mark.join().unwrap();

        // Nobody says so: a request no thread takes, in a host that does nothing at all.
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map, 0).unwrap();
        assert!(engine.begin(8));
        engine.submit();
        let began = monotonic_ns();
        assert!(!engine.wait_through());
        let waited_ms = (monotonic_ns() - began) / 1_000_000;
        assert!(waited_ms >= u64::from(HANG_MS) && waited_ms < u64::from(HANG_MS) + 1_000);
        assert!(engine.stopped());
    }

    #[test]
    fn a_late_answer_keeps_the_slot_going() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let mut plugin = PluginEnd::new(map, 0).unwrap();
        assert!(engine.begin(8));
        engine.write_input(0, &[1.0; 8]);
        engine.submit();
        assert!(!engine.wait(monotonic_ns() + 1_000_000));
        // The answer comes after the block's deadline, before the next block.
        assert_eq!(
            plugin.take_request(),
            Some(Block {
                frames: 8,
                flags: 0
            })
        );
        plugin.write_output(0, &[5.0; 8]);
        plugin.finish();
        assert_eq!(plugin.take_request(), None);
        assert!(engine.begin(8));
        assert!(!engine.stopped());
        engine.submit();
        assert_eq!(
            plugin.take_request(),
            Some(Block {
                frames: 8,
                flags: 0
            })
        );
        plugin.finish();
        assert!(engine.wait(deadline()));
    }

    #[test]
    fn nonsense_from_the_plugin_side_stays_in_range() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 2).unwrap();
        let words = map.slot_words(engine.base);
        assert!(engine.begin(64));
        engine.submit();
        // The other process scribbles over every word it can reach and says it is done.
        words.frames.store(u32::MAX, SeqCst);
        words.from_plugin_head.store(0xdead_beef, SeqCst);
        words.to_plugin_tail.store(0x1234_5678, SeqCst);
        map.header().max_frames.store(u32::MAX, SeqCst);
        map.header().slot_stride.store(u32::MAX, SeqCst);
        words.done.store(engine.seq, SeqCst);
        assert!(engine.wait(deadline()));
        let mut out = [1.0f32; 300];
        engine.read_output(0, &mut out);
        engine.read_output(7, &mut out);
        engine.read_output(99, &mut out);
        assert!(out.iter().all(|x| *x == 0.0));
        assert_eq!(engine.pop_event(), None);
        assert_eq!(engine.max_frames(), 256);
        // A full ring by its own count: events are refused, nothing is written out of place.
        assert!(engine.begin(64));
        assert!(!engine.push_event(ToPlugin::Midi {
            frame: 0,
            data: [0x90, 1, 1]
        }));

        // Records that are not events are passed over; a latency out of range is cut.
        words
            .from_plugin_head
            .store(engine.published_tail(), SeqCst);
        let mut plugin = PluginEnd::new(map.clone(), 2).unwrap();
        let place = from_plugin_place(&map, engine.base);
        plugin.from_plugin.push(
            place,
            RawEvent {
                kind: 99,
                ..RawEvent::default()
            },
        );
        plugin.from_plugin.push(
            place,
            RawEvent {
                kind: super::super::KIND_PARAM,
                value: f64::NAN,
                ..RawEvent::default()
            },
        );
        plugin.push_event(FromPlugin::Latency { frames: u32::MAX });
        assert_eq!(
            engine.pop_event(),
            Some(FromPlugin::Latency {
                frames: MAX_LATENCY_FRAMES
            })
        );
        assert_eq!(engine.pop_event(), None);
    }

    impl EngineEnd {
        fn published_tail(&self) -> u32 {
            self.map.slot_words(self.base).from_plugin_tail.load(SeqCst)
        }
    }

    #[test]
    fn a_new_engine_end_empties_the_slot() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut first = EngineEnd::new(map.clone(), 0).unwrap();
        let mut plugin = PluginEnd::new(map.clone(), 0).unwrap();
        for _ in 0..3 {
            assert!(first.begin(4));
            first.push_event(ToPlugin::Param {
                frame: 0,
                id: 1,
                value: 0.5,
            });
            first.submit();
            plugin.take_request().unwrap();
            plugin.finish();
            assert!(first.wait(deadline()));
        }
        drop((first, plugin));
        let mut second = EngineEnd::new(map.clone(), 0).unwrap();
        let mut plugin = PluginEnd::new(map, 0).unwrap();
        assert_eq!(plugin.take_request(), None);
        assert_eq!(plugin.pop_event(), None);
        assert!(second.begin(4));
        second.submit();
        assert_eq!(
            plugin.take_request(),
            Some(Block {
                frames: 4,
                flags: 0
            })
        );
        assert!(matches!(
            EngineEnd::new(Arc::new(Mapping::create(geometry()).unwrap()), 3),
            Err(super::super::IpcError::NoSuchSlot(3))
        ));
    }

    /// A plugin whose block was under way when the next plugin's engine end was made writes
    /// its answer and an event into the slot after that; the next plugin's end, made fresh,
    /// answers the new end's blocks itself and nothing of the late one reaches the engine.
    #[test]
    fn a_fresh_plugin_end_starts_where_a_new_engine_end_does() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let mut first = EngineEnd::new(map.clone(), 0).unwrap();
        let mut late = PluginEnd::new(map.clone(), 0).unwrap();
        assert!(first.begin(4));
        first.submit();
        late.take_request().unwrap();
        drop(first);
        let mut second = EngineEnd::new(map.clone(), 0).unwrap();
        late.push_event(FromPlugin::Latency { frames: 99 });
        late.finish();
        drop(late);

        let mut plugin = PluginEnd::fresh(map, 0).unwrap();
        assert_eq!(plugin.take_request(), None);
        assert!(second.begin(4));
        second.write_input(0, &[0.5; 4]);
        second.submit();
        let block = plugin.take_request().expect("the new end's first block");
        assert_eq!(block.frames, 4);
        let mut input = [0.0f32; 4];
        plugin.read_input(0, &mut input);
        plugin.write_output(0, &input);
        plugin.finish();
        assert!(second.wait(deadline()));
        let mut out = [0.0f32; 4];
        second.read_output(0, &mut out);
        assert_eq!(out, [0.5; 4]);
        assert_eq!(second.pop_event(), None);
    }

    #[test]
    fn the_bell_wakes_a_sleeping_thread_and_times_out_alone() {
        let map = Arc::new(Mapping::create(geometry()).unwrap());
        let bell = Bell::new(map.clone());
        let seen = bell.count();
        let began = monotonic_ns();
        bell.wait(seen, 10_000_000);
        assert!(monotonic_ns() - began >= 10_000_000);

        let theirs = map.clone();
        let ringer = std::thread::spawn(move || {
            while theirs.header().plugin_waiting.load(SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
            Bell::new(theirs).ring();
        });
        let began = monotonic_ns();
        bell.wait(seen, 10 * SOON);
        assert!(monotonic_ns() - began < SOON);
        assert_ne!(bell.count(), seen);
        ringer.join().unwrap();
    }

    /// A host process under Wine, played by a thread: the plugin's end of the slot for what
    /// crosses the memory, and the wakes as that host makes them. It opens the FIFOs by
    /// their paths, sleeps by reading a byte of the bell and wakes by writing one into the
    /// slot's `done`: when the engine says it sleeps, or with `always` after every answer
    /// (more tokens than a host leaves). Doubles the input, `late` after it took the block.
    #[cfg(target_os = "linux")]
    fn wine_host(
        map: Arc<Mapping>,
        slot: u32,
        quit: Arc<AtomicBool>,
        late: Duration,
        always: bool,
    ) -> std::thread::JoinHandle<u32> {
        use std::io::{Read, Write};

        let wakes = map.wine_paths().unwrap().wakes;
        let mut bell = std::fs::File::open(wakes.join("bell")).unwrap();
        let mut done = std::fs::OpenOptions::new()
            .write(true)
            .open(wakes.join(format!("done-{slot}")))
            .unwrap();
        std::thread::spawn(move || {
            let mut end = PluginEnd::new(map.clone(), slot).unwrap();
            let header = map.header();
            let mut buffer = [0.0f32; 256];
            let mut blocks = 0;
            while !quit.load(SeqCst) {
                let seen = header.bell.load(SeqCst);
                let Some(block) = end.take_request() else {
                    header.plugin_waiting.fetch_add(1, SeqCst);
                    if header.bell.load(SeqCst) == seen {
                        bell.read_exact(&mut [0]).unwrap();
                    }
                    header.plugin_waiting.fetch_sub(1, SeqCst);
                    continue;
                };
                std::thread::sleep(late);
                for channel in 0..2 {
                    end.read_input(channel, &mut buffer[..block.frames]);
                    for x in &mut buffer[..block.frames] {
                        *x *= 2.0;
                    }
                    end.write_output(channel, &buffer[..block.frames]);
                }
                blocks += 1;
                end.finish();
                let words = map.slot_words(map.slot_base(slot).unwrap());
                if always || words.engine_waiting.load(SeqCst) != 0 {
                    done.write_all(&[1]).unwrap();
                }
            }
            blocks
        })
    }

    #[cfg(target_os = "linux")]
    fn queued_done(map: &Mapping, slot: u32) -> usize {
        map.wakes.as_fifo().unwrap().queued_done(slot)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn blocks_go_round_with_a_host_woken_through_fifos() {
        let map = Arc::new(Mapping::create_for_wine(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 1).unwrap();
        let quit = Arc::new(AtomicBool::new(false));
        let host = wine_host(map.clone(), 1, quit.clone(), Duration::ZERO, false);
        // The host opened everything: the folder is no longer needed.
        map.forget_wine_dir();

        let mut out = [0.0f32; 256];
        let mut most = 0;
        for block in 0..3000u32 {
            let frames = 1 + (block as usize * 37) % 256;
            assert!(engine.begin(frames));
            let input: Vec<f32> = (0..frames)
                .map(|i| block as f32 + i as f32 * 0.001)
                .collect();
            engine.write_input(0, &input);
            engine.write_input(1, &input);
            // Now and then the host is asleep on the bell when the block is asked.
            if block % 50 == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
            most = most.max(queued_done(&map, 1));
            engine.submit();
            assert!(engine.wait(deadline()), "block {block}");
            for channel in 0..2 {
                out.fill(9.0);
                engine.read_output(channel, &mut out);
                for (i, x) in out.iter().enumerate() {
                    let expected = if i < frames { input[i] * 2.0 } else { 0.0 };
                    assert_eq!(*x, expected, "block {block} frame {i}");
                }
            }
        }
        // A block leaves one token at most, and the one before may still be on its way.
        assert!(most <= 2, "{most}");
        // Nothing of the other slots was touched.
        assert_eq!(queued_done(&map, 0) + queued_done(&map, 2), 0);

        quit.store(true, SeqCst);
        Bell::new(map).ring();
        assert_eq!(host.join().unwrap(), 3000);
    }

    /// The engine comes for each answer when it is there already and never sleeps, so no
    /// sleep takes the tokens away: only the look before each block does.
    #[cfg(target_os = "linux")]
    #[test]
    fn tokens_nobody_slept_for_do_not_pile_up() {
        let map = Arc::new(Mapping::create_for_wine(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 2).unwrap();
        let quit = Arc::new(AtomicBool::new(false));
        let host = wine_host(map.clone(), 2, quit.clone(), Duration::ZERO, true);
        let words = map.slot_words(map.slot_base(2).unwrap());

        let mut most = 0;
        for block in 1..=500u32 {
            assert!(engine.begin(64));
            engine.submit();
            let began = monotonic_ns();
            while words.done.load(SeqCst) != words.request.load(SeqCst) {
                assert!(monotonic_ns() - began < SOON, "block {block}");
                std::thread::yield_now();
            }
            assert!(engine.wait(deadline()));
            most = most.max(queued_done(&map, 2));
        }
        assert!(most <= 2, "{most}");

        quit.store(true, SeqCst);
        Bell::new(map.clone()).ring();
        assert_eq!(host.join().unwrap(), 500);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn tokens_do_not_pile_up_while_the_answers_come_after_the_time_limit() {
        let map = Arc::new(Mapping::create_for_wine(geometry()).unwrap());
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let quit = Arc::new(AtomicBool::new(false));
        let late = Duration::from_micros(400);
        let host = wine_host(map.clone(), 0, quit.clone(), late, true);
        let words = map.slot_words(map.slot_base(0).unwrap());

        let (mut asked, mut in_time, mut most) = (0u32, 0u32, 0);
        let began = monotonic_ns();
        while asked < 300 {
            assert!(monotonic_ns() - began < 20 * SOON, "{asked}");
            if engine.begin(64) {
                engine.submit();
                asked += 1;
                // A host that is seen at work on the block is late, never taken for gone,
                // however busy the PC is.
                while words.taken.load(SeqCst) != words.request.load(SeqCst) {
                    assert!(monotonic_ns() - began < 20 * SOON, "{asked}");
                    std::thread::yield_now();
                }
                in_time += u32::from(engine.wait(monotonic_ns() + 100_000));
            } else {
                engine.await_overdue(monotonic_ns() + 100_000);
            }
            assert!(!engine.stopped());
            most = most.max(queued_done(&map, 0));
        }
        // Some came in time all the same where the PC kept the engine's thread waiting.
        assert!(in_time < asked, "{in_time}");
        // Every answer left a token, and the engine slept for next to none of them.
        assert!(most <= 2, "{most}");

        quit.store(true, SeqCst);
        Bell::new(map).ring();
        assert!(host.join().unwrap() >= 299);
    }
}
