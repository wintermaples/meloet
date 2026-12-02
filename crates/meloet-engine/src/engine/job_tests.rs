//! [`Merge::add`]: what it adds for each thing a job can say of a stretch, and what it hands
//! to the rings for the job, also while a ring is full.

use std::sync::atomic::AtomicUsize;

use super::*;
use crate::stream::want_ring;

const PIECE: usize = 64;

fn buffer() -> Box<[f32]> {
    vec![0.0f32; PIECE].into_boxed_slice()
}

/// The sums and the rings a merge works on, and the other ends of the rings.
struct Desk {
    master: [Box<[f32]>; 2],
    returns: Box<[[Box<[f32]>; 2]]>,
    fed: u8,
    buses: Box<[[Box<[f32]>; 2]]>,
    ticks: Box<[f64]>,
    transport: Transport,
    retired: Producer<Box<dyn Instrument>>,
    instruments: Consumer<Box<dyn Instrument>>,
    retired_effects: Producer<Box<dyn Effect>>,
    effects: Consumer<Box<dyn Effect>>,
    retired_clips: Producer<Box<ClipTable>>,
    wants: Producer<StreamWant>,
    asked: Consumer<StreamWant>,
}

impl Desk {
    /// `room`: of the rings for instruments and effects.
    fn new(room: usize) -> Desk {
        let (retired, instruments) = RingBuffer::new(room);
        let (retired_effects, effects) = RingBuffer::new(room);
        let (retired_clips, _) = RingBuffer::new(2);
        let (wants, asked) = want_ring(8);
        Desk {
            master: [buffer(), buffer()],
            returns: (0..RETURNS).map(|_| [buffer(), buffer()]).collect(),
            fed: 0,
            buses: (0..FOLDER_BUSES).map(|_| [buffer(), buffer()]).collect(),
            ticks: vec![0.0; PIECE].into_boxed_slice(),
            transport: Transport::new(48_000),
            retired,
            instruments,
            retired_effects,
            effects,
            retired_clips,
            wants,
            asked,
        }
    }

    /// The track's job said the same of `span` as it said last.
    fn add(&mut self, track: &mut Track, span: std::ops::Range<usize>) {
        let (_, cut) = Cut::unpack(track.cuts[0]);
        track.cut_count = 0;
        track.say(span.end, cut);
        self.merge(track, span);
    }

    /// What the track's job said stands, from the head of `span`.
    fn merge(&mut self, track: &mut Track, span: std::ops::Range<usize>) {
        let [master_l, master_r] = &mut self.master;
        let mut merge = Merge {
            retired: &mut self.retired,
            retired_effects: &mut self.retired_effects,
            retired_clips: &mut self.retired_clips,
            wants: &mut self.wants,
            fade_frames: 480,
            ramp_frames: 960,
            clock: self.transport.now(),
            ticks: &mut self.ticks,
            master_l,
            master_r,
            returns: Sent {
                sums: &mut self.returns,
                fed: &mut self.fed,
                piece: PIECE,
            },
            buses: &mut self.buses,
            span,
            cuts: 0,
        };
        merge.add(track);
    }

    /// Nothing but zeros in the master, the buses and the returns.
    fn untouched(&self) -> bool {
        let sides = (self.master.iter())
            .chain(self.buses.iter().flatten())
            .chain(self.returns.iter().flatten());
        sides.flatten().all(|x| x.to_bits() == 0)
    }
}

/// A track whose job left `value` in every frame and said `cut`.
fn left_by_a_job(value: f32, cut: Cut) -> Track {
    let mut track = Track::seat(PIECE);
    for side in track.bufs.out.iter_mut().chain(&mut track.bufs.pre) {
        side.fill(value);
    }
    track.say(PIECE, cut);
    track
}

#[test]
fn what_a_job_says_fits_in_a_word() {
    let mut all = vec![Cut::Absent, Cut::NotFinite, Cut::Unheard];
    for (quiet, pre) in [(false, false), (false, true), (true, false), (true, true)] {
        all.push(Cut::Sound { quiet, pre });
    }
    for cut in all {
        for to in [1, 7, 256, 65_536, (1 << 24) - 1] {
            assert_eq!(Cut::unpack(cut.pack(to)), (to, cut));
        }
    }
    // A seat has room for a stretch at every frame of a piece.
    assert_eq!(Track::seat(PIECE).cuts.len(), PIECE);
}

/// A track cut into several stretches of its own inside one stretch of the song: each is
/// added as its job said, where it lies.
#[test]
fn each_stretch_of_a_track_is_added_as_its_job_said() {
    let mut desk = Desk::new(4);
    let mut track = left_by_a_job(0.25, HEARD);
    track.strip.set_sends(send_a(0.5), 0, 0);
    track.route.set(Some(0), 100);
    track.cut_count = 0;
    track.say(16, HEARD);
    track.say(24, QUIET);
    track.say(40, Cut::NotFinite);
    track.say(41, HEARD);
    track.say(PIECE, QUIET);
    // The stretch of the song begins at frame 8 of the piece.
    desk.merge(&mut track, 8..PIECE);
    let heard = |i: usize| (8..16).contains(&i) || i == 40;
    for i in 0..PIECE {
        let both = desk.master[0][i] + desk.buses[0][0][i];
        let want = if heard(i) { 0.25 } else { 0.0 };
        assert!((both - want).abs() < 1e-6, "frame {i}: {both}");
        let sent = desk.returns[0][0][i];
        assert_eq!(sent, if heard(i) { 0.125 } else { 0.0 }, "frame {i}");
    }
    // The way's fade went on over the stretches that sounded and the quiet ones: 8 + 8 +
    // 1 + 23 frames, not over the one that was not a number.
    assert_eq!(track.route.left, 100 - 40);
    assert_eq!(track.bufs.out[0].len(), PIECE);
}

fn send_a(gain: f32) -> [f32; RETURNS] {
    let mut sends = [0.0; RETURNS];
    sends[0] = gain;
    sends
}

const HEARD: Cut = Cut::Sound {
    quiet: false,
    pre: false,
};
const QUIET: Cut = Cut::Sound {
    quiet: true,
    pre: false,
};

#[test]
fn a_track_that_sounds_goes_to_its_way_and_its_sends_over_the_stretch_only() {
    let mut desk = Desk::new(4);
    let mut track = left_by_a_job(0.25, HEARD);
    track.strip.set_sends(send_a(0.5), 0, 0);
    desk.add(&mut track, 16..48);
    for (i, (m, r)) in desk.master[0].iter().zip(&*desk.returns[0][1]).enumerate() {
        let inside = (16..48).contains(&i);
        assert_eq!(*m, if inside { 0.25 } else { 0.0 }, "master, frame {i}");
        assert_eq!(*r, if inside { 0.125 } else { 0.0 }, "return, frame {i}");
    }
    assert_eq!(desk.fed, 1);
    // The buffers are back on the track for its next job.
    assert_eq!(track.bufs.out[0].len(), PIECE);
    assert_eq!(track.bufs.pre[1].len(), PIECE);
}

/// A send taken before the fader is given what the job left there, and only when the job
/// said it left it.
#[test]
fn a_send_before_the_fader_takes_what_the_job_left_for_it() {
    for pre in [true, false] {
        let mut desk = Desk::new(4);
        let mut track = left_by_a_job(0.25, Cut::Sound { quiet: false, pre });
        track.bufs.pre[0].fill(1.0);
        track.bufs.pre[1].fill(1.0);
        track.strip.set_sends(send_a(0.5), 1, 0);
        desk.add(&mut track, 0..PIECE);
        let want = if pre { 0.5 } else { 0.125 };
        assert!(desk.returns[0][0].iter().all(|x| *x == want), "pre {pre}");
        assert!(desk.master[0].iter().all(|x| *x == 0.25));
    }
}

#[test]
fn a_track_that_was_not_a_number_is_left_out_of_every_sum() {
    let mut desk = Desk::new(4);
    let mut track = left_by_a_job(f32::NAN, Cut::NotFinite);
    track.strip.set_sends(send_a(0.5), 0, 0);
    track.route.set(Some(0), 7);
    desk.add(&mut track, 0..PIECE);
    assert!(desk.untouched());
    assert_eq!(desk.fed, 0);
    // Its way stays where it was: the stretch did not count.
    assert_eq!(track.route.left, 7);
    assert!(track.strip.sends_to(0));
}

#[test]
fn a_track_nobody_hears_and_an_empty_one_add_nothing_and_are_on_their_way_at_once() {
    for cut in [Cut::Unheard, Cut::Absent] {
        let mut desk = Desk::new(4);
        let mut track = left_by_a_job(1.0, cut);
        track.strip.set_sends(send_a(0.5), 0, 0);
        track.route.set(Some(0), 7);
        desk.add(&mut track, 0..PIECE);
        assert!(desk.untouched(), "{cut:?}");
        assert_eq!(desk.fed, 0, "{cut:?}");
        assert_eq!(track.route.left, 0, "{cut:?}");
    }
}

/// A quiet stretch is not added (what the job left is not even read), and the fade of the
/// track's way goes on over it.
#[test]
fn a_quiet_track_counts_the_fade_of_its_way_down_and_adds_nothing() {
    let mut desk = Desk::new(4);
    let mut track = left_by_a_job(9.0, QUIET);
    track.route.set(Some(0), 100);
    desk.add(&mut track, 0..PIECE);
    assert_eq!(track.route.left, 100 - PIECE as u32);
    desk.add(&mut track, 0..PIECE);
    assert_eq!(track.route.left, 0);
    assert!(desk.untouched());
    assert_eq!(desk.fed, 0);
}

/// A send on its way moves over a quiet stretch too, and the return it goes to is opened;
/// once it is where it goes, the quiet stretch is not read for it.
#[test]
fn a_quiet_track_still_moves_a_send_that_is_on_its_way() {
    let mut desk = Desk::new(4);
    let mut track = left_by_a_job(0.0, QUIET);
    track.strip.set_sends(send_a(0.5), 0, 48);
    assert!(!track.strip.send_steady(0));
    desk.add(&mut track, 0..32);
    assert_eq!(desk.fed, 1);
    assert!(!track.strip.send_steady(0), "16 frames to go");
    desk.add(&mut track, 32..PIECE);
    assert!(track.strip.send_steady(0));
    assert!(desk.untouched());

    for side in track.bufs.out.iter_mut() {
        side.fill(9.0);
    }
    desk.fed = 0;
    desk.add(&mut track, 0..PIECE);
    assert_eq!(desk.fed, 1);
    assert!(desk.untouched());
}

/// Says when it is dropped: bit `id` of `dropped`.
struct Counted {
    id: usize,
    dropped: Arc<AtomicUsize>,
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.dropped.fetch_or(1 << self.id, Relaxed);
    }
}

impl Instrument for Counted {
    fn prepare(&mut self, _: f32, _: usize) {}
    fn event(&mut self, _: InstrumentEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }
    fn reset(&mut self) {}
}

impl Effect for Counted {
    fn prepare(&mut self, _: f32, _: usize) {}
    fn set_param(&mut self, _: u32, _: f32) {}
    fn process(&mut self, _: &mut [f32], _: &mut [f32], _: &EffectContext) {}
    fn reset(&mut self) {}
}

fn counted(id: usize, dropped: &Arc<AtomicUsize>) -> Box<Counted> {
    Box::new(Counted {
        id,
        dropped: dropped.clone(),
    })
}

/// An instrument that has faded out stays on its track while the ring is full, and is in the
/// ring once there is room: never lost, never dropped by the merge.
#[test]
fn a_faded_instrument_waits_on_its_track_for_room_in_the_ring() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let mut desk = Desk::new(1);
    desk.retired.push(counted(0, &dropped)).ok().unwrap();
    let mut track = left_by_a_job(0.0, Cut::Absent);
    track.fading = Some(counted(1, &dropped));
    track.fade_left = 0;

    desk.add(&mut track, 0..PIECE);
    assert!(track.fading.is_some());
    assert_eq!(dropped.load(Relaxed), 0);

    drop(desk.instruments.pop());
    assert_eq!(dropped.load(Relaxed), 0b01);
    // Still fading: not yet.
    track.fade_left = 3;
    desk.add(&mut track, 0..PIECE);
    assert!(track.fading.is_some() && desk.instruments.pop().is_err());
    track.fade_left = 0;
    desk.add(&mut track, 0..PIECE);
    assert!(track.fading.is_none());
    assert_eq!(dropped.load(Relaxed), 0b01);
    drop(desk.instruments.pop());
    assert_eq!(dropped.load(Relaxed), 0b11);
    desk.add(&mut track, 0..PIECE);
    assert!(desk.instruments.pop().is_err());
}

/// The slots of `strip` over one stretch of `frames`, as a job runs them.
fn run_slots(strip: &mut Strip, frames: usize) {
    let mut bufs: [Box<[f32]>; 6] = std::array::from_fn(|_| buffer());
    let [left, right, spare_l, spare_r, dry_l, dry_r] = &mut bufs;
    let mut io = Io {
        left: &mut left[..frames],
        right: &mut right[..frames],
        spare_l,
        spare_r,
        dry_l,
        dry_r,
        ctx: EffectContext::at_tempo(120.0),
        fade_frames: 32,
        keys: Keys::NONE,
        listen: None,
    };
    strip.inserts(&mut io, None, false);
}

/// The effects that have faded out (one in a slot that ran, one in a slot that rested) stay
/// in their slots while the ring is full, and come back once there is room, each once.
#[test]
fn faded_effects_wait_in_their_slots_for_room_in_the_ring() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let mut desk = Desk::new(2);
    let mut track = left_by_a_job(0.0, Cut::Absent);
    let ring = &mut desk.retired_effects;
    track
        .strip
        .set_effect(0, Some(counted(0, &dropped)), 0, ring);
    track
        .strip
        .set_effect(0, Some(counted(1, &dropped)), 32, ring);
    track
        .strip
        .set_effect(1, Some(counted(2, &dropped)), 0, ring);
    track
        .strip
        .set_effect(1, Some(counted(3, &dropped)), 32, ring);
    assert!(desk.effects.pop().is_err());

    // While they fade out nothing is owed.
    run_slots(&mut track.strip, 16);
    desk.add(&mut track, 0..PIECE);
    assert!(desk.effects.pop().is_err());

    // The fades end with no room in the ring.
    for id in [4, 5] {
        desk.retired_effects
            .push(counted(id, &dropped))
            .ok()
            .unwrap();
    }
    run_slots(&mut track.strip, 16);
    desk.add(&mut track, 0..PIECE);
    assert_eq!(dropped.load(Relaxed), 0);

    // Room for one: the first slot's; then the other's.
    drop(desk.effects.pop());
    assert_eq!(dropped.load(Relaxed), 1 << 4);
    desk.add(&mut track, 0..PIECE);
    drop(desk.effects.pop());
    assert_eq!(dropped.load(Relaxed), 1 << 4 | 1 << 5);
    drop(desk.effects.pop());
    assert_eq!(dropped.load(Relaxed), 1 << 4 | 1 << 5 | 1 << 0);
    assert!(desk.effects.pop().is_err());
    desk.add(&mut track, 0..PIECE);
    drop(desk.effects.pop());
    assert_eq!(dropped.load(Relaxed), 1 << 4 | 1 << 5 | 1 << 0 | 1 << 2);
    // Nothing more, also after the slots ran again.
    run_slots(&mut track.strip, 16);
    desk.add(&mut track, 0..PIECE);
    assert!(desk.effects.pop().is_err());
    drop(track);
    assert_eq!(dropped.load(Relaxed), 0b11_1111);
}

/// The slots of a frozen track rest without running: an effect taken out of one meanwhile
/// still comes back.
#[test]
fn an_effect_swapped_on_a_strip_that_rests_comes_back() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let mut desk = Desk::new(2);
    let mut track = left_by_a_job(0.0, Cut::Absent);
    let ring = &mut desk.retired_effects;
    track
        .strip
        .set_effect(0, Some(counted(0, &dropped)), 0, ring);
    track
        .strip
        .set_effect(0, Some(counted(1, &dropped)), 32, ring);
    track.strip.slots_rest();
    desk.add(&mut track, 0..PIECE);
    drop(desk.effects.pop());
    assert_eq!(dropped.load(Relaxed), 1);
    desk.add(&mut track, 0..PIECE);
    assert!(desk.effects.pop().is_err());
}

/// What the clips of the tracks want of the read-ahead thread goes out in the order the
/// tracks are merged in.
#[test]
fn wants_go_out_in_the_order_of_the_tracks() {
    let mut desk = Desk::new(4);
    let mut tracks: Vec<Track> = (0..3).map(|_| left_by_a_job(0.0, Cut::Absent)).collect();
    for (i, track) in tracks.iter_mut().enumerate() {
        track.clips.leave_want(StreamWant {
            track: i as u32,
            generation: 1,
            map_gen: 0,
            anchor_sec: 0.0,
            frame: 100 + i as u64,
            loop_ticks: None,
        });
    }
    for i in [2, 0, 1] {
        desk.add(&mut tracks[i], 0..PIECE);
    }
    let asked: Vec<u32> = std::iter::from_fn(|| desk.asked.pop().ok())
        .map(|want| want.track)
        .collect();
    assert_eq!(asked, [2, 0, 1]);
    for track in tracks.iter_mut() {
        desk.add(track, 0..PIECE);
    }
    assert!(desk.asked.pop().is_err());
}
