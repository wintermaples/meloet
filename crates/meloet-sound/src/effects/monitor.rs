//! What is heard of a vocal track through 「モニター」 (spec 3, round 13 V2): 「明るさ」, a high
//! shelf (the EQ's band), then 「リバーブ」, the built-in reverb laid on top of the voice.
//! Neither delays the voice. At 0 % and 0.0 dB, once the values have got there, the sound
//! goes through as it came, to the bit, and nothing is worked out.

use meloet_engine::{Effect, EffectContext};
use meloet_model::effects::reverb as room;
use meloet_model::{MONITOR_BRIGHTNESS_MAX_DB, MONITOR_REVERB_MAX};

use super::dsp::{self, Ramp, SMOOTH_S};
use super::eq4::{Band, Shape};
use super::reverb::Reverb;

/// 「リバーブ」, 0 to 100 %.
pub const REVERB: u32 = 0;
/// 「明るさ」, −6 to +6 dB.
pub const BRIGHTNESS: u32 = 1;

/// Where the shelf of 「明るさ」 turns.
const SHELF_HZ: f32 = 4000.0;
/// How loud the reverb is laid on top of the voice at 100 %: on noise, the room is about 2 dB
/// below the voice there, 6 dB at 60 %, 12 dB at 30 %.
const WET_AT_FULL: f32 = 2.0;
/// The room the voice is heard in: a medium hall, without the lows that would blur the voice.
const ROOM: [(u32, f32); 7] = [
    (room::DECAY, 1.8),
    (room::SIZE, 70.0),
    (room::PRE_DELAY, 25.0),
    (room::HIGH_CUT, 6000.0),
    (room::LOW_CUT, 250.0),
    (room::WIDTH, 100.0),
    (room::MIX, 100.0),
];

pub struct MonitorFx {
    sample_rate: f32,
    ramp_frames: u32,
    fresh: bool,
    shelf: Band,
    /// The shelf ran in the last block: it holds something.
    shelf_ran: bool,
    reverb: Reverb,
    /// How much of the reverb is laid on, 0 to 1.
    wet: Ramp,
    /// The reverb ran in the last block: it holds a tail.
    reverb_ran: bool,
    wet_l: Vec<f32>,
    wet_r: Vec<f32>,
}

impl MonitorFx {
    /// Both off. Allocates: call it outside the audio thread, then `prepare`.
    pub fn new() -> MonitorFx {
        let mut shelf = Band::new(Shape::HighShelf);
        shelf.log_freq.set(SHELF_HZ.ln(), 0);
        let mut reverb = Reverb::new();
        for (index, value) in ROOM {
            reverb.set_param(index, value);
        }
        MonitorFx {
            sample_rate: 48_000.0,
            ramp_frames: 960,
            fresh: true,
            shelf,
            shelf_ran: false,
            reverb,
            wet: Ramp::new(0.0),
            reverb_ran: false,
            wet_l: Vec::new(),
            wet_r: Vec::new(),
        }
    }
}

impl Default for MonitorFx {
    fn default() -> MonitorFx {
        MonitorFx::new()
    }
}

impl Effect for MonitorFx {
    fn prepare(&mut self, sample_rate: f32, max_frames: usize) {
        self.sample_rate = sample_rate;
        self.ramp_frames = (SMOOTH_S * sample_rate) as u32;
        self.reverb.prepare(sample_rate, max_frames);
        self.wet_l = vec![0.0; max_frames];
        self.wet_r = vec![0.0; max_frames];
        self.reset();
    }

    fn set_param(&mut self, index: u32, value: f32) {
        if value.is_nan() {
            return;
        }
        let n = self.ramp_frames;
        match index {
            REVERB => {
                let percent = value.clamp(0.0, f32::from(MONITOR_REVERB_MAX));
                self.wet.set(percent / 100.0, n);
            }
            BRIGHTNESS => {
                let db = value.clamp(-MONITOR_BRIGHTNESS_MAX_DB, MONITOR_BRIGHTNESS_MAX_DB);
                self.shelf.gain_db.set(db, n);
            }
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &EffectContext) {
        let frames = left.len();
        if frames > self.wet_l.len() {
            return;
        }
        if self.fresh {
            self.fresh = false;
            self.shelf.snap();
            self.shelf.update(self.sample_rate);
            self.wet.snap();
        }

        if self.shelf.ramping() || self.shelf.gain_db.get() != 0.0 {
            self.shelf.process(left, right, self.sample_rate);
            self.shelf_ran = true;
        } else if std::mem::take(&mut self.shelf_ran) {
            // At 0 dB the band gives back what it is given: what it holds is not heard.
            self.shelf.state = [[0.0; 2]; 2];
        }

        if self.wet.active() || self.wet.get() > 0.0 {
            let (wet_l, wet_r) = (&mut self.wet_l[..frames], &mut self.wet_r[..frames]);
            wet_l.copy_from_slice(left);
            wet_r.copy_from_slice(right);
            self.reverb.process(wet_l, wet_r, ctx);
            self.reverb_ran = true;
            for i in 0..frames {
                let gain = self.wet.next() * WET_AT_FULL;
                left[i] += wet_l[i] * gain;
                right[i] += wet_r[i] * gain;
            }
        } else if std::mem::take(&mut self.reverb_ran) {
            self.reverb.reset();
        }

        if !dsp::all_finite(left, right) {
            self.reset();
            dsp::silence(left, right);
        }
    }

    fn reset(&mut self) {
        self.shelf.state = [[0.0; 2]; 2];
        self.shelf_ran = false;
        self.reverb.reset();
        self.reverb_ran = false;
        self.fresh = true;
    }
}
