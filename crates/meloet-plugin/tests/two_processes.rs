//! meloet and a host process as two real processes, over the faces of `launch` and `ipc`
//! only: the memory both map, the wakes that cross between them, the channel, a child that
//! ends or hangs, a parent that ends, and the handles a child gets.
//!
//! This program is its own child: started as `host …`, `scan …` or `middle …` it is the other
//! process. So it has no test harness: it runs its tests one after the other, takes a word
//! of a name as a filter, and prints what it measured.
//!
//! On Windows only: Linux has `ipc_fork.rs` and the tests of `meloet-plughost` for the same.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    both::main()
}

#[cfg(windows)]
mod both {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use meloet_os::clock::monotonic_ns;
    use meloet_plugin::PluginFormat;
    use meloet_plugin::ipc::{Bell, EngineEnd, FromPlugin, Geometry, Mapping, PluginEnd, ToPlugin};
    use meloet_plugin::launch::{self, Channel, PidFd};
    use meloet_plugin::wire::{ScanOutput, WireError, read_frame, write_frame};
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

    const GEOMETRY: Geometry = Geometry {
        max_frames: 64,
        channels: 2,
        slots: 4,
        to_plugin_events: 16,
        from_plugin_events: 16,
    };
    const FRAMES: usize = 64;
    const SECOND: u64 = 1_000_000_000;

    fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).map(String::as_str)
    }

    fn number(args: &[String], name: &str) -> Option<u64> {
        value(args, name).and_then(|n| n.parse().ok())
    }

    fn flag(args: &[String], name: &str) -> bool {
        args.iter().any(|a| a == name)
    }

    fn exe() -> PathBuf {
        std::env::current_exe().unwrap()
    }

    /// Numbers that differ from run to run and need no more than that.
    struct Rng(u64);

    impl Rng {
        fn new(salt: u64) -> Rng {
            Rng(monotonic_ns() ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
        }

        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        /// A pause of no time to a millisecond, mostly some microseconds: it moves this
        /// thread's next step to every place between the other side's steps.
        fn pause(&mut self) {
            match self.next() % 512 {
                0 => std::thread::sleep(Duration::from_millis(1)),
                1..=31 => std::thread::yield_now(),
                n => {
                    let until = monotonic_ns() + (n % 128) * 400;
                    while monotonic_ns() < until {
                        std::hint::spin_loop();
                    }
                }
            }
        }
    }

    // ---- The other process -----------------------------------------------------------

    /// As `meloet-plughost host`: what was handed over, then the role its arguments name.
    fn child_host(args: &[String]) -> i32 {
        let handed = launch::take_stdio(false);
        if !flag(args, "--no-watch") {
            launch::die_with_parent(number(args, "--parent").map(|pid| pid as u32));
        }
        let (Some(control), Some(memory)) = (handed.input, handed.output) else {
            return 2;
        };
        if !launch::is_socket(&control) {
            return 3;
        }
        let mut control = Channel::from(control);
        let Ok(map) = Mapping::attach(memory) else {
            return 4;
        };
        let map = Arc::new(map);
        match value(args, "--role") {
            Some("serve") => serve(&map, &mut control, args),
            Some("echo") => echo(&mut control),
            Some("count") => count(&mut control),
            Some("sleep") => {
                std::thread::sleep(Duration::from_secs(60));
                0
            }
            _ => 5,
        }
    }

    #[derive(Clone, Copy)]
    struct Serving {
        /// Ends the process inside the block that is this one of all it took.
        die_at: Option<u64>,
        /// Stays inside that block.
        hang_at: Option<u64>,
        jitter: bool,
        bell_ns: u64,
    }

    /// Answers blocks of every slot on `--threads` threads until the parent closes its end of
    /// the channel: each output frame is half the input plus the block's frame count, and
    /// each note comes back as a parameter.
    fn serve(map: &Arc<Mapping>, control: &mut Channel, args: &[String]) -> i32 {
        let serving = Serving {
            die_at: number(args, "--die-at"),
            hang_at: number(args, "--hang-at"),
            jitter: flag(args, "--jitter"),
            bell_ns: number(args, "--bell-ms").unwrap_or(100) * 1_000_000,
        };
        let seats: Vec<_> = (0..map.geometry().slots)
            .map(|slot| PluginEnd::new(map.clone(), slot).map(Mutex::new))
            .collect::<Result<_, _>>()
            .unwrap();
        let (seats, quit) = (Arc::new(seats), Arc::new(AtomicBool::new(false)));
        let taken = Arc::new(AtomicU64::new(0));
        let workers: Vec<_> = (0..number(args, "--threads").unwrap_or(1))
            .map(|n| {
                let (map, seats, quit) = (map.clone(), seats.clone(), quit.clone());
                let taken = taken.clone();
                std::thread::spawn(move || work(&map, &seats, &quit, &taken, serving, n))
            })
            .collect();
        let _ = control.read(&mut [0u8; 1]);
        quit.store(true, SeqCst);
        Bell::new(map.clone()).ring();
        for worker in workers {
            let _ = worker.join();
        }
        0
    }

    fn work(
        map: &Arc<Mapping>,
        seats: &[Mutex<PluginEnd>],
        quit: &AtomicBool,
        taken: &AtomicU64,
        serving: Serving,
        n: u64,
    ) {
        let bell = Bell::new(map.clone());
        let mut rng = Rng::new(n + 100);
        let mut buffer = [0.0f32; FRAMES];
        while !quit.load(SeqCst) {
            let seen = bell.count();
            let mut worked = false;
            for seat in seats {
                let Ok(mut end) = seat.try_lock() else {
                    continue;
                };
                if serving.jitter {
                    rng.pause();
                }
                let Some(block) = end.take_request() else {
                    continue;
                };
                worked = true;
                let nth = taken.fetch_add(1, SeqCst) + 1;
                if serving.die_at == Some(nth) {
                    std::process::exit(9);
                }
                if serving.hang_at == Some(nth) {
                    std::thread::sleep(Duration::from_secs(60));
                }
                for channel in 0..2 {
                    end.read_input(channel, &mut buffer[..block.frames]);
                    for x in &mut buffer[..block.frames] {
                        *x = *x * 0.5 + block.frames as f32;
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
                if serving.jitter {
                    rng.pause();
                }
                end.finish();
            }
            if !worked {
                bell.wait(seen, serving.bell_ns);
            }
        }
    }

    /// Sends back every byte it reads, until the other end closes.
    fn echo(control: &mut Channel) -> i32 {
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            match control.read(&mut buffer) {
                Ok(0) => return 0,
                Ok(n) => {
                    if control.write_all(&buffer[..n]).is_err() || control.flush().is_err() {
                        return 6;
                    }
                }
                Err(_) => return 7,
            }
        }
    }

    fn handles_of_this_process() -> u32 {
        let mut handles = 0;
        // SAFETY: the pseudo handle of this process and a live u32.
        assert_ne!(
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut handles) },
            0
        );
        handles
    }

    /// Says how many handles this process holds, then waits for the other end to close.
    fn count(control: &mut Channel) -> i32 {
        let handles = handles_of_this_process().to_le_bytes();
        if control.write_all(&handles).is_err() || control.flush().is_err() {
            return 6;
        }
        let _ = control.read(&mut [0u8; 1]);
        0
    }

    /// As `meloet-plughost scan`: frames written to what was handed as standard output, as a
    /// file. The frames say the arguments back.
    fn child_scan(args: &[String]) -> i32 {
        let handed = launch::take_stdio(false);
        launch::die_with_parent(number(args, "--parent").map(|pid| pid as u32));
        let Some(out) = handed.output else {
            return 2;
        };
        let mut out = std::fs::File::from(out);
        let skipped: Vec<&str> = (args.windows(2))
            .filter(|pair| pair[0] == "--skip")
            .map(|pair| pair[1].as_str())
            .collect();
        let probing = ScanOutput::Probing {
            id: args.get(3).cloned().unwrap_or_default(),
            name: Some(skipped.join("|")),
        };
        let large: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        if write_frame(&mut out, &probing, &large).is_err()
            || write_frame(&mut out, &ScanOutput::Done, &[]).is_err()
        {
            return 6;
        }
        0
    }

    /// A process between the test and a host process: starts one that sleeps, says its id on
    /// standard output and sleeps itself, until the test ends it. `job` starts the child as
    /// meloet does, and the child does not watch its parent; `watch` starts it without the
    /// job, and it does.
    fn middle(args: &[String]) -> i32 {
        let job = args.get(2).map(String::as_str) == Some("job");
        let map = Mapping::create(GEOMETRY).unwrap();
        let (_ours, theirs) = Channel::pair().unwrap();
        let mut command = launch::host_command(&exe(), &theirs, &map, None, false).unwrap();
        command.args(["--role", "sleep"]);
        let child = match job {
            true => launch::spawn(command.arg("--no-watch")),
            false => command.spawn(),
        };
        let Ok(child) = child else {
            return 8;
        };
        println!("{}", child.id());
        let _ = std::io::stdout().flush();
        std::thread::sleep(Duration::from_secs(60));
        0
    }

    // ---- This process ------------------------------------------------------------------

    /// A host process of the tests, ended with them however they end.
    struct Host {
        child: Child,
        process: PidFd,
        control: Option<Channel>,
        map: Arc<Mapping>,
    }

    impl Host {
        fn start(role: &[&str]) -> Host {
            Host::start_from(&exe(), role)
        }

        fn start_from(exe: &Path, role: &[&str]) -> Host {
            let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
            let (ours, theirs) = Channel::pair().unwrap();
            let mut command = launch::host_command(exe, &theirs, &map, None, false).unwrap();
            command.args(role);
            let child = launch::spawn(&mut command).unwrap();
            drop((command, theirs));
            let process = PidFd::open(child.id()).unwrap();
            Host {
                child,
                process,
                control: Some(ours),
                map,
            }
        }

        fn control(&mut self) -> &mut Channel {
            self.control.as_mut().unwrap()
        }

        /// Closes this end of the channel, which a child takes as the word to end, and says
        /// how it ended.
        fn ended(mut self) -> Option<i32> {
            self.control = None;
            assert!(self.process.exited(Duration::from_secs(10)));
            self.child.wait().unwrap().code()
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.child.wait();
        }
    }

    /// One block through `engine`, checked; how long the answer took, in ns.
    fn one_block(engine: &mut EngineEnd, block: u32, frames: usize, limit_ns: u64) -> u64 {
        block_with_a_pause(engine, block, frames, limit_ns, None)
    }

    /// As [`one_block`], with a pause between asking and sleeping for the answer: the
    /// sleep then begins anywhere around the moment the answer comes.
    fn block_with_a_pause(
        engine: &mut EngineEnd,
        block: u32,
        frames: usize,
        limit_ns: u64,
        pause: Option<&mut Rng>,
    ) -> u64 {
        assert!(engine.begin(frames), "block {block}");
        let mut input = [0.0f32; FRAMES];
        for (i, x) in input.iter_mut().enumerate() {
            *x = (block as usize % 1000 * 7 + i) as f32;
        }
        engine.write_input(0, &input[..frames]);
        engine.write_input(1, &input[..frames]);
        let note = (block % 128) as u8;
        assert!(engine.push_event(ToPlugin::Midi {
            frame: 0,
            data: [0x90, note, 100],
        }));
        let asked = monotonic_ns();
        engine.submit();
        if let Some(rng) = pause {
            rng.pause();
        }
        assert!(engine.wait(asked + limit_ns), "block {block}");
        let took = monotonic_ns() - asked;
        let mut out = [0.0f32; FRAMES];
        for channel in 0..2 {
            engine.read_output(channel, &mut out[..frames]);
            for (i, x) in out[..frames].iter().enumerate() {
                assert_eq!(
                    *x,
                    input[i] * 0.5 + frames as f32,
                    "block {block} frame {i}"
                );
            }
        }
        let echoed = FromPlugin::Param {
            id: 0,
            value: f64::from(note) / 127.0,
        };
        assert_eq!(engine.pop_event(), Some(echoed));
        assert_eq!(engine.pop_event(), None);
        took
    }

    /// Prints how long answers took.
    fn report(what: &str, mut took: Vec<u64>) -> u64 {
        took.sort_unstable();
        let at = |part: f64| took[((took.len() - 1) as f64 * part) as usize] as f64 / 1000.0;
        println!(
            "    {what}: {} answers; median {:.1} µs, 99 % {:.1} µs, 99.9 % {:.1} µs, worst {:.1} µs",
            took.len(),
            at(0.5),
            at(0.99),
            at(0.999),
            at(1.0)
        );
        took[took.len() - 1]
    }

    fn blocks_go_round_and_both_see_what_the_other_wrote() {
        let host = Host::start(&["--role", "serve"]);
        let mut engine = EngineEnd::new(host.map.clone(), 1).unwrap();
        // The first answer waits for the process to start.
        one_block(&mut engine, 0, FRAMES, 5 * SECOND);
        let took: Vec<u64> = (0..5000)
            .map(|block| {
                let frames = 1 + (block as usize * 53) % FRAMES;
                one_block(&mut engine, block, frames, 5 * SECOND)
            })
            .collect();
        report("one slot, no pauses", took);
        assert!(!engine.stopped());
        assert_eq!(host.ended(), Some(0));
    }

    fn rounds() -> u32 {
        (std::env::var("MELOET_IPC_ROUNDS").ok())
            .and_then(|n| n.parse().ok())
            .unwrap_or(60_000)
    }

    /// Engine threads, each at a slot of its own, and threads of the host that take what any
    /// of them asks, every one pausing for a moment of another length before each step.
    /// The host's threads look at the slots by themselves only every 30 s, and an engine
    /// thread waits 10 s for an answer: a wake that is lost shows as a block without its
    /// answer, or as an answer that took seconds. With one thread on each side no other
    /// thread's wake makes up for one that is lost; with several, the wakes of the bell reach
    /// any of the host's threads.
    fn no_wake_is_lost_whatever_the_order_of_the_steps() {
        for (engines, threads) in [(1u32, "1"), (3, "2")] {
            let rounds = rounds() / 2 / engines;
            let host = Host::start(&[
                "--role",
                "serve",
                "--threads",
                threads,
                "--jitter",
                "--bell-ms",
                "30000",
            ]);
            let began = Instant::now();
            let running: Vec<_> = (0..engines)
                .map(|slot| {
                    let mut engine = EngineEnd::new(host.map.clone(), slot).unwrap();
                    std::thread::spawn(move || {
                        let mut rng = Rng::new(u64::from(slot));
                        // The first answer waits for the process to start.
                        one_block(&mut engine, 0, FRAMES, 10 * SECOND);
                        let took: Vec<u64> = (0..rounds)
                            .map(|block| {
                                rng.pause();
                                let limit = 10 * SECOND;
                                block_with_a_pause(
                                    &mut engine,
                                    block,
                                    FRAMES,
                                    limit,
                                    Some(&mut rng),
                                )
                            })
                            .collect();
                        assert!(!engine.stopped());
                        took
                    })
                })
                .collect();
            let took: Vec<u64> = (running.into_iter())
                .flat_map(|engine| engine.join().unwrap())
                .collect();
            println!("    {} round trips in {:.1?}", took.len(), began.elapsed());
            let what = format!("{engines} engine threads, {threads} host threads, pauses");
            let worst = report(&what, took);
            assert!(worst < 5 * SECOND, "an answer took {worst} ns");
            assert_eq!(host.ended(), Some(0));
        }
    }

    fn a_child_that_is_killed_is_seen_at_once_and_stops_its_slots() {
        let mut host = Host::start(&["--role", "serve"]);
        let mut engine = EngineEnd::new(host.map.clone(), 0).unwrap();
        for block in 0..200 {
            one_block(&mut engine, block, FRAMES, 5 * SECOND);
        }
        let killed = Instant::now();
        host.process.kill().unwrap();
        // What the watch of the processes sees: the process itself, and the channel.
        assert!(host.process.exited(Duration::from_secs(5)));
        let seen = killed.elapsed();
        assert!(launch::wait_readable(
            host.control(),
            Duration::from_secs(5)
        ));
        assert_eq!(host.control().read_now(&mut [0u8; 8]).unwrap(), 0);
        assert!(host.control().read(&mut [0u8; 8]).is_ok_and(|n| n == 0));
        println!(
            "    the end of the process seen after {seen:.1?}, the closed channel after {:.1?}",
            killed.elapsed()
        );
        assert!(killed.elapsed() < Duration::from_secs(2));
        // A second kill says that it is gone.
        assert!(host.process.kill().is_err());

        // What the engine sees by time alone: a block without output, then the slot stops.
        assert!(engine.begin(FRAMES));
        engine.submit();
        let began = monotonic_ns();
        assert!(!engine.wait(began + 4_000_000));
        let waited = monotonic_ns() - began;
        assert!((4_000_000..SECOND).contains(&waited), "{waited}");
        assert!(!engine.stopped() && !engine.begin(FRAMES) && engine.overdue());
        let began = monotonic_ns();
        assert!(!engine.await_overdue(began + 4_000_000));
        assert!(engine.stopped());
        assert!(monotonic_ns() - began < SECOND);
        assert!(EngineEnd::new(host.map.clone(), 1).unwrap().stopped());
    }

    fn a_child_that_ends_inside_a_block_is_seen_by_its_process() {
        let mut host = Host::start(&["--role", "serve", "--die-at", "50"]);
        let mut engine = EngineEnd::new(host.map.clone(), 2).unwrap();
        for block in 0..49 {
            one_block(&mut engine, block, FRAMES, 5 * SECOND);
        }
        assert!(engine.begin(FRAMES));
        engine.submit();
        let began = Instant::now();
        // The request was taken, so by time alone the plugin is only slow for now. The watch
        // of the processes says what happened.
        assert!(host.process.exited(Duration::from_secs(5)));
        host.map.mark_stopped();
        assert!(!engine.wait_through());
        assert!(engine.stopped() && !engine.begin(FRAMES));
        println!("    seen and stopped after {:.1?}", began.elapsed());
        assert!(began.elapsed() < Duration::from_secs(2));
        assert_eq!(host.child.wait().unwrap().code(), Some(9));
        assert!(launch::wait_readable(host.control(), Duration::ZERO));
        assert_eq!(host.control().read_now(&mut [0u8; 8]).unwrap(), 0);
    }

    fn a_child_that_hangs_inside_a_block_is_stopped_by_time_and_can_be_killed() {
        let host = Host::start(&["--role", "serve", "--hang-at", "20"]);
        let mut engine = EngineEnd::new(host.map.clone(), 3).unwrap();
        for block in 0..19 {
            one_block(&mut engine, block, FRAMES, 5 * SECOND);
        }
        assert!(engine.begin(FRAMES));
        engine.submit();
        let began = monotonic_ns();
        assert!(!engine.wait(began + 10_000_000));
        // Blocks of 10 ms from here on, as an audio thread asks.
        let mut deadline = began + 10_000_000;
        while !engine.stopped() && monotonic_ns() - began < 20 * SECOND {
            deadline += 10_000_000;
            assert!(!engine.await_overdue(deadline));
            let now = monotonic_ns();
            if now < deadline {
                std::thread::sleep(Duration::from_nanos(deadline - now));
            }
        }
        let stopped_ms = (monotonic_ns() - began) / 1_000_000;
        println!("    stopped by time after {stopped_ms} ms");
        let hang_ms = u64::from(meloet_plugin::ipc::HANG_MS);
        assert!((hang_ms - 100..hang_ms + 1_000).contains(&stopped_ms));
        assert!(!host.process.exited(Duration::ZERO));
        host.process.kill().unwrap();
        assert!(host.process.exited(Duration::from_secs(5)));
    }

    /// The id of the host process `middle` started, and that process.
    fn grandchild(how: &str) -> (Child, PidFd) {
        let mut middle = Command::new(exe())
            .args(["middle", how])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(middle.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let Ok(pid) = line.trim().parse() else {
            let _ = middle.kill();
            panic!("the process in between said {line:?}");
        };
        (middle, PidFd::open(pid).unwrap())
    }

    fn a_parent_that_is_killed_takes_its_children_with_it() {
        for how in ["job", "watch"] {
            let (mut middle, child) = grandchild(how);
            let alive = !child.exited(Duration::from_millis(300));
            middle.kill().unwrap();
            middle.wait().unwrap();
            let killed = Instant::now();
            let gone = child.exited(Duration::from_secs(10));
            let _ = child.kill();
            assert!(alive, "{how}: the child ended before its parent");
            assert!(gone, "{how}: the child outlived its parent");
            println!(
                "    {how}: the child was gone {:.1?} after its parent",
                killed.elapsed()
            );
        }
    }

    /// How many handles a host process holds once it has taken what it was handed.
    fn handles_in_a_child() -> u32 {
        let mut host = Host::start(&["--role", "count"]);
        (host
            .control()
            .set_read_timeout(Some(Duration::from_secs(10))))
        .unwrap();
        let mut handles = [0u8; 4];
        host.control().read_exact(&mut handles).unwrap();
        assert_eq!(host.ended(), Some(0));
        u32::from_le_bytes(handles)
    }

    fn a_child_gets_what_it_is_handed_and_no_start_leaves_a_handle_behind() {
        // The first start makes what is made once (the job, the security of the names).
        let usual = handles_in_a_child();
        let ours = handles_of_this_process();
        let counts: Vec<u32> = (0..30).map(|_| handles_in_a_child()).collect();
        assert!(
            counts.iter().all(|n| *n == usual),
            "{usual} then {counts:?}"
        );
        let left = handles_of_this_process();
        println!(
            "    a child holds {usual} handles; this process {ours} before 30 starts and {left} after"
        );
        assert!(left <= ours + 2, "{ours} handles before, {left} after");

        // Much of what this crate makes, open while a child starts: none of it reaches it.
        let files: Vec<_> = (0..50)
            .map(|_| std::fs::File::open(exe()).unwrap())
            .collect();
        let maps: Vec<_> = (0..5).map(|_| Mapping::create(GEOMETRY).unwrap()).collect();
        let channels: Vec<_> = (0..5).map(|_| Channel::pair().unwrap()).collect();
        assert!(handles_of_this_process() >= left + 100);
        assert_eq!(handles_in_a_child(), usual);

        // A handle some other part of the program made inheritable does reach it: the
        // count tells one handle more from none.
        // SAFETY: a live handle of this test.
        let marked = unsafe {
            let file = files[0].as_raw_handle();
            SetHandleInformation(file, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT)
        };
        assert_ne!(marked, 0);
        let with_one = handles_in_a_child();
        println!("    with one inheritable handle in this process a child holds {with_one}");
        assert!(with_one == usual + 1 || with_one == usual, "{with_one}");
        drop((files, maps, channels));
    }

    fn bytes_cross_the_channel_both_ways_at_once() {
        let mut host = Host::start(&["--role", "echo"]);
        let sent: Vec<u8> = (0..1_500_000u32).map(|i| (i % 253) as u8).collect();
        let mut back = Vec::with_capacity(sent.len());
        let (mut written, mut buffer) = (0, vec![0u8; 64 * 1024]);
        let began = Instant::now();
        while back.len() < sent.len() {
            assert!(began.elapsed() < Duration::from_secs(30), "{}", back.len());
            let control = host.control();
            let mut moved = false;
            if written < sent.len() {
                match control.write_now(&sent[written..]) {
                    Ok(n) => (written, moved) = (written + n, true),
                    Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock),
                }
            }
            match control.read_now(&mut buffer) {
                Ok(0) => panic!("closed after {} bytes", back.len()),
                Ok(n) => {
                    back.extend_from_slice(&buffer[..n]);
                    moved = true;
                }
                Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock),
            }
            if !moved {
                // Nothing fits and nothing is there: until one of the two changes.
                if !launch::wait_writable(control, Duration::from_millis(2)) {
                    launch::wait_readable(control, Duration::from_millis(20));
                }
            }
        }
        assert!(back == sent);
        println!("    1.5 MB there and back in {:.1?}", began.elapsed());

        // A frame of the wire, with the calls that wait and their time limits.
        let control = host.control();
        control
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        control
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let message = ScanOutput::Probing {
            id: "日本語 と space".into(),
            name: None,
        };
        write_frame(control, &message, &sent[..20_000]).unwrap();
        let (echoed, blob) = read_frame::<ScanOutput>(control).unwrap();
        assert_eq!(echoed, message);
        assert!(blob == sent[..20_000]);
        // Nothing more comes: a read ends at its time limit.
        control
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let began = Instant::now();
        let nothing = control.read(&mut buffer).unwrap_err();
        assert_eq!(nothing.kind(), std::io::ErrorKind::TimedOut);
        // A wait of Windows ends at a tick of its clock, up to 16 ms early.
        assert!(began.elapsed() >= Duration::from_millis(34));
        assert!(!launch::wait_readable(control, Duration::from_millis(20)));
        assert_eq!(host.ended(), Some(0));
    }

    fn a_scan_writes_its_frames_as_a_file_and_gets_its_arguments_whole() {
        let (mut ours, theirs) = Channel::pair().unwrap();
        let bundle = Path::new(r"C:\プラグイン の 場所\Some Synth.vst3");
        let skip = ["a b".to_string(), "音\"色\\".to_string(), String::new()];
        let mut command =
            launch::scan_command(&exe(), PluginFormat::Vst3, bundle, &skip, &theirs, None).unwrap();
        let mut child = launch::spawn(&mut command).unwrap();
        drop((command, theirs));
        ours.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        assert!(launch::wait_readable(&ours, Duration::from_secs(10)));
        let (first, blob) = read_frame::<ScanOutput>(&mut ours).unwrap();
        let said = ScanOutput::Probing {
            id: bundle.to_str().unwrap().into(),
            name: Some("a b|音\"色\\|".into()),
        };
        assert_eq!(first, said);
        assert_eq!(blob.len(), 300_000);
        assert!(blob.iter().enumerate().all(|(i, x)| *x == (i % 251) as u8));
        let (last, _) = read_frame::<ScanOutput>(&mut ours).unwrap();
        assert_eq!(last, ScanOutput::Done);
        // The child ended: its end of the channel is closed.
        assert!(matches!(
            read_frame::<ScanOutput>(&mut ours),
            Err(WireError::Closed)
        ));
        assert_eq!(child.wait().unwrap().code(), Some(0));
    }

    fn a_program_in_a_long_folder_with_japanese_in_its_name_starts() {
        let mut dir = meloet_testkit::temp_dir("二つのプロセス");
        while dir.as_os_str().len() < 300 {
            dir.push("ながい名前のフォルダ long folder name");
        }
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("ホスト host.exe");
        std::fs::copy(exe(), &copy).unwrap();
        println!("    a path of {} characters", copy.as_os_str().len());
        let host = Host::start_from(&copy, &["--role", "serve"]);
        let mut engine = EngineEnd::new(host.map.clone(), 0).unwrap();
        for block in 0..20 {
            one_block(&mut engine, block, FRAMES, 5 * SECOND);
        }
        assert_eq!(host.ended(), Some(0));
    }

    type Test = (&'static str, fn());

    const TESTS: &[Test] = &[
        (
            "blocks_go_round_and_both_see_what_the_other_wrote",
            blocks_go_round_and_both_see_what_the_other_wrote,
        ),
        (
            "no_wake_is_lost_whatever_the_order_of_the_steps",
            no_wake_is_lost_whatever_the_order_of_the_steps,
        ),
        (
            "a_child_that_is_killed_is_seen_at_once_and_stops_its_slots",
            a_child_that_is_killed_is_seen_at_once_and_stops_its_slots,
        ),
        (
            "a_child_that_ends_inside_a_block_is_seen_by_its_process",
            a_child_that_ends_inside_a_block_is_seen_by_its_process,
        ),
        (
            "a_child_that_hangs_inside_a_block_is_stopped_by_time_and_can_be_killed",
            a_child_that_hangs_inside_a_block_is_stopped_by_time_and_can_be_killed,
        ),
        (
            "a_parent_that_is_killed_takes_its_children_with_it",
            a_parent_that_is_killed_takes_its_children_with_it,
        ),
        (
            "a_child_gets_what_it_is_handed_and_no_start_leaves_a_handle_behind",
            a_child_gets_what_it_is_handed_and_no_start_leaves_a_handle_behind,
        ),
        (
            "bytes_cross_the_channel_both_ways_at_once",
            bytes_cross_the_channel_both_ways_at_once,
        ),
        (
            "a_scan_writes_its_frames_as_a_file_and_gets_its_arguments_whole",
            a_scan_writes_its_frames_as_a_file_and_gets_its_arguments_whole,
        ),
        (
            "a_program_in_a_long_folder_with_japanese_in_its_name_starts",
            a_program_in_a_long_folder_with_japanese_in_its_name_starts,
        ),
    ];

    /// The words of the arguments that are names to run, apart from the options of the usual
    /// test harness, which `cargo test` hands to every test program alike.
    fn wanted(args: &[String]) -> (Vec<&str>, Vec<&str>, bool) {
        const WITH_A_VALUE: [&str; 5] =
            ["--test-threads", "--color", "--format", "--logfile", "-Z"];
        let (mut names, mut skipped, mut ignored) = (Vec::new(), Vec::new(), false);
        let mut rest = args.iter().skip(1).map(String::as_str);
        while let Some(arg) = rest.next() {
            match arg {
                "--skip" => skipped.extend(rest.next()),
                "--ignored" => ignored = true,
                _ if WITH_A_VALUE.contains(&arg) => drop(rest.next()),
                _ if arg.starts_with('-') => {}
                name => names.push(name),
            }
        }
        (names, skipped, ignored)
    }

    pub fn main() {
        let args: Vec<String> = std::env::args().collect();
        match args.get(1).map(String::as_str) {
            Some("host") => std::process::exit(child_host(&args)),
            Some("scan") => std::process::exit(child_scan(&args)),
            Some("middle") => std::process::exit(middle(&args)),
            _ => {}
        }
        let (names, skipped, ignored) = wanted(&args);
        let run: Vec<&Test> = (TESTS.iter())
            .filter(|_| !ignored)
            .filter(|(name, _)| names.is_empty() || names.iter().any(|n| name.contains(n)))
            .filter(|(name, _)| !skipped.iter().any(|n| name.contains(n)))
            .collect();
        println!("\nrunning {} tests", run.len());
        let mut failed = Vec::new();
        for (name, test) in &run {
            let began = Instant::now();
            let passed = std::panic::catch_unwind(test).is_ok();
            let word = if passed { "ok" } else { "FAILED" };
            println!("test {name} ... {word} ({:.1?})", began.elapsed());
            if !passed {
                failed.push(name);
            }
        }
        let word = if failed.is_empty() { "ok" } else { "FAILED" };
        println!(
            "\ntest result: {word}. {} passed; {} failed; {} filtered out\n",
            run.len() - failed.len(),
            failed.len(),
            TESTS.len() - run.len()
        );
        if !failed.is_empty() {
            std::process::exit(101);
        }
    }
}
