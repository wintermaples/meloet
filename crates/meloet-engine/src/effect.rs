//! The interface every effect sits behind.

use meloet_plugin::ipc::Transport;

/// What the engine tells an effect about the block it is about to process.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectContext {
    /// Quarter notes per minute at the first frame of the block. An effect that follows the
    /// tempo (the delay) must take a change here without a click.
    pub tempo_bpm: f32,
    /// Where the song is at the first frame of the block, for a plugin in another process.
    pub transport: Transport,
}

impl EffectContext {
    /// A block at `tempo_bpm`, with nothing told of where the song is.
    pub const fn at_tempo(tempo_bpm: f32) -> EffectContext {
        EffectContext {
            tempo_bpm,
            transport: Transport {
                flags: 0,
                meter_num: 0,
                meter_den: 0,
                tempo_bpm: 0.0,
                position_quarters: 0.0,
                bar_start_quarters: 0.0,
                loop_start_quarters: 0.0,
                loop_end_quarters: 0.0,
                position_frames: 0,
                bar: 0,
            },
        }
    }
}

/// One effect in one slot (an insert, a return, the master).
///
/// The same promises as [`crate::Instrument`], so a built-in effect or a proxy for an
/// out-of-process plugin can sit behind the same interface:
///
/// - `prepare` is called outside the audio thread, before the effect is handed to the audio
///   thread, and again (also outside the audio thread) whenever the sample rate changes. It is
///   the only place an effect may allocate, free, lock or block. It may be called more than
///   once. After it returns the effect is silent (as after `reset`) and keeps the parameter
///   values it was given so far.
/// - `set_param`, `process` and `reset` are called on the audio thread, never at the same time
///   as each other or as `prepare`. They must not allocate, free, lock or block.
/// - `set_param` takes the parameter's position in the effect's parameter table
///   (`meloet_model::effects`) and the value in that parameter's own unit (Hz, dB, ms, s, %,
///   a step number, 0 or 1 for off and on). A position the effect does not have is ignored; a
///   value outside the range is brought into it; a value that is not a number is ignored. The
///   new value is the target: while the effect is running it gets there smoothly, without a
///   click, within about 30 ms. A value set before `prepare`, or between `prepare`/`reset` and
///   the next `process`, applies from the first frame with no glide.
/// - `process` gets `left.len() == right.len()`, at least 1 and at most the `max_frames` given
///   to the last `prepare`. The length may differ from call to call. The effect reads both
///   slices and overwrites them in place. It adds no delay to the dry signal.
/// - The output is always finite. If the input or the effect's own state turns into NaN or
///   infinity, the effect clears its state and gives silence for that block.
/// - `reset` clears everything that sounds (delay lines, filter state, envelopes) and keeps the
///   parameters.
/// - The engine never drops an effect on the audio thread: a replaced effect travels back to
///   the control side and is dropped there.
pub trait Effect: Send {
    fn prepare(&mut self, sample_rate: f32, max_frames: usize);
    fn set_param(&mut self, index: u32, value: f32);
    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &EffectContext);
    fn reset(&mut self);
    /// Frames by which the effect delays the sound; the built-in ones add none. Read on the
    /// audio thread at every block (see [`crate::Instrument::latency`]).
    fn latency(&self) -> u32 {
        0
    }
    /// Whether automation reaches the effect as points in the block ([`Effect::set_param_at`])
    /// rather than as `set_param` at the head of pieces of it: a plugin in another process.
    fn takes_points(&self) -> bool {
        false
    }
    /// An automation point: `value` (0..=1 for a plugin) at `frame` of the next `process`,
    /// a straight line from the point before. On the audio thread, as `set_param`. False when
    /// it cannot be taken now, as [`crate::Instrument::set_param_at`].
    fn set_param_at(&mut self, frame: u32, index: u32, value: f32) -> bool {
        let _ = frame;
        self.set_param(index, value);
        true
    }
    /// How far the effect holds the sound down at the end of the last `process`, in dB (0 or
    /// more): a limiter's or a compressor's gain reduction. Read on the audio thread.
    fn reduction_db(&self) -> f32 {
        0.0
    }
    /// A limiter: what the master's limiter holds down is read from these only.
    fn is_limiter(&self) -> bool {
        false
    }
    /// Fed silence, the effect gives silence and stays exactly as it is: `process` of a block
    /// of zeros (or `process_keyed` with a silent key too) would change nothing in it. The
    /// engine then leaves it out while its sound is silent (docs/architecture.md 27-1), so it
    /// must not say so while anything in it still moves (a tail, an envelope, a glide, a
    /// phase). Read on the audio thread. An effect that cannot tell says `false` and always
    /// runs.
    fn resting(&self) -> bool {
        false
    }
    /// As `process`, for an effect that is to hear another sound than the one it works on to
    /// know how far to bring it down (a key: 「何の音で下げるか」). `key_l` and
    /// `key_r` are as long as `left` and always finite. An effect with no use for a key
    /// works on its own sound, as `process` does.
    fn process_keyed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key_l: &[f32],
        key_r: &[f32],
        ctx: &EffectContext,
    ) {
        let _ = (key_l, key_r);
        self.process(left, right, ctx);
    }
}
