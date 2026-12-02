//! Whether the engine renders the same as before, bit for bit: every sample, every meter after
//! every block, the heard position, what it hands back while recording and the rings for
//! listening, of the songs in `support/same/songs.rs`, as a stream renders them and as an
//! export does, in every plan of block sizes (`support/same/mod.rs`). Run in release:
//!
//! `cargo test --release -p meloet-sound --test render_same -- --ignored --nocapture`
//!
//! `MELOET_SAME` says what to do:
//! - not set: every song twice, each compared with the other;
//! - `write:<dir>`: writes a take of every song in every plan into `<dir>`;
//! - `check:<dir>`: compares with the takes in `<dir>` and fails where any part;
//! - `diff:<dir>`: as `check`, and only reports (where a change is meant to change the sound);
//! - `workers:<n>,<n>,...`: renders with each number of workers and compares with the first.
//!   The workers take part in every block. `MELOET_SAME_JITTER=<seed>` (with the engine's
//!   `dev-hooks`: `--features meloet-engine/dev-hooks`) makes the threads spin and yield for
//!   random times as they hand out the tracks.
//!
//! `MELOET_SAME_SONGS=mixer,band64` and `MELOET_SAME_PLANS=mixed,b7` choose; `MELOET_SAME_JOBS`
//! is how many render at once (4). Takes hold what the PC's libm gives for `sin` and `exp`:
//! they are the same only on the same PC and build. Write them before a change and check after.

#[path = "support/same/mod.rs"]
mod same;
mod support;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use same::{Kit, Lane, PLANS, Parted, Plan, Run, Song, Take, Values, compare, db, render, songs};

enum Task {
    Twice,
    Write(PathBuf),
    Check { dir: PathBuf, fail: bool },
    Workers(Vec<usize>),
}

impl Task {
    fn from_env() -> Task {
        let Ok(value) = std::env::var("MELOET_SAME") else {
            return Task::Twice;
        };
        let (what, rest) = value.split_once(':').unwrap_or((&value, ""));
        match what {
            "write" => Task::Write(PathBuf::from(rest)),
            "check" | "diff" => Task::Check {
                dir: PathBuf::from(rest),
                fail: what == "check",
            },
            "workers" => {
                let counts: Vec<usize> = rest
                    .split(',')
                    .map(|n| n.trim().parse().expect("workers:<n>,<n>,..."))
                    .collect();
                assert!(counts.len() >= 2, "workers: at least two counts");
                Task::Workers(counts)
            }
            _ => panic!("MELOET_SAME: write:<dir>, check:<dir>, diff:<dir> or workers:<n>,<n>"),
        }
    }
}

/// The names in `variable`, or all.
fn chosen(variable: &str, name: &str) -> bool {
    match std::env::var(variable) {
        Ok(list) => list.split(',').any(|n| n.trim() == name),
        Err(_) => true,
    }
}

fn take_path(dir: &Path, song: &Song, plan: &Plan) -> PathBuf {
    dir.join(format!("{}.{}.take", song.name, plan.name))
}

/// What one song in one plan came to.
struct Outcome {
    text: String,
    same: bool,
    /// The largest difference of what comes out, against the reference: `None` when nothing
    /// was compared.
    out_max: Option<f64>,
}

fn timed(song: &Song, run: &Run, kit: &Kit) -> (Take, f64) {
    let began = Instant::now();
    let take = render(song, run, kit);
    (take, began.elapsed().as_secs_f64())
}

fn job(task: &Task, song: &Song, plan: &'static Plan, kit: &Kit) -> Outcome {
    let name = format!("{}/{}", song.name, plan.name);
    let jitter = match std::env::var("MELOET_SAME_JITTER") {
        Ok(seed) => seed.parse().expect("MELOET_SAME_JITTER: a number"),
        Err(_) => 0,
    };
    let run = |workers| Run {
        plan,
        workers,
        jitter: if workers > 0 { jitter } else { 0 },
    };
    let compared = |reports: Vec<same::Report>, took: String| {
        let same = reports.iter().all(|r| r.same());
        let out_max = reports.iter().map(|r| r.out_max()).fold(0.0, f64::max);
        let mut text: String = reports.iter().map(|r| r.to_string()).collect();
        text.push_str(&took);
        Outcome {
            text,
            same,
            out_max: Some(out_max),
        }
    };
    match task {
        Task::Twice => {
            let (a, ta) = timed(song, &run(0), kit);
            let (b, tb) = timed(song, &run(0), kit);
            let report = compare(&name, &a, &b);
            let took = format!("         {}; {ta:.2} s, {tb:.2} s\n", a.summary());
            compared(vec![report], took)
        }
        Task::Write(dir) => {
            let (take, took) = timed(song, &run(0), kit);
            let path = take_path(dir, song, plan);
            take.write(&path).expect("the take is written");
            Outcome {
                text: format!(
                    "wrote    {name} in {took:.2} s: {}\n         {}\n",
                    path.display(),
                    take.summary()
                ),
                same: true,
                out_max: None,
            }
        }
        Task::Check { dir, .. } => {
            let path = take_path(dir, song, plan);
            let reference = match Take::read(&path) {
                Ok(take) => take,
                Err(e) => {
                    return Outcome {
                        text: format!("MISSING  {name}: {}: {e}\n", path.display()),
                        same: false,
                        out_max: Some(f64::INFINITY),
                    };
                }
            };
            let (now, took) = timed(song, &run(0), kit);
            compared(
                vec![compare(&name, &reference, &now)],
                format!("         {took:.2} s\n"),
            )
        }
        Task::Workers(counts) => {
            let (reference, took) = timed(song, &run(counts[0]), kit);
            let mut times = vec![format!("{}: {took:.2} s", counts[0])];
            let mut reports = Vec::new();
            for &workers in &counts[1..] {
                let (now, took) = timed(song, &run(workers), kit);
                times.push(format!("{workers}: {took:.2} s"));
                let label = format!("{name} workers {workers} against {}", counts[0]);
                reports.push(compare(&label, &reference, &now));
            }
            compared(reports, format!("         {}\n", times.join(", ")))
        }
    }
}

/// The largest difference of what came out, per song and plan, in dB.
fn table(songs: &[&Song], plans: &[&'static Plan], outcomes: &[Outcome]) -> String {
    let mut text = String::from("\nmost a sample of what comes out moved, dB (=: the same)\n");
    text.push_str(&format!("{:<16}", "song"));
    for plan in plans {
        text.push_str(&format!("{:>9}", plan.name));
    }
    text.push('\n');
    for (s, song) in songs.iter().enumerate() {
        text.push_str(&format!("{:<16}", song.name));
        for p in 0..plans.len() {
            let cell = match outcomes[s * plans.len() + p].out_max {
                None => "-".to_string(),
                Some(0.0) => "=".to_string(),
                Some(max) if max.is_finite() => format!("{:.1}", db(max)),
                Some(_) => "inf".to_string(),
            };
            text.push_str(&format!("{cell:>9}"));
        }
        text.push('\n');
    }
    text
}

#[test]
#[ignore = "renders every song in every plan; run it in release"]
fn render_same() {
    let task = Task::from_env();
    if let Task::Write(dir) = &task {
        std::fs::create_dir_all(dir).expect("the folder is made");
    }
    let all = songs();
    let songs: Vec<&Song> = all
        .iter()
        .filter(|s| chosen("MELOET_SAME_SONGS", s.name))
        .collect();
    let plans: Vec<&'static Plan> = PLANS
        .iter()
        .filter(|p| chosen("MELOET_SAME_PLANS", p.name))
        .collect();
    assert!(!songs.is_empty() && !plans.is_empty(), "nothing chosen");
    let jobs: Vec<(&Song, &'static Plan)> = (songs.iter())
        .flat_map(|s| plans.iter().map(move |p| (*s, *p)))
        .collect();
    let threads: usize = std::env::var("MELOET_SAME_JOBS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(4)
        .max(1);
    let kit = Kit::new();
    let next = AtomicUsize::new(0);
    let began = Instant::now();
    let mut done: Vec<(usize, Outcome)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(jobs.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        let Some(&(song, plan)) = jobs.get(i) else {
                            break done;
                        };
                        let outcome = job(&task, song, plan, &kit);
                        print!("{}", outcome.text);
                        done.push((i, outcome));
                    }
                })
            })
            .collect();
        (workers.into_iter())
            .flat_map(|w| w.join().expect("a render panicked"))
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    assert_eq!(done.len(), jobs.len());
    let outcomes: Vec<Outcome> = done.into_iter().map(|(_, o)| o).collect();
    let parted: Vec<String> = (jobs.iter().zip(&outcomes))
        .filter(|(_, o)| !o.same)
        .map(|((s, p), _)| format!("{}/{}", s.name, p.name))
        .collect();
    if !matches!(task, Task::Write(_)) {
        print!("{}", table(&songs, &plans, &outcomes));
    }
    let first: Vec<&str> = parted.iter().take(6).map(String::as_str).collect();
    let more = if parted.len() > first.len() {
        " ..."
    } else {
        ""
    };
    let parted = format!(
        "{} of {}: {}{more}",
        parted.len(),
        jobs.len(),
        first.join(" ")
    );
    println!(
        "{} songs, {} plans, {:.1} s; parted {parted}",
        songs.len(),
        plans.len(),
        began.elapsed().as_secs_f64(),
    );
    let fail = match task {
        Task::Check { fail, .. } => fail,
        _ => true,
    };
    assert!(!fail || first.is_empty(), "parted {parted}");
}

fn lane(name: &str, width: usize, values: Values) -> Lane {
    Lane {
        name: name.to_string(),
        width,
        frames: name == "out",
        labels: Vec::new(),
        values,
    }
}

fn parted<'a>(take: &Take, other: &'a same::Report, name: &str) -> &'a Parted {
    assert!(take.lane(name).is_some());
    &(other.lanes.iter())
        .find(|(l, _)| l.name == name)
        .unwrap()
        .1
}

#[test]
fn a_take_reads_back_as_written_and_the_compare_finds_every_change() {
    let take = Take {
        lanes: vec![
            lane(
                "out",
                2,
                Values::F32(vec![0.0, 0.5, -0.25, 1.0, f32::NAN, 0.75]),
            ),
            lane("heard", 3, Values::F64(vec![1.5, 2.0, -1.0])),
            lane("events", 1, Values::Text(vec!["0 a".into(), "3 b".into()])),
        ],
    };
    let bytes = take.to_bytes();
    let back = Take::from_bytes(&bytes).unwrap();
    assert_eq!(back.to_bytes(), bytes);
    assert!(compare("t", &take, &back).same());

    // The lowest bit of one sample, and 0.0 against -0.0.
    let mut changed = back.clone();
    let Values::F32(out) = &mut changed.lanes[0].values else {
        unreachable!()
    };
    out[3] = f32::from_bits(out[3].to_bits() + 1);
    out[0] = -0.0;
    let report = compare("t", &take, &changed);
    assert!(!report.same());
    let Parted::Numbers {
        count, first, max, ..
    } = parted(&take, &report, "out")
    else {
        panic!("{report}")
    };
    assert_eq!((*count, *first), (2, 0));
    assert_eq!(*max, f64::from(f32::EPSILON));
    assert!(report.out_max() > 0.0);
    assert!(report.to_string().contains("frame 1"), "{report}");

    // A line of the events, a lane that is longer, and one that is not there.
    let mut changed = back.clone();
    changed.lanes[2].values = Values::Text(vec!["0 a".into(), "3 c".into()]);
    if let Values::F64(heard) = &mut changed.lanes[1].values {
        heard.push(4.0);
    }
    changed
        .lanes
        .push(lane("watch", 2, Values::F32(vec![0.0, 0.0])));
    let report = compare("t", &take, &changed);
    assert!(matches!(
        parted(&take, &report, "events"),
        Parted::Text { first: 1, .. }
    ));
    assert!(matches!(
        parted(&take, &report, "heard"),
        Parted::Numbers {
            count: 0,
            len: [3, 4],
            ..
        }
    ));
    assert!((report.lanes.iter()).any(|(l, p)| l.name == "watch"
        && *p
            == Parted::Missing {
                in_reference: false
            }));
    let mut cut = back;
    cut.lanes.remove(0);
    assert_eq!(compare("t", &take, &cut).out_max(), f64::INFINITY);
}
