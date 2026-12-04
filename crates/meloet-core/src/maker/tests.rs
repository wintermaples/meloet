//! The maker against a real store in temporary folders: files with clicks go in, and the
//! made files are read back.

use std::f64::consts::TAU;
use std::sync::mpsc::Receiver;

use meloet_engine::song_frame;
use meloet_model::{FileClock, Meter, SourceTempo, Tempo, TempoMap, TempoPoint, Timeline};

use super::*;
use crate::audiofiles::wav::WavPcm;
use crate::made::Place;
use crate::settings::temp_dir;

const RATE: u32 = 48_000;
const BAR: u64 = 7_680;
const WAIT: Duration = Duration::from_secs(60);

struct Rig {
    store: Arc<AudioStore>,
    maker: Maker,
    news: Receiver<MadeNews>,
    cache: PathBuf,
    sources: Vec<([u8; 16], String)>,
}

impl Rig {
    fn new(label: &str) -> Rig {
        let cache = temp_dir(&format!("{label}-cache"));
        let store = Arc::new(
            AudioStore::new(Some(temp_dir(&format!("{label}-state"))))
                .with_cache(Some(cache.clone())),
        );
        let (tx, news) = mpsc::channel();
        let maker = Maker::spawn(store.clone(), move |news| {
            let _ = tx.send(news);
        })
        .unwrap();
        Rig {
            store,
            maker,
            news,
            cache,
            sources: Vec::new(),
        }
    }

    /// A mono file of the song, in the work place.
    fn file(&mut self, n: u8, samples: &[f32]) -> [u8; 16] {
        let name = format!("{n}.wav");
        let work = self.store.work_dir().unwrap();
        let mut wav = CacheWav::create(&work.join(&name), RATE, 1).unwrap();
        wav.write(samples).unwrap();
        wav.finish().unwrap();
        self.sources.push(([n; 16], name));
        self.store.set_sources(self.sources.clone());
        [n; 16]
    }

    fn uids(&self) -> Vec<[u8; 16]> {
        self.sources.iter().map(|s| s.0).collect()
    }

    fn want(&self, plans: &[&MadePlan]) {
        let plans = plans.iter().map(|&p| p.clone()).collect();
        self.maker.want(plans, self.uids());
    }

    /// The news up to the first one `done` says yes to.
    fn until(&self, what: &str, mut done: impl FnMut(&MadeNews) -> bool) -> Vec<MadeNews> {
        let mut seen = Vec::new();
        loop {
            let news =
                (self.news.recv_timeout(WAIT)).unwrap_or_else(|_| panic!("{what}: {seen:?}"));
            seen.push(news);
            if done(seen.last().unwrap()) {
                return seen;
            }
        }
    }

    fn until_ready(&self, key: MadeKey) -> Vec<MadeNews> {
        self.until(
            "ready",
            |n| matches!(n, MadeNews::Ready(keys) if keys.contains(&key)),
        )
    }

    fn made(&self, key: &MadeKey) -> Vec<f32> {
        let mut file = self.store.open_made(key, RATE).expect("the made file");
        let mut out = vec![0.0; file.frames() as usize];
        assert_eq!(file.read(0, &mut out).unwrap(), out.len());
        out
    }

    fn files(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = files_of(&self.cache.join(folder))
            .map(|(path, _)| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn steady(centi: u32) -> Timeline {
    Timeline::new(Tempo::from_centi(centi).unwrap(), Meter::FOUR_FOUR)
}

/// The plan of a clip from `start` to `end` of `song` whose take starts at its start, with
/// the file's frame 0. `sync`: the tempo the file was played to, for a clip that follows.
fn plan(
    uid: [u8; 16],
    key: u8,
    song: &Timeline,
    sync: Option<u32>,
    (start, end): (u64, u64),
    semitones: f32,
) -> MadePlan {
    let map = Arc::new(TempoMap::new(song));
    let rate = f64::from(RATE);
    let frames = song_frame(&map, end as f64, rate) - song_frame(&map, start as f64, rate);
    let place = match sync {
        Some(centi) => {
            let sync = SourceTempo::steady(Tempo::from_centi(centi).unwrap());
            Place::Follow {
                clock: FileClock::new(start as i64, 0.0, rate, Some(&sync)),
                start_sec: map.seconds_at(start as f64),
                map,
            }
        }
        None => Place::Straight { file_frame: 0 },
    };
    MadePlan {
        tune: None,
        fixes: Vec::new(),
        warp: meloet_model::WarpMap::default(),
        key: [key; 32],
        clip: u32::from(key),
        audio: 100 + u32::from(key),
        uid,
        sample_rate: RATE,
        start,
        end,
        frames,
        place,
        file_end: i64::MAX,
        semitones,
        keep_formant: semitones != 0.0,
        method: meloet_model::PitchMethod::Psola,
    }
}

/// A voice-like tone: ten harmonics falling by 1/n.
fn voice(frames: usize, hz: f64) -> Vec<f32> {
    (0..frames)
        .map(|i| {
            let t = i as f64 / f64::from(RATE);
            (1..=10)
                .map(|h| (TAU * hz * f64::from(h) * t).sin() / f64::from(h))
                .sum::<f64>() as f32
                * 0.25
        })
        .collect()
}

/// The strongest frequency of `x` between `lo` and `hi`, to 0.05 Hz.
fn peak_hz(x: &[f32], lo: f64, hi: f64) -> f64 {
    let level = |hz: f64| {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, &v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (TAU * i as f64 / x.len() as f64).cos();
            let a = TAU * hz * i as f64 / f64::from(RATE);
            re += w * f64::from(v) * a.cos();
            im += w * f64::from(v) * a.sin();
        }
        re * re + im * im
    };
    let mut best = (lo, 0.0);
    let mut hz = lo;
    while hz <= hi {
        let l = level(hz);
        if l > best.1 {
            best = (hz, l);
        }
        hz += 0.05;
    }
    best.0
}

#[test]
fn a_tuned_clip_is_made_as_long_as_it_is_with_its_voice_on_the_note() {
    use crate::made::TunePlan;
    let mut rig = Rig::new("maker-tune");
    // Two seconds of a voice 30 cents under the A at 220 Hz, with a click before it.
    let flat = 220.0 * 2f64.powf(-30.0 / 1200.0);
    let mut file = vec![0.0f32; 24_000];
    add_click(&mut file, 12_000);
    file.extend(voice(96_000, flat));
    let uid = rig.file(1, &file);
    let song = steady(12_000);
    let mut scale = [false; 12];
    for n in [0, 2, 4, 5, 7, 9, 11] {
        scale[n] = true;
    }
    // Five beats at 120: 2.5 s.
    let tuned = |key: u8, strength: u8| MadePlan {
        tune: Some(TunePlan { scale, strength }),
        ..plan(uid, key, &song, None, (0, 5 * 1_920), 0.0)
    };
    let (full, half) = (tuned(1, 100), tuned(2, 50));
    rig.want(&[&full, &half]);
    let news = rig.until_ready(full.key);
    // The percent is told while the pitch is looked for and while the clip is made.
    assert!(news.iter().any(|n| matches!(n, MadeNews::Work(_))));
    rig.until_ready(half.key);
    for (plan, want) in [(&full, 220.0), (&half, 220.0 * 2f64.powf(-15.0 / 1200.0))] {
        let made = rig.made(&plan.key);
        assert_eq!(made.len() as u64, plan.frames);
        assert_eq!(made.len(), 120_000);
        let hz = peak_hz(&made[48_000..96_000], 200.0, 230.0);
        let off = 1200.0 * (hz / want).log2();
        println!(
            "strength {}: {hz:.2} Hz, {off:+.1} cents",
            plan.tune.unwrap().strength
        );
        assert!(off.abs() < 10.0, "{hz} for {want}");
        // The click is where it was.
        let click = click_at(&made[..24_000]);
        let was = click_at(&file[..24_000]);
        assert!((click - was).abs() < 48.0, "{click} {was}");
    }
}

#[test]
fn a_take_with_fixes_is_made_with_the_fixed_note_moved_and_the_other_as_it_was() {
    use meloet_stretch::Fix;
    let mut rig = Rig::new("maker-fix");
    // Half a second of silence, a second at 220 Hz, a second at 330 Hz.
    let mut file = vec![0.0f32; 24_000];
    file.extend(voice(48_000, 220.0));
    file.extend(voice(48_000, 330.0));
    let uid = rig.file(1, &file);
    let song = steady(12_000);
    // Five beats at 120: 2.5 s. The first note goes up two semitones.
    let fixed = MadePlan {
        fixes: vec![Fix {
            from: 24_000.0,
            to: 72_000.0,
            semitones: 2.0,
            flatten: 0.0,
        }],
        ..plan(uid, 1, &song, None, (0, 5 * 1_920), 0.0)
    };
    rig.want(&[&fixed]);
    rig.until_ready(fixed.key);
    let made = rig.made(&fixed.key);
    assert_eq!(made.len(), 120_000);
    let moved = peak_hz(&made[33_600..62_400], 200.0, 280.0);
    let stayed = peak_hz(&made[81_600..110_400], 300.0, 360.0);
    println!("the fixed note {moved:.2} Hz, the other {stayed:.2} Hz");
    let want = 220.0 * 2f64.powf(2.0 / 12.0);
    assert!((1200.0 * (moved / want).log2()).abs() < 10.0, "{moved}");
    assert!((1200.0 * (stayed / 330.0).log2()).abs() < 10.0, "{stayed}");
}

#[test]
fn a_clip_moved_as_a_whole_with_a_fix_is_made_by_the_voices_engine() {
    use meloet_stretch::Fix;
    let mut rig = Rig::new("maker-voice-whole");
    // A click in the silence, a second at 220 Hz, a second at 330 Hz.
    let mut file = vec![0.0f32; 24_000];
    add_click(&mut file, 12_000);
    file.extend(voice(48_000, 220.0));
    file.extend(voice(48_000, 330.0));
    let uid = rig.file(1, &file);
    let song = steady(12_000);
    // Two semitones up as a whole, the voice keeping its character; the first note one more.
    let both = MadePlan {
        fixes: vec![Fix {
            from: 24_000.0,
            to: 72_000.0,
            semitones: 1.0,
            flatten: 0.0,
        }],
        ..plan(uid, 1, &song, None, (0, 5 * 1_920), 2.0)
    };
    assert!(both.keep_formant);
    assert_eq!(both.voice_frame(), Some(0));
    rig.want(&[&both]);
    rig.until_ready(both.key);
    let made = rig.made(&both.key);
    assert_eq!(made.len(), 120_000);
    let first = peak_hz(&made[33_600..62_400], 200.0, 300.0);
    let second = peak_hz(&made[81_600..110_400], 300.0, 420.0);
    println!("the fixed note {first:.2} Hz, the other {second:.2} Hz");
    let want = (220.0 * 2f64.powf(3.0 / 12.0), 330.0 * 2f64.powf(2.0 / 12.0));
    assert!((1200.0 * (first / want.0).log2()).abs() < 10.0, "{first}");
    assert!((1200.0 * (second / want.1).log2()).abs() < 10.0, "{second}");
    // What has no pitch is the file's samples: the stretcher would not leave them so.
    assert_eq!(made[..20_000], file[..20_000]);
    // With 「声の感じを保つ」 off the stretcher makes it.
    let plain = MadePlan {
        keep_formant: false,
        ..both.clone()
    };
    assert_eq!(plain.voice_frame(), None);
}

#[test]
fn a_moved_note_is_made_before_the_wait_of_the_stretcher_is_over() {
    use meloet_stretch::Fix;
    let mut rig = Rig::new("maker-voice-wait");
    let mut file = vec![0.0f32; 12_000];
    file.extend(voice(36_000, 220.0));
    let uid = rig.file(1, &file);
    let song = steady(12_000);
    // At the play line a clip for the stretcher; four bars on, a clip with a moved note.
    let pitched = MadePlan {
        keep_formant: false,
        ..plan(uid, 1, &song, None, (0, BAR / 2), 2.0)
    };
    let fixed = MadePlan {
        fixes: vec![Fix {
            from: 12_000.0,
            to: 48_000.0,
            semitones: 1.0,
            flatten: 0.0,
        }],
        ..plan(uid, 2, &song, None, (4 * BAR, 4 * BAR + BAR / 2), 0.0)
    };
    assert!(fixed.voice_frame().is_some() && pitched.voice_frame().is_none());
    let asked = Instant::now();
    rig.want(&[&pitched, &fixed]);
    let seen = rig.until_ready(fixed.key);
    assert!(asked.elapsed() >= SETTLE_VOICE, "it waits a moment");
    assert!(
        !seen
            .iter()
            .any(|n| matches!(n, MadeNews::Ready(keys) if keys.contains(&pitched.key))),
        "the nearer clip waits longer: {seen:?}"
    );
    rig.until_ready(pitched.key);
    assert!(
        asked.elapsed() >= SETTLE,
        "the stretcher's wait is as it was"
    );
}

/// A click: a few milliseconds of a decaying 3 kHz burst starting at `at`.
fn add_click(buf: &mut [f32], at: usize) {
    for i in 0..96 {
        let t = i as f64 / f64::from(RATE);
        buf[at + i] += (0.9 * (-t * 2000.0).exp() * (TAU * 3000.0 * t).cos()) as f32;
    }
}

/// The frame where a short click sits: the centre of energy of `x` around its largest sample.
fn click_at(x: &[f32]) -> f64 {
    let top = (0..x.len())
        .max_by(|&a, &b| x[a].abs().total_cmp(&x[b].abs()))
        .unwrap();
    let (from, to) = (top.saturating_sub(480), (top + 480).min(x.len()));
    let (mut weight, mut moment) = (0.0f64, 0.0f64);
    for (i, &v) in x[from..to].iter().enumerate() {
        let e = f64::from(v) * f64::from(v);
        weight += e;
        moment += e * (from + i) as f64;
    }
    moment / weight
}

/// A file of `beats` quarter notes at 120 with a click on each but the first.
fn clicks(beats: usize) -> (Vec<f32>, Vec<usize>) {
    let mut file = vec![0.0; beats * 24_000 + 1_000];
    let at: Vec<usize> = (1..beats).map(|k| k * 24_000).collect();
    for &at in &at {
        add_click(&mut file, at);
    }
    (file, at)
}

/// How far each click of the file is from where the plan says it sounds, in frames.
fn click_offsets(plan: &MadePlan, file: &[f32], at: &[usize], made: &[f32]) -> Vec<f64> {
    (at.iter())
        .map(|&at| {
            let in_file = click_at(&file[at - 100..at + 400]) + (at - 100) as f64;
            // The frame of the clip the plan puts that frame of the file at.
            let (mut a, mut b) = (0u64, plan.frames);
            while b - a > 1 {
                let mid = (a + b) / 2;
                if plan.file_frame_at(mid) < in_file {
                    a = mid
                } else {
                    b = mid
                }
            }
            let (lo, hi) = (
                a.saturating_sub(2_000) as usize,
                (a as usize + 2_000).min(made.len()),
            );
            click_at(&made[lo..hi]) + lo as f64 - a as f64
        })
        .collect()
}

#[test]
fn a_stretched_clip_is_made_after_a_while_and_its_clicks_are_where_the_song_has_them() {
    let mut rig = Rig::new("stretch");
    let (file, at) = clicks(8);
    let uid = rig.file(1, &file);
    // Played to 120, in a song at 96: two bars of the song are 5 seconds.
    let slow = plan(uid, 1, &steady(9_600), Some(12_000), (BAR, 3 * BAR), 0.0);
    assert_eq!(slow.frames, 240_000);
    let asked = Instant::now();
    rig.want(&[&slow]);
    let news = rig.until_ready(slow.key);
    assert!(asked.elapsed() >= SETTLE, "it waits before it starts");
    let job = |percent| MakerJob {
        clip: 1,
        audio: 101,
        percent,
    };
    assert_eq!(news[0], MadeNews::Work(vec![job(0)]));
    assert_eq!(news[news.len() - 1], MadeNews::Ready(vec![slow.key]));
    assert_eq!(
        rig.until("no work", |n| matches!(n, MadeNews::Work(_)))
            .pop(),
        Some(MadeNews::Work(vec![]))
    );
    assert_eq!(rig.maker.waiting(), 0);
    assert_eq!(rig.files(CACHE_MADE), [format!("{}.wav", hex(&slow.key))]);

    let made = rig.made(&slow.key);
    assert_eq!(made.len(), 240_000);
    let off = click_offsets(&slow, &file, &at, &made);
    eprintln!("x0.8: clicks off by {off:.1?} frames");
    assert!(off.iter().all(|o| o.abs() < 48.0), "{off:?}");
    // The beats of the file are the beats of the song: 30000 frames apart at 96.
    let second = click_at(&made[59_000..61_000]) + 59_000.0;
    assert!((second - 60_000.0).abs() < 48.0, "{second}");

    // In a song that gets faster, from 96 to 144 over four bars, and a semitone up.
    let ramp = Timeline {
        head_ramp: true,
        tempo_points: vec![TempoPoint {
            tick: 4 * BAR,
            tempo: Tempo::from_centi(14_400).unwrap(),
            ramp: false,
        }],
        ..steady(9_600)
    };
    for (key, semitones) in [(2, 0.0), (3, 1.0)] {
        let faster = plan(uid, key, &ramp, Some(12_000), (BAR, 3 * BAR), semitones);
        rig.want(&[&faster]);
        rig.until_ready(faster.key);
        let made = rig.made(&faster.key);
        assert_eq!(made.len() as u64, faster.frames);
        let off = click_offsets(&faster, &file, &at, &made);
        eprintln!("a ramp, {semitones:+}: clicks off by {off:.1?} frames");
        assert!(off.iter().all(|o| o.abs() < 48.0), "{off:?}");
    }
}

/// A warped clip at the file's own speed. The click a marker moved sounds where
/// the marker says, and the clicks its neighbours hold stay where they were.
#[test]
fn a_warped_clip_is_made_with_its_clicks_where_the_markers_put_them() {
    use meloet_model::{WarpMap, WarpMarker};
    let mut rig = Rig::new("warp");
    let (file, at) = clicks(8);
    let uid = rig.file(1, &file);
    let m = |src: u64, at: u64| WarpMarker { src, at };
    // The click of 72 000 a sixteenth late; a click at 144 000 a little early.
    let markers = [
        m(48_000, 48_000),
        m(72_000, 78_000),
        m(96_000, 96_000),
        m(120_000, 120_000),
        m(144_000, 141_000),
        m(168_000, 168_000),
    ];
    let warped = MadePlan {
        warp: WarpMap::new(&markers, 1.0),
        ..plan(uid, 1, &steady(12_000), None, (0, 2 * BAR), 0.0)
    };
    assert_eq!(warped.frames, 192_000);
    rig.want(&[&warped]);
    rig.until_ready(warped.key);
    let made = rig.made(&warped.key);
    assert_eq!(made.len(), 192_000);
    let off = click_offsets(&warped, &file, &at, &made);
    eprintln!("warp: clicks off by {off:.1?} frames");
    assert!(off.iter().all(|o| o.abs() < 48.0), "{off:?}");
    for want in [
        24_000.0, 48_000.0, 78_000.0, 96_000.0, 120_000.0, 141_000.0, 168_000.0,
    ] {
        let (lo, hi) = (want as usize - 1_000, want as usize + 1_000);
        let found = click_at(&made[lo..hi]) + lo as f64;
        assert!((found - want).abs() < 48.0, "{found} for {want}");
    }
}

#[test]
fn what_was_made_while_a_file_was_found_with_other_contents_is_not_kept() {
    let mut rig = Rig::new("found-meanwhile");
    let uid = rig.file(1, &clicks(4).0);
    let up = plan(uid, 7, &steady(12_000), None, (0, BAR / 2), 2.0);
    let path = rig.store.made_path(&up.key).unwrap();
    let cancel = AtomicBool::new(false);
    // 「さがす…」 takes a file with other contents while the audio is made.
    let store = rig.store.clone();
    let mut found = false;
    let mut wrote = || {
        if !std::mem::replace(&mut found, true) {
            store.drop_cache(&[2; 16]);
        }
    };
    let made = render_plan(&rig.store, &up, &path, &mut wrote, &mut |_| {}, &cancel);
    assert!(matches!(made, Ok(Rendered::Cancelled)));
    assert!(rig.files(CACHE_MADE).is_empty());
    // Made again: kept.
    let made = render_plan(&rig.store, &up, &path, &mut || {}, &mut |_| {}, &cancel);
    assert!(matches!(made, Ok(Rendered::Made)));
    assert!(path.is_file());
}

#[test]
fn what_is_in_the_cache_is_not_made_again() {
    let mut rig = Rig::new("again");
    let uid = rig.file(1, &clicks(4).0);
    let up = plan(uid, 7, &steady(12_000), None, (0, BAR / 2), 2.0);
    rig.want(&[&up]);
    rig.until_ready(up.key);
    let first = fs::metadata(rig.store.made_path(&up.key).unwrap()).unwrap();
    // Not wanted (the value was changed back), then wanted again (undo).
    rig.want(&[]);
    rig.until("no work", |n| *n == MadeNews::Work(vec![]));
    let asked = Instant::now();
    rig.want(&[&up]);
    assert_eq!(
        rig.news.recv_timeout(WAIT),
        Ok(MadeNews::Ready(vec![up.key]))
    );
    assert!(asked.elapsed() < SETTLE, "said at once");
    assert!(
        rig.news.recv_timeout(SETTLE * 2).is_err(),
        "and nothing is made"
    );
    let second = fs::metadata(rig.store.made_path(&up.key).unwrap()).unwrap();
    assert_eq!(first.len(), second.len());
    assert_eq!(rig.files(CACHE_MADE).len(), 1);
}

#[test]
fn a_plan_that_is_no_longer_wanted_is_given_up_in_the_middle() {
    let mut rig = Rig::new("giveup");
    // Two minutes: long enough to be caught in the middle.
    let long = rig.file(1, &vec![0.1; 120 * RATE as usize]);
    let short = rig.file(2, &clicks(2).0);
    let old = plan(long, 1, &steady(12_000), None, (0, 60 * BAR), 3.0);
    let new = plan(short, 2, &steady(12_000), None, (0, BAR / 4), 3.0);
    rig.want(&[&old]);
    let began =
        |n: &MadeNews| matches!(n, MadeNews::Work(jobs) if jobs.iter().any(|j| j.percent > 0));
    let seen = rig.until("a percent", began);
    assert!(!seen.iter().any(|n| matches!(n, MadeNews::Ready(_))));
    assert!(
        rig.files(CACHE_MADE)
            .iter()
            .any(|name| name.ends_with(".part"))
    );
    assert_eq!(rig.maker.waiting(), 1);
    // The value changed: other audio is wanted, the old plan is dropped.
    rig.want(&[&new]);
    let seen = rig.until_ready(new.key);
    assert!(
        !seen
            .iter()
            .any(|n| matches!(n, MadeNews::Ready(keys) if keys.contains(&old.key)))
    );
    assert!(seen.contains(&MadeNews::Work(vec![MakerJob {
        clip: 2,
        audio: 102,
        percent: 0
    }])));
    assert_eq!(rig.files(CACHE_MADE), [format!("{}.wav", hex(&new.key))]);

    // Dropping the maker in the middle leaves no file behind either.
    rig.want(&[&old]);
    rig.until("a percent", began);
    let Rig { maker, cache, .. } = rig;
    drop(maker);
    let left: Vec<_> = files_of(&cache.join(CACHE_MADE)).collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn the_clip_nearest_to_the_play_line_is_made_first() {
    let mut rig = Rig::new("near");
    let uid = rig.file(1, &clicks(4).0);
    let song = steady(12_000);
    let plans: Vec<MadePlan> = (0..4u8)
        .map(|k| {
            plan(
                uid,
                k + 1,
                &song,
                None,
                (u64::from(k) * 4 * BAR, u64::from(k) * 4 * BAR + BAR / 4),
                1.0,
            )
        })
        .collect();
    // In the third clip: it, the one ahead, then the ones behind, the nearer first.
    rig.maker.set_near(8 * BAR + 10);
    rig.want(&plans.iter().collect::<Vec<_>>());
    let mut order = Vec::new();
    while order.len() < 4 {
        if let MadeNews::Ready(keys) = rig.news.recv_timeout(WAIT).unwrap() {
            order.extend(keys.iter().map(|k| k[0]));
        }
    }
    assert_eq!(order, [3, 4, 2, 1]);
}

#[test]
fn a_file_that_is_not_there_yet_is_tried_again_when_the_store_has_more() {
    let mut rig = Rig::new("later");
    let gone = plan([9; 16], 1, &steady(12_000), None, (0, BAR / 4), 1.0);
    rig.want(&[&gone]);
    // It fails without a word, and is no work that anybody waits for.
    rig.until("no work", |n| *n == MadeNews::Work(vec![]));
    assert_eq!(rig.maker.waiting(), 0);
    rig.file(9, &clicks(2).0);
    rig.maker.retry();
    rig.until_ready(gone.key);
}

fn put(path: &Path, bytes: usize, age: Duration, now: SystemTime) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![0u8; bytes]).unwrap();
    let file = fs::File::options().append(true).open(path).unwrap();
    file.set_modified(now - age).unwrap();
}

#[test]
fn the_cache_loses_its_oldest_files_over_the_limit_and_never_what_the_song_uses() {
    let cache = temp_dir("trim");
    let now = SystemTime::now();
    let hours = |h: u64| Duration::from_secs(3_600 * h);
    let used_uid = hex(&[1u8; 16]);
    let used_key = hex(&[2u8; 32]);
    let files = [
        (CACHE_AUDIO, format!("{used_uid}-48000.wav"), 4_000, 90),
        (CACHE_PEAKS, format!("{used_uid}.peaks"), 100, 90),
        (CACHE_MADE, format!("{used_key}.wav"), 4_000, 80),
        (CACHE_AUDIO, "aa-48000.wav".to_owned(), 3_000, 70),
        (CACHE_MADE, "bb.wav".to_owned(), 3_000, 50),
        (CACHE_PEAKS, "aa.peaks".to_owned(), 100, 60),
        (CACHE_MADE, "cc.wav".to_owned(), 3_000, 1),
    ];
    for (folder, name, bytes, age) in &files {
        put(&cache.join(folder).join(name), *bytes, hours(*age), now);
    }
    let there = |folder: &str, name: &str| cache.join(folder).join(name).is_file();
    let used = |folder: &str, name: &str| match folder {
        CACHE_MADE => name == format!("{used_key}.wav"),
        _ => name.starts_with(&used_uid),
    };
    // Under the limit nothing goes.
    assert_eq!(trim_cache(&cache, 17_200, &used, now), 0);
    // 17200 bytes are there; under 12000 the three oldest that are not used go.
    assert_eq!(trim_cache(&cache, 12_000, &used, now), 6_100);
    assert!(!there(CACHE_AUDIO, "aa-48000.wav") && !there(CACHE_MADE, "bb.wav"));
    assert!(!there(CACHE_PEAKS, "aa.peaks") && there(CACHE_MADE, "cc.wav"));
    // With no room at all only what the song uses stays, and it counts as used now.
    assert_eq!(trim_cache(&cache, 0, &used, now), 3_000);
    for (folder, name, _, _) in &files[..3] {
        assert!(there(folder, name), "{name}");
        let at = fs::metadata(cache.join(folder).join(name))
            .unwrap()
            .modified()
            .unwrap();
        assert!(now.duration_since(at).unwrap() < Duration::from_secs(1));
    }
    assert!(
        files[3..]
            .iter()
            .all(|(folder, name, _, _)| !there(folder, name))
    );

    // What was left half written long ago goes at the start; a fresh one may be another
    // meloet's.
    put(
        &cache.join(CACHE_MADE).join("old.wav.part"),
        10,
        hours(1),
        now,
    );
    put(
        &cache.join(CACHE_AUDIO).join("old.wav.part"),
        10,
        hours(1),
        now,
    );
    put(
        &cache.join(CACHE_MADE).join("new.wav.part"),
        10,
        Duration::from_secs(5),
        now,
    );
    remove_left_parts(&cache, now);
    assert!(!there(CACHE_MADE, "old.wav.part") && !there(CACHE_AUDIO, "old.wav.part"));
    assert!(there(CACHE_MADE, "new.wav.part"));
    assert!(there(CACHE_MADE, &format!("{used_key}.wav")));
}

#[test]
fn the_cache_leaves_a_file_being_written_and_takes_a_gone_writers_first() {
    let cache = temp_dir("trim-new-files");
    let now = SystemTime::now();
    let hours = |h: u64| Duration::from_secs(3_600 * h);
    let writing = format!(".meloet-{}-1.aa.peaks.tmp", std::process::id());
    let left = ".meloet-4000000000-1.bb.peaks.tmp";
    put(
        &cache.join(CACHE_PEAKS).join(&writing),
        5_000,
        hours(9),
        now,
    );
    put(&cache.join(CACHE_PEAKS).join(left), 5_000, hours(1), now);
    put(
        &cache.join(CACHE_PEAKS).join("cc.peaks"),
        100,
        hours(5),
        now,
    );
    let there = |name: &str| cache.join(CACHE_PEAKS).join(name).is_file();
    let used = |_: &str, _: &str| false;
    // Only the file that is whole counts, and it is under the limit.
    trim_cache(&cache, 100, &used, now);
    assert!(there(&writing) && !there(left) && there("cc.peaks"));
    assert_eq!(trim_cache(&cache, 0, &used, now), 100);
    assert!(there(&writing) && !there("cc.peaks"));
    let _ = fs::remove_dir_all(cache);
}

#[test]
fn the_maker_keeps_the_cache_under_its_limit() {
    let mut rig = Rig::new("limit");
    let uid = rig.file(1, &clicks(4).0);
    let now = SystemTime::now();
    let day = Duration::from_secs(86_400);
    // Left from other songs, and the decoded audio of this one.
    put(
        &rig.cache.join(CACHE_MADE).join("other.wav"),
        50_000,
        day,
        now,
    );
    put(
        &rig.cache.join(CACHE_AUDIO).join("other-48000.wav"),
        50_000,
        day * 2,
        now,
    );
    let own = format!("{}-48000.wav", hex(&uid));
    put(
        &rig.cache.join(CACHE_AUDIO).join(&own),
        50_000,
        day * 3,
        now,
    );
    rig.maker.set_cache_limit(60_000);
    let first = plan(uid, 1, &steady(12_000), None, (0, BAR / 4), 1.0);
    rig.want(&[&first]);
    rig.until_ready(first.key);
    rig.until("no work", |n| *n == MadeNews::Work(vec![]));
    // The made file is 96 kB by itself: everything that is not this song's went.
    assert_eq!(rig.files(CACHE_MADE), [format!("{}.wav", hex(&first.key))]);
    assert_eq!(rig.files(CACHE_AUDIO), [own.as_str()]);
    // Another value: what was made for the first is not used any more, and goes.
    let second = plan(uid, 2, &steady(12_000), None, (0, BAR / 4), 2.0);
    rig.want(&[&second]);
    rig.until_ready(second.key);
    rig.until("no work", |n| *n == MadeNews::Work(vec![]));
    assert_eq!(rig.files(CACHE_MADE), [format!("{}.wav", hex(&second.key))]);
    assert_eq!(rig.files(CACHE_AUDIO), [own.as_str()]);
    assert!(WavPcm::open(&rig.store.made_path(&second.key).unwrap()).is_ok());
}

#[test]
fn references_heard_before_go_from_the_cache_and_the_one_heard_now_stays() {
    use crate::reference::CACHE_REFERENCE;
    let mut rig = Rig::new("reference");
    let uid = rig.file(1, &clicks(4).0);
    let now = SystemTime::now();
    let day = Duration::from_secs(86_400);
    let heard = [9u8; 16];
    let heard_wav = rig
        .cache
        .join(CACHE_REFERENCE)
        .join(format!("{}-48000.wav", hex(&heard)));
    put(&heard_wav, 50_000, day * 3, now);
    put(&heard_wav.with_extension("json"), 100, day * 3, now);
    put(
        &rig.cache.join(CACHE_REFERENCE).join("aa-48000.wav"),
        50_000,
        day,
        now,
    );
    put(
        &rig.cache.join(CACHE_REFERENCE).join("aa-48000.json"),
        100,
        day,
        now,
    );
    rig.store.set_reference(Some((heard, heard_wav.clone())));
    rig.maker.set_cache_limit(60_000);
    let first = plan(uid, 1, &steady(12_000), None, (0, BAR / 4), 1.0);
    rig.want(&[&first]);
    rig.until_ready(first.key);
    rig.until("no work", |n| *n == MadeNews::Work(vec![]));
    let mut stay = [
        format!("{}-48000.json", hex(&heard)),
        format!("{}-48000.wav", hex(&heard)),
    ];
    stay.sort();
    assert_eq!(rig.files(CACHE_REFERENCE), stay);

    // A reference cut off half made long ago goes at the start.
    let part = rig.cache.join(CACHE_REFERENCE).join("bb-48000.wav.part");
    put(&part, 10, Duration::from_secs(3_600), now);
    remove_left_parts(&rig.cache, now);
    assert!(!part.exists());
}

#[test]
fn what_left_the_table_since_the_cache_was_looked_through_is_not_the_oldest() {
    let mut rig = Rig::new("left");
    let uid = rig.file(1, &clicks(4).0);
    let now = SystemTime::now();
    let day = Duration::from_secs(86_400);
    let first = plan(uid, 1, &steady(12_000), None, (0, BAR / 4), 1.0);
    let second = plan(uid, 2, &steady(12_000), None, (0, BAR / 4), 2.0);
    let first_name = format!("{}.wav", hex(&first.key));
    // Made on another day for the value the song has when it is opened; and what a
    // song that is not open left yesterday.
    put(
        &rig.cache.join(CACHE_MADE).join(&first_name),
        50_000,
        day * 3,
        now,
    );
    put(
        &rig.cache.join(CACHE_MADE).join("other.wav"),
        50_000,
        day,
        now,
    );
    // The cache is looked through at the first table, and then not for a while.
    rig.want(&[]);
    rig.want(&[&first]);
    rig.until_ready(first.key);
    rig.maker.set_cache_limit(150_000);
    // Another value at once. Its file (96 kB) puts the cache over the limit.
    rig.want(&[&second]);
    rig.until_ready(second.key);
    rig.until("no work", |n| *n == MadeNews::Work(vec![]));
    let mut stay = [first_name, format!("{}.wav", hex(&second.key))];
    stay.sort();
    assert_eq!(rig.files(CACHE_MADE), stay);
}

/// A measuring tool: `cargo test -p meloet-core --release --lib -- how_fast --ignored --nocapture`.
#[test]
#[ignore = "a measuring tool"]
fn how_fast_a_minute_of_stereo_is_made() {
    let mut rig = Rig::new("speed");
    let frames = 60 * RATE as usize;
    // Something like a voice: a few partials that move, not the same on both sides.
    let voice = |i: usize, side: usize| {
        let t = i as f64 / f64::from(RATE);
        let f = 180.0 + 40.0 * (t * 0.7).sin() + 7.0 * side as f64;
        let wave = 0.2 * (TAU * f * t).sin() + 0.1 * (TAU * 2.0 * f * t).sin();
        (wave + 0.05 * (TAU * 3.0 * f * t).sin()) as f32
    };
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| [voice(i, 0), voice(i, 1)])
        .collect();
    let work = rig.store.work_dir().unwrap();
    let mut wav = CacheWav::create(&work.join("v.wav"), RATE, 2).unwrap();
    wav.write(&samples).unwrap();
    wav.finish().unwrap();
    rig.sources.push(([5; 16], "v.wav".to_owned()));
    rig.store.set_sources(rig.sources.clone());
    let song = steady(12_000);
    for (key, sync, semitones, what) in [
        (1, Some(9_600), 0.0, "stretched x1.25"),
        (2, None, 3.0, "+3 semitones, the voice kept"),
        (3, Some(9_600), 3.0, "both"),
    ] {
        let made = plan([5; 16], key, &song, sync, (0, 24 * BAR), semitones);
        let asked = Instant::now();
        rig.want(&[&made]);
        rig.until_ready(made.key);
        let took = asked.elapsed().saturating_sub(SETTLE).as_secs_f64();
        let seconds = made.frames as f64 / f64::from(RATE);
        eprintln!(
            "{what}: {seconds:.0} s of stereo made in {took:.2} s ({:.0} times as fast as it plays)",
            seconds / took
        );
    }
}

/// How long a take of three minutes waits for its sound after a note is moved, and after
/// the clip is tuned: from the plan being wanted to the made file being ready.
/// `cargo test -p meloet-core --release --lib three_minutes_of_voice -- --ignored --nocapture`
#[test]
#[ignore]
fn three_minutes_of_voice_are_made_soon_after_a_fix() {
    use crate::made::TunePlan;
    use meloet_stretch::Fix;
    let mut rig = Rig::new("maker-voice-timing");
    // Notes of 0.45 s with 0.05 s of silence after each, up and down a scale.
    let mut file = Vec::with_capacity(180 * 48_000);
    for n in 0..360 {
        let note = 57.0 + [0.0, 2.0, 4.0, 5.0, 7.0, 5.0, 4.0, 2.0][n % 8] + 0.2;
        file.extend(voice(21_600, 440.0 * 2f64.powf((note - 69.0) / 12.0)));
        file.extend(vec![0.0f32; 2_400]);
    }
    let uid = rig.file(1, &file);
    let song = steady(12_000);
    let whole = plan(uid, 1, &song, None, (0, 360 * 1_920), 0.0);
    let fix = |n: usize, semitones: f32| Fix {
        from: n as f64 * 24_000.0,
        to: n as f64 * 24_000.0 + 21_600.0,
        semitones,
        flatten: 0.0,
    };
    let time = |what: &str, plan: MadePlan, key: u8| {
        let plan = MadePlan {
            key: [key; 32],
            ..plan
        };
        let started = Instant::now();
        rig.want(&[&plan]);
        rig.until_ready(plan.key);
        println!("{what}: {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
    };
    let one = MadePlan {
        fixes: vec![fix(100, 1.0)],
        ..whole.clone()
    };
    time("one note moved", one, 1);
    let two = MadePlan {
        fixes: vec![fix(100, 1.0), fix(200, -2.0)],
        ..whole.clone()
    };
    time("a second note moved", two, 2);
    let many = MadePlan {
        fixes: (0..360).step_by(3).map(|n| fix(n, 0.5)).collect(),
        ..whole.clone()
    };
    time("120 notes moved", many, 3);
    let tuned = MadePlan {
        tune: Some(TunePlan {
            scale: [
                true, false, true, false, true, true, false, true, false, true, false, true,
            ],
            strength: 100,
        }),
        ..whole.clone()
    };
    time("tuned", tuned, 4);
}

/// The first frame from `from` on at which `x` is loud: the mean square over 5 ms is past a
/// quarter of that of a steady note of [`voice`].
fn loud_from(x: &[f32], from: usize) -> usize {
    let win = 240;
    let power = |at: usize| x[at..at + win].iter().map(|v| v * v).sum::<f32>() / win as f32;
    let steady = 0.25f32 * 0.25 * 0.775;
    (from..x.len() - win)
        .step_by(24)
        .find(|&at| power(at) > steady / 4.0)
        .unwrap_or(x.len())
}

/// A take with a note fixed in pitch and another moved in time. The pitch is
/// the voice's engine's, the time the stretcher's, in two runs.
#[test]
fn a_fixed_and_warped_take_has_its_notes_where_and_as_they_are_put() {
    use meloet_model::{WarpMap, WarpMarker};
    use meloet_stretch::Fix;
    let mut rig = Rig::new("maker-voice-warp");
    // Half a second of silence, a second at 220 Hz, half a second of silence, a second at
    // 330 Hz, half a second of silence.
    let mut file = vec![0.0f32; 24_000];
    file.extend(voice(48_000, 220.0));
    file.extend(vec![0.0f32; 24_000]);
    file.extend(voice(48_000, 330.0));
    file.extend(vec![0.0f32; 24_000]);
    let uid = rig.file(1, &file);
    let m = |src: u64, at: u64| WarpMarker { src, at };
    // The first note two semitones up; the second 0.1 s earlier, as long as it was.
    let markers = [m(24_000, 24_000), m(96_000, 91_200), m(144_000, 139_200)];
    let both = MadePlan {
        fixes: vec![Fix {
            from: 24_000.0,
            to: 72_000.0,
            semitones: 2.0,
            flatten: 0.0,
        }],
        warp: WarpMap::new(&markers, 1.0),
        ..plan(uid, 1, &steady(12_000), None, (0, 7 * 1_920), 0.0)
    };
    assert!(both.voice_then_warp());
    assert_eq!(both.voice_frame(), None);
    rig.want(&[&both]);
    rig.until_ready(both.key);
    let made = rig.made(&both.key);
    assert_eq!(made.len(), 168_000);
    let first = peak_hz(&made[33_600..62_400], 200.0, 280.0);
    let second = peak_hz(&made[100_800..129_600], 300.0, 360.0);
    let want = 220.0 * 2f64.powf(2.0 / 12.0);
    assert!((1200.0 * (first / want).log2()).abs() < 10.0, "{first}");
    assert!((1200.0 * (second / 330.0).log2()).abs() < 10.0, "{second}");
    let heads = (loud_from(&made, 0), loud_from(&made, 80_000));
    eprintln!("voice then warp: {first:.2} Hz and {second:.2} Hz, the heads at {heads:?}");
    assert!(heads.0.abs_diff(24_000) < 480, "{heads:?}");
    assert!(heads.1.abs_diff(91_200) < 480, "{heads:?}");
}
