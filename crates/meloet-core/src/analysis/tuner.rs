//! The tuner (round 13 V9): the pitch of what comes into the vocal track the input meter
//! shows, read from the input's own ring ([`meloet_engine::InputTap::take_tuner`]), which the
//! input callback fills only while the tuner listens.
//!
//! [`LivePitch`] gives a point every 10 ms; every fifth point the reading is made anew: the
//! middle of the points with a pitch among the last five, when there are at least three, else
//! none. So about 20 readings a second, each about the last 90 ms of the voice.
//!
//! Everything is made when the input or the track changes: nothing is allocated while blocks
//! come in.

use std::sync::Arc;

use meloet_engine::{InputMeters, InputRingReader};
use meloet_model::{TrackId, VocalInput};
use meloet_protocol::MicPitch;
use meloet_stretch::LivePitch;

/// Points one reading is made of.
const POINTS: usize = 5;
/// Points with a pitch among them for a reading to have one.
const VOICED: usize = 3;
/// The largest block of the input taken whole; a longer one counts as lost (as the engine's
/// `InputFeed` does).
const BLOCK_FRAMES: usize = 8_192;
/// Wakes in a row with no block after which what was heard is let go of (the input stopped).
const STALLED_WAKES: u32 = 20;

/// What the tuner shows: the track it listens to, and its pitch when one is found.
pub type TunerReading = Option<(TrackId, Option<MicPitch>)>;

/// The analysis thread's end of the input, with the meters whose switch feeds it.
pub struct TunerInput {
    pub reader: InputRingReader,
    pub meters: Arc<InputMeters>,
}

pub struct Tuner {
    input: Option<TunerInput>,
    want: Option<(TrackId, VocalInput)>,
    /// Made for the input's rate; `None` while not listening.
    pitch: Option<LivePitch>,
    /// One block of the input as it comes out of the ring.
    scratch: Box<[f32]>,
    /// The last points, as MIDI notes; NaN where no pitch was found.
    points: [f32; POINTS],
    next: usize,
    /// Points since the reading was made.
    since: usize,
    idle: u32,
    reading: TunerReading,
    // round 14 R9
    /// When the voice of `reading` was sung, against the song as it was heard: microseconds
    /// on the clock of the output's `playback` times, less [`Tuner::set_x_us`].
    heard_us: Option<f64>,
    x_us: f64,
}

impl Default for Tuner {
    fn default() -> Tuner {
        Tuner {
            input: None,
            want: None,
            pitch: None,
            scratch: Box::default(),
            points: [f32::NAN; POINTS],
            next: 0,
            since: 0,
            idle: 0,
            reading: None,
            heard_us: None,
            x_us: 0.0,
        }
    }
}

impl Tuner {
    /// The input that was opened, or `None` when it closes.
    pub fn set_input(&mut self, input: Option<TunerInput>) {
        if let Some(old) = self.input.take() {
            old.meters.set_tuning(false);
        }
        self.input = input;
        self.listen();
    }

    /// The track 「チューナー」 listens to, or `None` while it is off or no vocal track is shown.
    pub fn want(&mut self, want: Option<(TrackId, VocalInput)>) {
        if want != self.want {
            self.want = want;
            self.listen();
        }
    }

    /// Round 14 R9: how much later than when it was captured the input is heard as sung (the
    /// latency of the recording's placing, `HeardLine::x_us`).
    pub fn set_x_us(&mut self, x_us: i64) {
        self.x_us = x_us as f64;
    }

    /// Round 14 R9: when the voice of the last reading was sung (see `heard_us`); `None`
    /// before the first.
    pub fn heard_us(&self) -> Option<f64> {
        self.heard_us
    }

    /// Takes the blocks that came. Returns what to show.
    pub fn pump(&mut self) -> TunerReading {
        let Tuner {
            input,
            want,
            pitch,
            scratch,
            points,
            next,
            since,
            idle,
            reading,
            heard_us,
            x_us,
        } = self;
        let (Some(input), Some((track, vocal)), Some(pitch)) = (input, *want, pitch) else {
            return *reading;
        };
        let channels = usize::from(input.reader.channels()).max(1);
        let picks = vocal.channels();
        let gain = 1.0 / picks.len() as f32;
        let frame_us = 1e6 / f64::from(input.reader.sample_rate().max(1));
        // A reading is the middle of the last points: about two points before the newest.
        let lag_us = (pitch.lag_frames() + 2 * pitch.hop_frames()) as f64 * frame_us;
        let mut came = false;
        while let Some(block) = input.reader.pop(scratch) {
            came = true;
            if block.dropped {
                // What comes next does not join what came before.
                pitch.restart();
                *points = [f32::NAN; POINTS];
                continue;
            }
            let data = &scratch[..block.frames as usize * channels];
            let first_us = block.first_frame_us(input.reader.sample_rate());
            let taken = std::cell::Cell::new(0usize);
            let mono = data
                .chunks_exact(channels)
                .map(|frame| picks.iter().map(|&c| frame[usize::from(c)]).sum::<f32>() * gain)
                .inspect(|_| taken.set(taken.get() + 1));
            pitch.push(mono, |note| {
                points[*next] = note.map_or(f32::NAN, |n| n as f32);
                *next = (*next + 1) % POINTS;
                *since += 1;
                if *since >= POINTS {
                    *since = 0;
                    *reading = Some((track, heard(points)));
                    let newest = first_us + (taken.get() - 1) as f64 * frame_us;
                    *heard_us = Some(newest - lag_us - *x_us);
                }
            });
        }
        *idle = if came { 0 } else { idle.saturating_add(1) };
        if *idle == STALLED_WAKES {
            *reading = Some((track, None));
        }
        *reading
    }

    /// Starts or stops listening as the input and the track now say.
    fn listen(&mut self) {
        let listening = match (&self.input, self.want) {
            (Some(input), Some((_, vocal))) => vocal.fits(input.reader.channels()),
            _ => false,
        };
        if let Some(input) = &mut self.input {
            // What waits was heard for another track, or before a pause.
            while input.reader.pop(&mut self.scratch).is_some() {}
            input.meters.set_tuning(listening);
        }
        self.points = [f32::NAN; POINTS];
        (self.next, self.since, self.idle) = (0, 0, 0);
        self.heard_us = None;
        let Some(input) = self.input.as_ref().filter(|_| listening) else {
            self.pitch = None;
            self.reading = None;
            return;
        };
        let rate = input.reader.sample_rate();
        match &mut self.pitch {
            Some(pitch) if pitch.sample_rate() == rate => pitch.restart(),
            _ => self.pitch = Some(LivePitch::new(rate)),
        }
        let room = BLOCK_FRAMES * usize::from(input.reader.channels()).max(1);
        if self.scratch.len() != room {
            self.scratch = vec![0.0; room].into_boxed_slice();
        }
        self.reading = self.want.map(|(track, _)| (track, None));
    }
}

/// The middle of the points with a pitch, when there are enough of them.
fn heard(points: &[f32; POINTS]) -> Option<MicPitch> {
    let mut voiced = [0.0f32; POINTS];
    let mut count = 0;
    for &p in points.iter().filter(|p| !p.is_nan()) {
        voiced[count] = p;
        count += 1;
    }
    if count < VOICED {
        return None;
    }
    let voiced = &mut voiced[..count];
    voiced.sort_unstable_by(f32::total_cmp);
    let middle = if count % 2 == 1 {
        f64::from(voiced[count / 2])
    } else {
        (f64::from(voiced[count / 2 - 1]) + f64::from(voiced[count / 2])) / 2.0
    };
    MicPitch::of_note(middle)
}

#[cfg(test)]
mod tests;
