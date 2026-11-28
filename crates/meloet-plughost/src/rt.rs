//! The audio thread of the host process: sleeps on the bell of the shared memory and, for
//! every slot meloet asks a block of, runs that slot's plugin.
//!
//! Inside the loop nothing allocates, locks or blocks, apart from the sleep on the bell.
//! There may be several such threads (as many as plugins, up to half the CPUs and four): the
//! engine asks all its instruments for a block at once, and the plugins of one process then
//! run side by side. A slot's plugin sits in a [`Seat`] that one thread at a time is at; a
//! thread never waits for a seat. The main thread makes a [`SlotRun`] with all its buffers,
//! puts it into its seat, and takes it out again to drop it.
//!
//! Each thread asks for a real-time priority for itself: with `sched_setscheduler` where the
//! PC's limits allow it (`RLIMIT_RTPRIO`), through rtkit otherwise. Without one it still runs,
//! late whenever the PC is busy, and the log says so. `MELOET_PLUGHOST_RT` chooses for tests
//! and measurements: `off` asks for nothing, `rtkit` asks rtkit even where the limits allow.
//!
//! In a process for an export the threads ask for no priority: the export waits for every
//! answer, and its work must not stand ahead of anything a person plays. The whole process
//! is at a low one (`main`).

use std::cell::UnsafeCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed, Ordering::SeqCst};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use meloet_plugin::ipc::futex::monotonic_ns;
use meloet_plugin::ipc::{Bell, FromPlugin, Mapping, PluginEnd, ToPlugin, block_flags};

use crate::formats::outputs::Outputs;
use crate::formats::{EventSink, ProcessBlock, Processor};
use crate::rtcheck;

/// How long the thread sleeps when no block is asked for, before it looks at its rings again.
const IDLE_NS: u64 = 100_000_000;
const COMMANDS: usize = 256;
/// Events a processor may send in one block.
const SINK_EVENTS: usize = 64;
/// Parameters the person may hold at once in one plugin's window.
const TOUCHED: usize = 32;
/// The priority asked for: the most rtkit gives (docs/history/research/plugin-ipc.md). PipeWire gives
/// meloet's own audio thread 88 where the limits allow and the same 20 through rtkit, so this
/// thread never stands above the one it works for.
const PRIORITY: u32 = 20;
/// Values of meloet's points that wait for the main thread, for one watched plugin. It
/// takes them 30 times a second; when the ring is full the newest are dropped.
const MOVED: usize = 512;
#[cfg(any(test, feature = "dev-hooks"))]
const RT_ENV: &str = "MELOET_PLUGHOST_RT";

/// One plugin in one slot, with every buffer its blocks need.
pub struct SlotRun {
    end: PluginEnd,
    processor: Box<dyn Processor>,
    inputs: [Box<[f32]>; 2],
    outputs: [Box<[f32]>; 2],
    events: Vec<ToPlugin>,
    sink: EventSink,
    latency: u32,
    /// The parameters the person has hold of in the plugin's window: meloet's points for
    /// them are passed over (docs/architecture.md 21-10).
    touched: Vec<u32>,
    watched: Arc<AtomicBool>,
    moved: rtrb::Producer<(u32, f64)>,
}

/// The main thread's end of what meloet's points did to the parameters of one plugin: told
/// only while the plugin is watched (`Request::Watch`, docs/architecture.md 21-8).
pub struct Moved {
    watched: Arc<AtomicBool>,
    values: rtrb::Consumer<(u32, f64)>,
}

impl Moved {
    pub fn watch(&mut self, on: bool) {
        self.watched.store(on, Relaxed);
        if !on {
            while self.values.pop().is_ok() {}
        }
    }

    /// The values given since the last call, oldest first.
    pub fn take(&mut self) -> impl Iterator<Item = (u32, f64)> + '_ {
        std::iter::from_fn(|| self.values.pop().ok())
    }
}

impl SlotRun {
    /// `latency`: what meloet was told when the plugin was loaded.
    pub fn new(
        map: &Arc<Mapping>,
        end: PluginEnd,
        processor: Box<dyn Processor>,
        latency: u32,
    ) -> (SlotRun, Moved) {
        let geometry = map.geometry();
        let buffer = || vec![0.0f32; geometry.max_frames as usize].into_boxed_slice();
        let watched = Arc::new(AtomicBool::new(false));
        let (moved, values) = rtrb::RingBuffer::new(MOVED);
        let main = Moved {
            watched: watched.clone(),
            values,
        };
        let run = SlotRun {
            end,
            processor,
            inputs: [buffer(), buffer()],
            outputs: [buffer(), buffer()],
            // Room for a ring's worth from meloet and as many from the main thread.
            events: Vec::with_capacity(geometry.to_plugin_events as usize + COMMANDS),
            sink: EventSink::with_capacity(SINK_EVENTS),
            latency,
            touched: Vec::with_capacity(TOUCHED),
            watched,
            moved,
        };
        (run, main)
    }

    fn touch(&mut self, id: u32, on: bool) {
        let at = self.touched.iter().position(|t| *t == id);
        match (at, on) {
            (None, true) if self.touched.len() < self.touched.capacity() => self.touched.push(id),
            (Some(at), false) => {
                self.touched.swap_remove(at);
            }
            _ => {}
        }
    }

    fn slot(&self) -> usize {
        self.end.slot() as usize
    }

    /// A parameter change from the main thread, for the next block.
    fn queue(&mut self, id: u32, value: f64) {
        if self.events.len() < self.events.capacity() {
            self.events.push(ToPlugin::Param {
                frame: 0,
                id,
                value,
            });
        }
    }

    /// Runs the block meloet asked for, if it asked for one.
    fn serve(&mut self) -> bool {
        let Some(block) = self.end.take_request() else {
            return false;
        };
        let _audio = rtcheck::enter();
        let frames = block.frames;
        for (channel, input) in self.inputs.iter_mut().enumerate() {
            self.end.read_input(channel, &mut input[..frames]);
        }
        if block.flags & block_flags::RESET != 0 {
            // What was held is forgotten: a key of a block the plugin did not run is not
            // started after it.
            self.events
                .retain(|e| !matches!(e, ToPlugin::Midi { .. }) || ends_sound(e));
        }
        let watched = self.watched.load(Relaxed);
        while let Some(event) = self.end.pop_event() {
            let held = matches!(event, ToPlugin::Param { id, .. } if self.touched.contains(&id));
            // The events of blocks the plugin did not run may fill the room: a key let go
            // still gets in, in place of the first event that ends no sound.
            if !held
                && self.events.len() == self.events.capacity()
                && ends_sound(&event)
                && let Some(at) = self.events.iter().position(|e| !ends_sound(e))
            {
                self.events.remove(at);
            }
            if !held && self.events.len() < self.events.capacity() {
                if watched && let ToPlugin::Param { id, value, .. } = event {
                    let _ = self.moved.push((id, value));
                }
                self.events.push(event);
            }
        }
        if block.flags & block_flags::RESET != 0 {
            self.processor.reset();
        }
        let transport = self.end.transport();
        self.sink.clear();
        let [left, right] = &mut self.outputs;
        let ran = self.processor.process(&mut ProcessBlock {
            inputs: [&self.inputs[0][..frames], &self.inputs[1][..frames]],
            outputs: [&mut left[..frames], &mut right[..frames]],
            events: &self.events,
            transport: &transport,
            sink: &mut self.sink,
        });
        if ran {
            self.events.clear();
        } else {
            // They go with the next block, at its first frame.
            for event in &mut self.events {
                let (ToPlugin::Midi { frame, .. } | ToPlugin::Param { frame, .. }) = event;
                *frame = 0;
            }
        }
        for (channel, output) in self.outputs.iter().enumerate() {
            self.end.write_output(channel, &output[..frames]);
        }
        for &event in self.sink.events() {
            self.end.push_event(event);
        }
        let latency = self.processor.latency();
        if latency != self.latency && self.end.push_event(FromPlugin::Latency { frames: latency }) {
            self.latency = latency;
        }
        self.end.finish();
        true
    }
}

/// A key let go, a pedal let go, all sound or all notes off.
fn ends_sound(event: &ToPlugin) -> bool {
    match *event {
        ToPlugin::Midi {
            data: [status, number, value],
            ..
        } => match status & 0xf0 {
            0x80 => true,
            0x90 => value == 0,
            0xb0 => matches!(number, 120 | 123) || (matches!(number, 64 | 66) && value < 64),
            _ => false,
        },
        ToPlugin::Param { .. } => false,
    }
}

/// One slot's place in the host process: its plugin, and whether a thread is at it.
struct Seat {
    busy: AtomicBool,
    run: UnsafeCell<Option<Box<SlotRun>>>,
    /// The blocks run at it, and when the last one ended (`monotonic_ns`).
    blocks: AtomicU64,
    ended_ns: AtomicU64,
}

// SAFETY: `run` is reached only through `Seat::take`, which lets one thread in at a time.
unsafe impl Sync for Seat {}

impl Seat {
    /// The seat, if no other thread is at it. Never waits.
    fn take(&self) -> Option<Taken<'_>> {
        self.busy
            .compare_exchange(false, true, SeqCst, SeqCst)
            .ok()
            .map(|_| Taken(self))
    }

    fn served(&self) {
        self.ended_ns.store(monotonic_ns(), SeqCst);
        self.blocks.fetch_add(1, SeqCst);
    }
}

struct Taken<'a>(&'a Seat);

impl Taken<'_> {
    fn run(&mut self) -> &mut Option<Box<SlotRun>> {
        // SAFETY: this thread holds the seat until the guard is dropped.
        unsafe { &mut *self.0.run.get() }
    }
}

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, SeqCst);
    }
}

struct Shared {
    map: Arc<Mapping>,
    seats: Box<[Seat]>,
    quit: AtomicBool,
    offline: bool,
    /// The first audio thread got a real-time priority.
    first_is_realtime: AtomicBool,
}

/// The blocks run at a slot, as [`Handle::blocks`] tells them.
#[derive(Debug, Clone, Copy, Default)]
pub struct Blocks {
    pub count: u64,
    /// How long ago the last one ended; `None` before the first.
    pub since: Option<Duration>,
    /// An audio thread is at the slot now.
    pub in_one: bool,
}

/// The main thread's hold on the audio threads.
pub struct Handle {
    shared: Arc<Shared>,
    bell: Bell,
    threads: Vec<JoinHandle<()>>,
    loaded: usize,
    most_threads: usize,
}

/// How long the main thread waits for a seat. The audio thread at it may be inside a plugin
/// that hangs; then meloet has already seen the slot stop.
const ANSWER: Duration = Duration::from_secs(2);
/// No more audio threads than this, however many plugins and CPUs there are: the threads of
/// all host processes together must fit what rtkit gives one user (25, docs/history/research/
/// plugin-ipc.md).
const MOST_THREADS: usize = 4;

pub fn start(map: Arc<Mapping>, offline: bool) -> std::io::Result<Handle> {
    let seats = (0..map.geometry().slots)
        .map(|_| Seat {
            busy: AtomicBool::new(false),
            run: UnsafeCell::new(None),
            blocks: AtomicU64::new(0),
            ended_ns: AtomicU64::new(0),
        })
        .collect();
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut handle = Handle {
        bell: Bell::new(map.clone()),
        shared: Arc::new(Shared {
            map,
            seats,
            quit: AtomicBool::new(false),
            offline,
            first_is_realtime: AtomicBool::new(false),
        }),
        threads: Vec::new(),
        loaded: 0,
        most_threads: (cpus / 2).clamp(1, MOST_THREADS),
    };
    handle.grow()?;
    Ok(handle)
}

impl Handle {
    /// As many audio threads as there are plugins, up to half the CPUs and [`MOST_THREADS`];
    /// one at least. Threads are never taken away again.
    fn grow(&mut self) -> std::io::Result<()> {
        while self.threads.len() < self.loaded.clamp(1, self.most_threads) {
            let shared = self.shared.clone();
            let first = self.threads.is_empty();
            let thread = std::thread::Builder::new()
                .name(format!("plughost-audio-{}", self.threads.len()))
                .spawn(move || run(shared, first))?;
            self.threads.push(thread);
        }
        Ok(())
    }

    /// The seat of a slot, for the main thread: waits for the audio thread that is at it.
    fn seat(&self, slot: u32) -> Result<Taken<'_>, String> {
        let seat = (self.shared.seats.get(slot as usize)).ok_or(format!("no slot {slot}"))?;
        let until = Instant::now() + ANSWER;
        loop {
            if let Some(taken) = seat.take() {
                return Ok(taken);
            }
            if Instant::now() > until {
                return Err("the audio thread did not answer".into());
            }
            std::thread::sleep(Duration::from_micros(100));
        }
    }

    /// Hands the plugin to the audio threads; they run it from the next block asked for.
    pub fn install(&mut self, run: SlotRun) -> Result<(), String> {
        let slot = run.slot() as u32;
        {
            let mut seat = self.seat(slot)?;
            if seat.run().is_some() {
                return Err(format!("slot {slot} was not free"));
            }
            *seat.run() = Some(Box::new(run));
            seat.0.blocks.store(0, SeqCst);
            seat.0.ended_ns.store(0, SeqCst);
        }
        self.loaded += 1;
        if let Err(e) = self.grow() {
            // Fewer threads than wanted still run every plugin.
            eprintln!("meloet-plughost: audio thread: {e}");
        }
        // A block asked for while the main thread was at the seat was passed over.
        self.bell.ring();
        Ok(())
    }

    /// Takes the plugin back from the audio threads and drops it here.
    pub fn remove(&mut self, slot: u32) -> Result<(), String> {
        let run = self.seat(slot)?.run().take();
        self.bell.ring();
        if run.is_some() {
            self.loaded = self.loaded.saturating_sub(1);
        }
        drop(run);
        Ok(())
    }

    pub fn set_param(&mut self, slot: u32, id: u32, value: f64) -> Result<(), String> {
        if let Some(run) = self.seat(slot)?.run() {
            run.queue(id, value);
        }
        self.bell.ring();
        Ok(())
    }

    /// Whether every change of `set_param` has been taken by a block (an empty slot has none
    /// waiting).
    pub fn params_taken(&self, slot: u32) -> Result<bool, String> {
        let taken = (self.seat(slot)?.run().as_ref()).is_none_or(|run| run.events.is_empty());
        // A block asked for while the main thread was at the seat was passed over.
        self.bell.ring();
        Ok(taken)
    }

    /// What the slot's plugin has been run for since it was installed. Never waits.
    pub fn blocks(&self, slot: u32) -> Blocks {
        let Some(seat) = self.shared.seats.get(slot as usize) else {
            return Blocks::default();
        };
        let ended = seat.ended_ns.load(SeqCst);
        Blocks {
            count: seat.blocks.load(SeqCst),
            since: (ended > 0).then(|| Duration::from_nanos(monotonic_ns().saturating_sub(ended))),
            // Audio threads look in at a seat only for a moment unless they run a block.
            in_one: seat.busy.load(SeqCst),
        }
    }

    /// The person took hold of a parameter in the window, or let go of it.
    pub fn touch(&mut self, slot: u32, id: u32, on: bool) -> Result<(), String> {
        if let Some(run) = self.seat(slot)?.run() {
            run.touch(id, on);
        }
        // A block asked for while the main thread was at the seat was passed over.
        self.bell.ring();
        Ok(())
    }

    /// Does `change` to the output sets of the slot's plugin while no block runs at it; `None`
    /// when the slot is empty or its plugin makes no sets.
    pub fn outputs<T>(
        &mut self,
        slot: u32,
        change: impl FnOnce(&mut Outputs) -> T,
    ) -> Result<Option<T>, String> {
        let done = {
            let mut seat = self.seat(slot)?;
            (seat.run().as_mut())
                .and_then(|run| run.processor.outputs())
                .map(change)
        };
        // A block asked for while the main thread was at the seat was passed over.
        self.bell.ring();
        Ok(done)
    }

    /// Drops the parameter changes of `set_param` that no block has taken yet. Before a state
    /// is put back: a change made before it must not land after it.
    pub fn forget_params(&mut self, slot: u32) -> Result<(), String> {
        if let Some(run) = self.seat(slot)?.run() {
            run.events.retain(|e| matches!(e, ToPlugin::Midi { .. }));
        }
        self.bell.ring();
        Ok(())
    }

    /// Ends the audio threads and drops every plugin they ran; true when it did. A thread
    /// stuck inside a plugin is left behind with all the plugins (false): the process is about
    /// to end, and nothing of those plugins may be touched any more.
    pub fn stop(self) -> bool {
        self.shared.quit.store(true, SeqCst);
        self.bell.ring();
        let until = Instant::now() + ANSWER;
        while self.threads.iter().any(|t| !t.is_finished()) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
            self.bell.ring();
        }
        if self.threads.iter().any(|t| !t.is_finished()) {
            // Never dropped: a thread is still inside one of the plugins.
            std::mem::forget(self.shared);
            return false;
        }
        for thread in self.threads {
            drop(thread.join());
        }
        true
    }
}

/// `sched_setscheduler` for this thread, where the PC's limits allow a real-time priority.
fn realtime_by_limit() -> Result<u32, String> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: plain calls; `limit` is written by the first before it is read, and 0 is the
    // calling thread.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_RTPRIO, &mut limit) != 0 || limit.rlim_cur < 1 {
            return Err("RLIMIT_RTPRIO is 0".into());
        }
        let priority = u64::from(PRIORITY).min(limit.rlim_cur) as u32;
        let param = libc::sched_param {
            sched_priority: priority as i32,
        };
        if libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) != 0 {
            return Err(format!(
                "sched_setscheduler: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(priority)
    }
}

/// Asks rtkit, on the system bus, to make this thread real-time.
fn realtime_by_rtkit() -> Result<u32, String> {
    use dbus::blocking::Connection;
    use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;

    const RTKIT: &str = "org.freedesktop.RealtimeKit1";
    let error = |e: dbus::Error| format!("rtkit: {e}");
    let bus = Connection::new_system().map_err(error)?;
    let rtkit = bus.with_proxy(
        RTKIT,
        "/org/freedesktop/RealtimeKit1",
        Duration::from_secs(2),
    );
    let most: i32 = rtkit.get(RTKIT, "MaxRealtimePriority").map_err(error)?;
    let run_us: i64 = rtkit.get(RTKIT, "RTTimeUSecMax").map_err(error)?;
    let priority = PRIORITY.min(most.max(1) as u32);
    // rtkit refuses a process that may run without end: it wants a limit on how long a
    // real-time thread runs without sleeping, no longer than its own.
    // SAFETY: plain calls; `limit` is written by the first before it is read.
    unsafe {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        libc::getrlimit(libc::RLIMIT_RTTIME, &mut limit);
        let most = run_us.max(0) as libc::rlim_t;
        limit.rlim_cur = limit.rlim_cur.min(most);
        limit.rlim_max = limit.rlim_max.min(most);
        if libc::setrlimit(libc::RLIMIT_RTTIME, &limit) != 0 {
            return Err(format!(
                "RLIMIT_RTTIME: {}",
                std::io::Error::last_os_error()
            ));
        }
    }
    // SAFETY: a plain call.
    let thread = unsafe { libc::gettid() } as u64;
    rtkit
        .method_call::<(), _, _, _>(RTKIT, "MakeThreadRealtime", (thread, priority))
        .map_err(error)?;
    Ok(priority)
}

/// Asks for a real-time priority for this thread, before its loop starts (this may wait for
/// the bus). True when it got one.
fn realtime() -> bool {
    #[cfg(any(test, feature = "dev-hooks"))]
    let choice = std::env::var(RT_ENV).unwrap_or_default();
    #[cfg(not(any(test, feature = "dev-hooks")))]
    let choice = String::new();
    let got = match choice.as_str() {
        "off" => Err("switched off".to_string()),
        "rtkit" => realtime_by_rtkit(),
        _ => realtime_by_limit()
            .or_else(|limit| realtime_by_rtkit().map_err(|rtkit| format!("{limit}; {rtkit}"))),
    };
    match &got {
        Ok(priority) => eprintln!("meloet-plughost: audio thread at real-time priority {priority}"),
        Err(why) => eprintln!("meloet-plughost: no real-time priority for the audio thread: {why}"),
    }
    got.is_ok()
}

/// One audio thread. All of them do the same: sleep on the bell, and run whatever block is
/// asked for at a seat no other thread is at.
fn run(shared: Arc<Shared>, first: bool) {
    let realtime = !shared.offline && realtime();
    if first {
        shared.first_is_realtime.store(realtime, SeqCst);
    } else if !realtime && shared.first_is_realtime.load(SeqCst) {
        // Without a real-time priority (rtkit gives one user only so many) this thread would
        // take blocks and then be late with them, while the real-time threads sleep. Fewer
        // threads serve every seat all the same.
        eprintln!("meloet-plughost: this audio thread ends; the others run the plugins");
        return;
    }
    let bell = Bell::new(shared.map.clone());
    loop {
        let seen = bell.count();
        if shared.quit.load(SeqCst) {
            return;
        }
        let mut worked = false;
        for seat in shared.seats.iter() {
            // A seat another thread is at is passed over: that thread looks at every seat
            // again when it is done, and the main thread rings the bell when it leaves one.
            if let Some(mut taken) = seat.take()
                && let Some(run) = taken.run()
                && run.serve()
            {
                seat.served();
                worked = true;
            }
        }
        if !worked {
            bell.wait(seen, IDLE_NS);
        }
    }
}

#[cfg(test)]
mod tests {
    //! The audio thread's own code allocates nothing: counted here with the engine's end and
    //! the plugin's end of one slot on the test's thread. What a plugin allocates inside its
    //! own calls is not counted (`crate::rtcheck`).

    use std::path::Path;

    use meloet_plugin::ipc::futex::monotonic_ns;
    use meloet_plugin::ipc::{EngineEnd, Geometry};
    use meloet_plugin::wire::{OutputSetting, OutputSettings};
    use meloet_plugin::{PluginKey, PluginRole};

    use super::*;
    use crate::formats::{Activation, Loaded, fake, lv2, vst3};

    /// For an instrument.
    const ACTIVATION: Activation = Activation {
        sample_rate: 48_000.0,
        max_frames: 256,
        offline: false,
        role: PluginRole::Instrument,
    };

    /// 300 blocks with keys, parameters from meloet's ring and from the main thread, and a
    /// reset; how often the audio thread's code allocated or freed, and the loudest sample.
    fn drive(mut loaded: Loaded) -> (u64, f32) {
        let map = Arc::new(
            Mapping::create(Geometry {
                max_frames: 256,
                channels: 2,
                slots: 1,
                to_plugin_events: 64,
                from_plugin_events: 64,
            })
            .unwrap(),
        );
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let end = PluginEnd::new(map.clone(), 0).unwrap();
        let ids: Vec<u32> = (loaded.controller.params().iter())
            .filter(|p| p.automatable)
            .take(8)
            .map(|p| p.id)
            .collect();
        let (mut run, mut moved) = SlotRun::new(&map, end, loaded.processor, loaded.plugin.latency);
        moved.watch(true);
        let input: Vec<f32> = (0..256).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        let mut out = [0.0f32; 256];
        let mut said = Vec::new();
        let mut loudest = 0.0f32;
        let before = rtcheck::count();
        for block in 0..300u32 {
            let frames = 1 + (block as usize * 37) % 256;
            assert!(engine.begin(frames));
            engine.write_input(0, &input);
            engine.write_input(1, &input);
            let key = 48 + (block / 20 % 12) as u8;
            match block % 20 {
                0 => engine.push_event(ToPlugin::Midi {
                    frame: 0,
                    data: [0x90, key, 100],
                }),
                15 => engine.push_event(ToPlugin::Midi {
                    frame: 0,
                    data: [0x80, key, 0],
                }),
                7 => engine.push_event(ToPlugin::Midi {
                    frame: 0,
                    data: [0xe0, 0, 80],
                }),
                _ => true,
            };
            if let Some(&id) = ids.get(block as usize % 8) {
                let value = f64::from(block % 10) / 10.0;
                engine.push_event(ToPlugin::Param {
                    frame: 0,
                    id,
                    value,
                });
                // A point inside the block: LV2 runs it in pieces.
                engine.push_event(ToPlugin::Param {
                    frame: frames as u32 / 2,
                    id,
                    value: 1.0 - value,
                });
                run.queue(ids[0], value);
            }
            if block == 200 {
                engine.set_flags(block_flags::RESET);
            }
            engine.submit();
            assert!(run.serve());
            assert!(engine.wait(monotonic_ns()));
            engine.read_output(0, &mut out);
            loudest = out.iter().fold(loudest, |m, x| m.max(x.abs()));
            while engine.pop_event().is_some() {}
            // The main thread's side, between blocks as it would be.
            loaded.controller.poll(&mut said);
        }
        let counted = rtcheck::count() - before;
        drop(run);
        (counted, loudest)
    }

    /// Counts the parameter changes of each block, by id.
    struct Count(Arc<[std::sync::atomic::AtomicU32; 8]>);

    impl Processor for Count {
        fn process(&mut self, block: &mut ProcessBlock<'_>) -> bool {
            for cell in self.0.iter() {
                cell.store(0, SeqCst);
            }
            for event in block.events {
                if let ToPlugin::Param { id, .. } = *event {
                    self.0[id as usize % 8].fetch_add(1, SeqCst);
                }
            }
            for output in block.outputs.iter_mut() {
                output.fill(0.0);
            }
            true
        }
        fn reset(&mut self) {}
    }

    /// Stands for a plugin whose gate the main thread holds while `busy`: then it is not run.
    /// The events of the blocks it runs are written down in `heard`.
    struct Gated {
        busy: Arc<AtomicBool>,
        heard: Arc<std::sync::Mutex<Vec<ToPlugin>>>,
    }

    impl Processor for Gated {
        fn process(&mut self, block: &mut ProcessBlock<'_>) -> bool {
            for output in block.outputs.iter_mut() {
                output.fill(0.0);
            }
            if self.busy.load(SeqCst) {
                return false;
            }
            let mut heard = self.heard.lock().unwrap();
            for &event in block.events {
                if heard.len() < heard.capacity() {
                    heard.push(event);
                }
            }
            true
        }
        fn reset(&mut self) {}
    }

    /// A block that goes round the plugin (its gate is held) loses no key: its events reach
    /// the plugin with the next block that runs, at its first frame. When they fill the room,
    /// a key let go takes the place of another event. After a reset no key of before starts.
    #[test]
    fn the_events_of_a_block_the_plugin_did_not_run_go_with_the_next() {
        let map = Arc::new(
            Mapping::create(Geometry {
                max_frames: 64,
                channels: 2,
                slots: 1,
                to_plugin_events: 64,
                from_plugin_events: 64,
            })
            .unwrap(),
        );
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let end = PluginEnd::new(map.clone(), 0).unwrap();
        let busy = Arc::new(AtomicBool::new(false));
        let heard = Arc::new(std::sync::Mutex::new(Vec::with_capacity(1024)));
        let gated = Gated {
            busy: busy.clone(),
            heard: heard.clone(),
        };
        let (mut run, _moved) = SlotRun::new(&map, end, Box::new(gated), 0);
        let midi = |frame, data| ToPlugin::Midi { frame, data };
        let (on, off) = ([0x90, 60, 100], [0x80, 60, 0]);
        let mut block = |run: &mut SlotRun, frames: usize, events: &[ToPlugin], flags: u32| {
            assert!(engine.begin(frames));
            for &event in events {
                assert!(engine.push_event(event));
            }
            engine.set_flags(flags);
            engine.submit();
            assert!(run.serve());
            assert!(engine.wait(monotonic_ns()));
            let mut heard = heard.lock().unwrap();
            let got = heard.clone();
            heard.clear();
            got
        };
        let before = rtcheck::count();

        busy.store(true, SeqCst);
        let param = ToPlugin::Param {
            frame: 30,
            id: 5,
            value: 0.5,
        };
        let skipped = [midi(10, on), param, midi(50, off)];
        assert!(block(&mut run, 64, &skipped, 0).is_empty());
        busy.store(false, SeqCst);
        let at_head = [
            midi(0, on),
            ToPlugin::Param {
                frame: 0,
                id: 5,
                value: 0.5,
            },
            midi(0, off),
            midi(3, [0x90, 62, 100]),
        ];
        assert_eq!(block(&mut run, 16, &[midi(3, [0x90, 62, 100])], 0), at_head);
        assert!(block(&mut run, 16, &[], 0).is_empty());

        busy.store(true, SeqCst);
        assert!(block(&mut run, 64, &skipped, 0).is_empty());
        busy.store(false, SeqCst);
        let after_reset = [at_head[1], at_head[2]];
        assert_eq!(block(&mut run, 64, &[], block_flags::RESET), after_reset);

        // Full of parameter changes from the main thread: a new key is lost, a key let go and
        // the pedal let go are not.
        busy.store(true, SeqCst);
        while run.events.len() < run.events.capacity() {
            run.queue(7, 0.25);
        }
        let pedal_up = [0xb0, 64, 0];
        let late = [midi(0, [0x90, 64, 100]), midi(20, off), midi(30, pedal_up)];
        assert!(block(&mut run, 64, &late, 0).is_empty());
        busy.store(false, SeqCst);
        let got = block(&mut run, 64, &[], 0);
        let keys: Vec<ToPlugin> = (got.iter().copied())
            .filter(|e| matches!(e, ToPlugin::Midi { .. }))
            .collect();
        assert_eq!(keys, [midi(0, off), midi(0, pedal_up)]);
        assert_eq!(got.len(), run.events.capacity());
        assert_eq!(rtcheck::count() - before, 0);
    }

    /// While the person holds a parameter in the window, meloet's points for it are passed
    /// over; the person's own changes and the other parameters' points are not.
    #[test]
    fn points_of_a_parameter_held_in_the_window_are_passed_over() {
        let map = Arc::new(
            Mapping::create(Geometry {
                max_frames: 64,
                channels: 2,
                slots: 1,
                to_plugin_events: 64,
                from_plugin_events: 64,
            })
            .unwrap(),
        );
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let end = PluginEnd::new(map.clone(), 0).unwrap();
        let counts: Arc<[std::sync::atomic::AtomicU32; 8]> = Arc::new(Default::default());
        let (mut run, mut moved) = SlotRun::new(&map, end, Box::new(Count(counts.clone())), 0);
        let mut block = |run: &mut SlotRun, held: Option<u32>| {
            assert!(engine.begin(64));
            for (frame, id) in [(10, 5), (63, 5), (63, 6)] {
                engine.push_event(ToPlugin::Param {
                    frame,
                    id,
                    value: 0.5,
                });
            }
            if let Some(id) = held {
                run.queue(id, 0.25);
            }
            engine.submit();
            assert!(run.serve());
            assert!(engine.wait(monotonic_ns()));
            [counts[5].load(SeqCst), counts[6].load(SeqCst)]
        };
        assert_eq!(block(&mut run, None), [2, 1]);
        assert_eq!(moved.take().count(), 0, "nobody watches");
        moved.watch(true);
        run.touch(5, true);
        assert_eq!(block(&mut run, Some(5)), [1, 1]);
        // Neither the held parameter's points nor the person's own change are meloet's.
        assert_eq!(moved.take().collect::<Vec<_>>(), [(6, 0.5)]);
        run.touch(5, false);
        assert_eq!(block(&mut run, None), [2, 1]);
        let told: Vec<_> = moved.take().collect();
        assert_eq!(told, [(5, 0.5), (5, 0.5), (6, 0.5)]);
        moved.watch(false);
        assert_eq!(block(&mut run, None), [2, 1]);
        assert_eq!(moved.take().count(), 0);
    }

    /// An audio thread reads the bell, finds the seat taken by the main thread and sleeps on
    /// what it read: the main thread rings when it leaves, or a block asked for meanwhile
    /// waits until `IDLE_NS`.
    #[test]
    fn taking_hold_of_a_parameter_rings_the_bell_after() {
        let map = Arc::new(
            Mapping::create(Geometry {
                max_frames: 64,
                channels: 2,
                slots: 1,
                to_plugin_events: 64,
                from_plugin_events: 64,
            })
            .unwrap(),
        );
        let _engine = EngineEnd::new(map.clone(), 0).unwrap();
        let end = PluginEnd::new(map.clone(), 0).unwrap();
        let counts = Arc::new(Default::default());
        let (run, _moved) = SlotRun::new(&map, end, Box::new(Count(counts)), 0);
        let mut handle = start(map.clone(), true).unwrap();
        handle.install(run).unwrap();
        let bell = Bell::new(map);
        for on in [true, false] {
            let seen = bell.count();
            handle.touch(0, 5, on).unwrap();
            assert_ne!(bell.count(), seen, "touch {on}");
        }
        assert!(handle.stop());
    }

    /// What a plugin makes of a jump of a parameter in the middle of a block: the block of
    /// 512 frames gets the points (255, before) and (256, after) of `name`; the loudness of
    /// its two halves against a block without the jump. Prints what it found.
    fn jump_inside_the_block(key: &str, bundle: &str, name: &str) -> Option<(f32, f32)> {
        if !Path::new(bundle).exists() {
            eprintln!("{bundle} is not installed; nothing tested");
            return None;
        }
        let activation = Activation {
            max_frames: 512,
            ..ACTIVATION
        };
        let key: PluginKey = key.parse().unwrap();
        let defaults = OutputSettings::default();
        let mut loaded =
            crate::formats::load(&key, Path::new(bundle), activation, &defaults).unwrap();
        let params = loaded.controller.params();
        let param = (params.iter())
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("no {name}"));
        let (id, before) = (param.id, 0.9);
        let map = Arc::new(
            Mapping::create(Geometry {
                max_frames: 512,
                channels: 2,
                slots: 1,
                to_plugin_events: 64,
                from_plugin_events: 64,
            })
            .unwrap(),
        );
        let mut engine = EngineEnd::new(map.clone(), 0).unwrap();
        let end = PluginEnd::new(map.clone(), 0).unwrap();
        let (mut run, _moved) = SlotRun::new(&map, end, loaded.processor, 0);
        let mut out = [0.0f32; 512];
        let mut block = |events: &[ToPlugin]| {
            assert!(engine.begin(512));
            engine.write_input(0, &[0.0; 512]);
            engine.write_input(1, &[0.0; 512]);
            for &event in events {
                engine.push_event(event);
            }
            engine.submit();
            assert!(run.serve());
            assert!(engine.wait(monotonic_ns()));
            engine.read_output(0, &mut out);
            while engine.pop_event().is_some() {}
            out
        };
        let rms = |x: &[f32]| (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
        let note = ToPlugin::Midi {
            frame: 0,
            data: [0x90, 57, 100],
        };
        block(&[
            note,
            ToPlugin::Param {
                frame: 0,
                id,
                value: before,
            },
        ]);
        for _ in 0..40 {
            block(&[]);
        }
        let steady = block(&[]);
        let jumped = block(&[
            ToPlugin::Param {
                frame: 255,
                id,
                value: before,
            },
            ToPlugin::Param {
                frame: 256,
                id,
                value: 0.0,
            },
        ]);
        let halves = (
            rms(&jumped[..256]) / rms(&steady[..256]),
            rms(&jumped[256..]) / rms(&steady[256..]),
        );
        eprintln!("{key:?} {name} ({id}) from {before:.3} to 0 at frame 256: halves {halves:?}");
        Some(halves)
    }

    /// `cargo test -p meloet-plughost -- --ignored surge_xt_takes_a_jump --nocapture`
    #[test]
    #[ignore = "needs Surge XT"]
    fn surge_xt_takes_a_jump_inside_the_block() {
        for (key, bundle) in [
            (
                "vst3:ABCDEF019182FAEB566D624153675854",
                "/usr/lib/vst3/Surge XT.vst3",
            ),
            (
                "lv2:https://surge-synthesizer.github.io/lv2/surge-xt",
                "/usr/lib/lv2/Surge XT.lv2",
            ),
        ] {
            // JUCE takes the last value of a block for all of it (docs/history/research/
            // automation-vst3.md): the first half is not as loud as before either.
            if let Some((first, second)) = jump_inside_the_block(key, bundle, "Global Volume") {
                assert!(second < 0.1 && first < 0.9, "{first} {second}");
            }
        }
    }

    #[test]
    fn the_fake_plugins_run_without_allocating() {
        for name in ["sine", "pass", "outs"] {
            let (counted, loudest) = drive(fake::make(name, ACTIVATION).unwrap());
            assert_eq!(counted, 0, "{name}");
            assert!(loudest > 0.1, "{name}: {loudest}");
        }
    }

    /// `on`: the output set of this id is heard besides the ones heard by default.
    fn real(key: &str, bundle: &str, role: PluginRole, on: Option<&str>) {
        if !Path::new(bundle).exists() {
            eprintln!("{bundle} is not installed; nothing tested");
            return;
        }
        let key: PluginKey = key.parse().unwrap();
        let outputs = OutputSettings {
            rule: 1,
            sets: (on.iter())
                .map(|id| OutputSetting {
                    id: id.to_string(),
                    gain_db: -3.0,
                    pan: Some(0.25),
                    on: Some(true),
                })
                .collect(),
        };
        let activation = Activation { role, ..ACTIVATION };
        let mut loaded =
            crate::formats::load(&key, Path::new(bundle), activation, &outputs).unwrap();
        if let Some(sets) = loaded.processor.outputs() {
            sets.set(&outputs, false);
        }
        let (counted, loudest) = drive(loaded);
        assert_eq!(counted, 0, "{key:?} {on:?}");
        assert!(loudest > 0.001, "{key:?}: {loudest}");
    }

    #[test]
    #[ignore = "needs Surge XT, LSP Plugins and Zam plugins"]
    fn real_plugins_run_without_meloet_allocating() {
        // One after another on one thread, as a host process's main thread would load them.
        let _ = (vst3::list, lv2::list);
        for on in [None, Some("bus1")] {
            real(
                "vst3:ABCDEF019182FAEB566D624153675854",
                "/usr/lib/vst3/Surge XT.vst3",
                PluginRole::Instrument,
                on,
            );
        }
        for on in [None, Some("audio_out_3")] {
            real(
                "lv2:https://surge-synthesizer.github.io/lv2/surge-xt",
                "/usr/lib/lv2/Surge XT.lv2",
                PluginRole::Instrument,
                on,
            );
        }
        real(
            "vst3:647370206B31732020202020756E7363",
            "/usr/lib/vst3/lsp-plugins.vst3",
            PluginRole::Effect,
            None,
        );
        real(
            "lv2:http://lsp-plug.in/plugins/lv2/compressor_stereo",
            "/usr/lib/lv2/lsp-plugins.lv2",
            PluginRole::Effect,
            None,
        );
        real(
            "vst3:2046504473616C63504D435A00000000",
            "/usr/lib/vst3/ZamComp.vst3",
            PluginRole::Effect,
            None,
        );
        real(
            "lv2:urn:zamaudio:ZamComp",
            "/usr/lib/lv2/ZamComp.lv2",
            PluginRole::Effect,
            None,
        );
        // What the audio thread does for an LV2 plugin's window.
        for (key, bundle, role) in [
            (
                "lv2:https://surge-synthesizer.github.io/lv2/surge-xt",
                "/usr/lib/lv2/Surge XT.lv2",
                PluginRole::Instrument,
            ),
            (
                "lv2:http://lsp-plug.in/plugins/lv2/compressor_stereo",
                "/usr/lib/lv2/lsp-plugins.lv2",
                PluginRole::Effect,
            ),
        ] {
            let key: PluginKey = key.parse().unwrap();
            let activation = Activation { role, ..ACTIVATION };
            let loaded = lv2::load_with_window(&key, Path::new(bundle), activation).unwrap();
            let (counted, _) = drive(loaded);
            assert_eq!(counted, 0, "{key:?} with a window");
        }
    }
}
