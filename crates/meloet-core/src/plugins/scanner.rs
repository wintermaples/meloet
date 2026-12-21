//! Runs the scans (docs/architecture.md 20-4): one thread takes the jobs in order; while a job
//! runs, a few more threads each scan one bundle at a time with a child process
//! (`meloet-plughost scan`). Another thread writes the scan file, so that it is written
//! while a job runs too: a first scan takes minutes.
//!
//! A child that dies or goes quiet after a `Probing` stopped at that plugin: the plugin is
//! recorded as stopped and the bundle is scanned on by a new child that passes it over. A
//! child that goes quiet is killed; none is left behind.
//!
//! A child that cannot be started, or that ends, goes quiet or says anything else before its
//! `Hello` of this meloet's wire version, is no plugin host of this meloet (one of another
//! build left beside it, one that cannot run here): nothing of its bundle is recorded, and
//! the bundles left of the job that it would scan are not taken, as every child of the same
//! kind would be the same.
//!
//! A Windows bundle ([`WineOptions::host_of`]) is scanned by the Windows host process under
//! Wine, after meloet's prefix is made ready, and its record says so; without a Wine that runs
//! plugins (none found, switched off, or older than 11.0: [`WineOptions::usable`], asked when
//! the first Windows bundle is met) it is not scanned at all, and what was recorded of it
//! before goes (docs/architecture.md 20-17). That is on Linux: on Windows every bundle is
//! scanned by meloet's own host process.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use meloet_plugin::scan::{
    BundleRecord, BundleStamp, PluginInfo, ScanCache, StopReason, StoppedEntry, bundle_format,
    stopped_name,
};
use meloet_plugin::wire::{ScanOutput, WIRE_VERSION, WireError, read_frame};
use meloet_plugin::{HostKind, PluginFormat, launch, winpath};

use super::os;
use super::wine::{self, WineOptions};
use super::{PluginOptions, ScanJob, ScanNews, ScanWhat};

/// How often a thread that waits for a child looks whether meloet is ending.
const STOP_TICK: Duration = Duration::from_millis(100);
/// Folders inside a place are looked into this deep for bundles (VST3 allows a folder for
/// each maker).
const PLACE_DEPTH: u32 = 3;

/// How many bundles are scanned at once: half of the processors, so that the other half stays
/// with the screen and whatever else the PC does, and four at most: the big bundles are read
/// from the disk and more children gain little. The children run at the lowest priority of
/// the ordinary processes (`launch::low_priority`).
fn workers() -> usize {
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    (cpus / 2).clamp(1, 4)
}

type News = Arc<dyn Fn(ScanNews) + Send + Sync>;

struct Context {
    exe: PathBuf,
    env: Vec<(OsString, OsString)>,
    timeout: Duration,
    stop: Arc<AtomicBool>,
    news: News,
    wine: Option<WineOptions>,
}

impl Context {
    /// What the bundle is scanned in; `None` for a Windows bundle that cannot be: without a
    /// Wine that runs plugins, or with a path Wine has no name for. On Windows every bundle
    /// is native.
    fn host_of(&self, path: &Path, format: PluginFormat) -> Option<HostKind> {
        if cfg!(windows) {
            return Some(HostKind::Native);
        }
        let Some(options) = &self.wine else {
            return wine::host_of(path, format)
                .is_native()
                .then_some(HostKind::Native);
        };
        let host = options.host_of(path, format);
        if host == HostKind::Wine {
            options.usable().ok()?;
            if let Err(e) = winpath::to_windows(path, Some(&options.prefix.join("drive_c"))) {
                eprintln!(
                    "meloet: {} is not scanned: Wine has no name for it ({e})",
                    path.display()
                );
                return None;
            }
        }
        Some(host)
    }

    /// Whether Windows plugins are scanned and load: there is a Wine that runs them.
    fn wine_usable(&self) -> bool {
        (self.wine.as_ref()).is_some_and(|options| options.usable().is_ok())
    }

    /// The prefix is made ready before the first Windows bundle of a job is scanned; when it
    /// cannot be, the Windows bundles are left as they were.
    fn prepare(&self, todo: &mut Vec<Todo>) {
        if !todo.iter().any(|t| t.host == HostKind::Wine) {
            return;
        }
        let ready = (self.wine.as_ref()).map_or(Err(String::new()), WineOptions::prepare);
        if ready.is_err() {
            todo.retain(|t| t.host == HostKind::Native);
        }
    }

    /// The program of the children of `host`, for the log.
    fn exe_of(&self, host: HostKind) -> &Path {
        match (host, &self.wine) {
            (HostKind::Wine, Some(options)) => &options.exe,
            _ => &self.exe,
        }
    }
}

/// The kinds of children found to be no plugin host of this meloet in a job.
#[derive(Default)]
struct Unusable {
    native: AtomicBool,
    wine: AtomicBool,
}

impl Unusable {
    fn of(&self, host: HostKind) -> &AtomicBool {
        match host {
            HostKind::Native => &self.native,
            HostKind::Wine => &self.wine,
        }
    }
}

pub struct Scanner {
    tx: Option<Sender<Box<ScanJob>>>,
    saves: Option<Sender<Box<ScanCache>>>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Scanner {
    /// `news` is called on the scanner's threads.
    pub fn start(
        options: &PluginOptions,
        news: impl Fn(ScanNews) + Send + Sync + 'static,
    ) -> Scanner {
        let stop = Arc::new(AtomicBool::new(false));
        let context = Context {
            exe: options.host_exe.clone(),
            env: options.child_env.clone(),
            timeout: options.scan_timeout,
            stop: stop.clone(),
            news: Arc::new(news),
            wine: options.wine.clone(),
        };
        let (tx, rx) = mpsc::channel();
        let scans = std::thread::Builder::new()
            .name("meloet-scan".into())
            .spawn(move || run(&context, &rx))
            .expect("failed to start the scan thread");
        let (saves, to_save) = mpsc::channel();
        let cache_dir = options.cache_dir.clone();
        let writes = std::thread::Builder::new()
            .name("meloet-scan-save".into())
            .spawn(move || write(cache_dir.as_deref(), &to_save))
            .expect("failed to start the thread that writes the scan file");
        Scanner {
            tx: Some(tx),
            saves: Some(saves),
            stop,
            threads: vec![scans, writes],
        }
    }

    /// Runs after the jobs asked for before it. Its news end with `ScanNews::Done`.
    pub fn scan(&self, job: ScanJob) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Box::new(job));
        }
    }

    /// Writes the scan file, after the ones asked for before it and whatever the jobs do
    /// meanwhile.
    pub fn save(&self, cache: ScanCache) {
        if let Some(saves) = &self.saves {
            let _ = saves.send(Box::new(cache));
        }
    }
}

impl Drop for Scanner {
    /// Gives up the scans (their children are killed), writes what was still to be written
    /// and waits for the threads.
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        drop((self.tx.take(), self.saves.take()));
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn run(context: &Context, rx: &Receiver<Box<ScanJob>>) {
    while let Ok(job) = rx.recv() {
        if !context.stop.load(Relaxed) {
            run_job(context, *job);
        }
    }
}

fn write(cache_dir: Option<&Path>, rx: &Receiver<Box<ScanCache>>) {
    while let Ok(mut cache) = rx.recv() {
        // Each one is the whole file: only the newest of those that wait is worth writing.
        while let Ok(newer) = rx.try_recv() {
            cache = newer;
        }
        if let Some(dir) = cache_dir
            && let Err(e) = cache.save(dir)
        {
            eprintln!("meloet: the plugin scan was not saved: {e}");
        }
    }
}

/// One bundle to scan.
struct Todo {
    path: PathBuf,
    format: PluginFormat,
    host: HostKind,
    stamp: BundleStamp,
    /// Passed over from the first child on.
    skip: Vec<String>,
    /// In the record whatever this scan finds.
    plugins: Vec<PluginInfo>,
    stopped: Vec<StoppedEntry>,
    /// The record before this scan, for the names of what stops.
    before: Option<BundleRecord>,
}

impl Todo {
    fn fresh(
        path: PathBuf,
        (format, host): (PluginFormat, HostKind),
        stamp: BundleStamp,
        before: Option<BundleRecord>,
    ) -> Todo {
        Todo {
            path,
            format,
            host,
            stamp,
            skip: Vec::new(),
            plugins: Vec::new(),
            stopped: Vec::new(),
            before,
        }
    }
}

fn run_job(context: &Context, job: ScanJob) {
    let id = job.id;
    let todo = match job.what {
        ScanWhat::Places { places, all } => {
            let found: Vec<(PathBuf, (PluginFormat, HostKind))> = bundles_in(&places)
                .into_iter()
                .filter_map(|(path, format)| {
                    let host = context.host_of(&path, format)?;
                    Some((path, (format, host)))
                })
                .collect();
            let in_places = |b: &&BundleRecord| places.iter().any(|p| b.path.starts_with(p));
            let without_wine = |b: &&BundleRecord| !b.host.is_native() && !context.wine_usable();
            let gone = job
                .known
                .bundles
                .iter()
                .filter(|b| {
                    (in_places(b) && !found.iter().any(|(path, _)| *path == b.path))
                        || without_wine(b)
                })
                .map(|b| b.path.clone())
                .collect();
            let mut todo: Vec<Todo> = found
                .into_iter()
                .filter_map(|(path, kind)| places_todo(path, kind, &job.known, all))
                .collect();
            context.prepare(&mut todo);
            (context.news)(ScanNews::Counted {
                job: id,
                total: todo.len() as u32,
                gone,
            });
            todo
        }
        ScanWhat::Retry { path, id: plugin } => {
            let mut todo: Vec<Todo> = (bundle_format(&path))
                .and_then(|format| Some((format, context.host_of(&path, format)?)))
                .and_then(|kind| retry_todo(path, kind, plugin, &job.known))
                .into_iter()
                .collect();
            context.prepare(&mut todo);
            todo
        }
    };
    let (began, bundles) = (Instant::now(), todo.len());
    let queue = Mutex::new(VecDeque::from(todo));
    let unusable = Unusable::default();
    std::thread::scope(|scope| {
        for n in 0..workers() {
            let (queue, unusable) = (&queue, &unusable);
            // Each thread lives until its last child is gone: a child is killed when the
            // thread that started it ends (`launch::die_with_parent`).
            let spawned = std::thread::Builder::new()
                .name(format!("meloet-scan-{n}"))
                .spawn_scoped(scope, move || {
                    while let Some(todo) = next_todo(context, queue, unusable) {
                        if let Some(record) = scan_bundle(context, todo, unusable) {
                            (context.news)(ScanNews::Bundle {
                                job: id,
                                record: Box::new(record),
                            });
                        }
                    }
                });
            if let Err(e) = spawned {
                eprintln!("meloet: no thread to scan with: {e}");
            }
        }
    });
    if !context.stop.load(Relaxed) {
        (context.news)(ScanNews::Done { job: id });
        let unusable = [HostKind::Native, HostKind::Wine]
            .into_iter()
            .any(|host| unusable.of(host).load(Relaxed));
        if bundles > 0 && !unusable {
            eprintln!(
                "meloet: scanned {bundles} plugin bundle(s) in {:.1} s",
                began.elapsed().as_secs_f64()
            );
        }
    }
}

/// The bundle a thread scans next; none once meloet is ending, when its child would only be
/// started to be killed, and none of a kind once a child of that kind was no plugin host of
/// this meloet (`unusable`).
fn next_todo(
    context: &Context,
    queue: &Mutex<VecDeque<Todo>>,
    unusable: &Unusable,
) -> Option<Todo> {
    if context.stop.load(Relaxed) {
        return None;
    }
    let mut queue = queue.lock().unwrap_or_else(|e| e.into_inner());
    let at = (queue.iter()).position(|todo| !unusable.of(todo.host).load(Relaxed))?;
    queue.remove(at)
}

/// Every bundle in the places, each once, in the order of their paths.
fn bundles_in(places: &[PathBuf]) -> Vec<(PathBuf, PluginFormat)> {
    fn look(dir: &Path, depth: u32, found: &mut Vec<(PathBuf, PluginFormat)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(format) = bundle_format(&path) {
                // A link that points nowhere is no bundle.
                if path.exists() {
                    found.push((path, format));
                }
            } else if depth > 0 && entry.file_type().is_ok_and(|t| t.is_dir()) {
                look(&path, depth - 1, found);
            }
        }
    }
    let mut found = Vec::new();
    for place in places {
        look(place, PLACE_DEPTH, &mut found);
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.dedup_by(|a, b| a.0 == b.0);
    found
}

/// What a scan of places does with one bundle; `None` leaves its record as it is.
fn places_todo(
    path: PathBuf,
    kind: (PluginFormat, HostKind),
    known: &ScanCache,
    all: bool,
) -> Option<Todo> {
    let stamp = BundleStamp::read(&path).ok()?;
    let before = known.get(&path).cloned();
    // An unchanged bundle is looked at again only with `all`, and then as a whole: what
    // stopped in it is tried again too, and recorded again only if it stops again.
    match &before {
        Some(b) if b.stamp == stamp && !all => None,
        _ => Some(Todo::fresh(path, kind, stamp, before)),
    }
}

/// "もう一度ためす": only the one plugin when the bundle is as it was, else the whole bundle.
fn retry_todo(
    path: PathBuf,
    kind: (PluginFormat, HostKind),
    plugin: Option<String>,
    known: &ScanCache,
) -> Option<Todo> {
    let stamp = BundleStamp::read(&path).ok()?;
    let before = known.get(&path).cloned();
    match (&before, &plugin) {
        (Some(b), Some(id)) if b.stamp == stamp => {
            let stopped: Vec<StoppedEntry> = b
                .stopped
                .iter()
                .filter(|s| s.id.as_ref() != Some(id))
                .cloned()
                .collect();
            let skip = b
                .plugins
                .iter()
                .map(|p| p.key.id().to_owned())
                .chain(stopped.iter().filter_map(|s| s.id.clone()))
                .collect();
            Some(Todo {
                skip,
                plugins: b.plugins.clone(),
                stopped,
                ..Todo::fresh(path, kind, stamp, before)
            })
        }
        _ => Some(Todo::fresh(path, kind, stamp, before)),
    }
}

/// How one child ended.
enum End {
    Done,
    /// The bundle cannot be read at all.
    Broken,
    /// It died or went quiet; `at` is the plugin it was reading.
    Stopped {
        at: Option<(String, Option<String>)>,
        reason: StopReason,
    },
}

/// Scans the bundle with as many children as it takes. `None` when meloet is ending, or no
/// child could be started or a child was no plugin host of this meloet (`unusable` is set
/// for its kind then): nothing is known about the bundle then.
fn scan_bundle(context: &Context, todo: Todo, unusable: &Unusable) -> Option<BundleRecord> {
    let Todo {
        path,
        format,
        host,
        stamp,
        mut skip,
        mut plugins,
        mut stopped,
        before,
    } = todo;
    let entry = |id: Option<&str>, name: Option<&str>, reason| StoppedEntry {
        id: id.map(str::to_owned),
        name: stopped_name(&path, id, name, before.as_ref()),
        reason,
    };
    loop {
        let mut found = Vec::new();
        let mut broken = Vec::new();
        let end = run_child(
            context,
            (format, host),
            &path,
            &skip,
            unusable.of(host),
            &mut found,
            &mut broken,
        )?;
        for plugin in found {
            skip.push(plugin.key.id().to_owned());
            if plugins.iter().all(|p| p.key != plugin.key) {
                plugins.push(plugin);
            }
        }
        for (id, name) in broken {
            stopped.push(entry(Some(&id), name.as_deref(), StopReason::Broken));
            skip.push(id);
        }
        match end {
            End::Done => break,
            End::Broken => {
                stopped.push(entry(None, None, StopReason::Broken));
                break;
            }
            // A child that reads again what it was told to pass over would go round forever.
            End::Stopped {
                at: Some((id, name)),
                reason,
            } if !skip.contains(&id) => {
                stopped.push(entry(Some(&id), name.as_deref(), reason));
                skip.push(id);
            }
            End::Stopped { reason, .. } => {
                stopped.push(entry(None, None, reason));
                break;
            }
        }
    }
    Some(BundleRecord {
        path,
        format,
        stamp,
        plugins,
        stopped,
        host,
    })
}

/// One child over the bundle. `found` and `broken` (id and name) get what it read. `None`
/// when meloet is ending, or when no child could be started or the child was no plugin host
/// of this meloet, which sets `unusable` and is told once.
fn run_child(
    context: &Context,
    (format, host): (PluginFormat, HostKind),
    bundle: &Path,
    skip: &[String],
    unusable: &AtomicBool,
    found: &mut Vec<PluginInfo>,
    broken: &mut Vec<(String, Option<String>)>,
) -> Option<End> {
    let Some((mut ours, mut child)) = start_child(context, (format, host), bundle, skip) else {
        unusable.store(true, Relaxed);
        return None;
    };
    let heard = read_child(context, &mut ours, found, broken);
    let _ = child.kill();
    let ended = child.wait();
    match heard {
        Heard::Ended(end) => Some(end),
        Heard::Ending => None,
        Heard::NotOurs(why) => {
            if !unusable.swap(true, Relaxed) {
                let ended = ended.map_or_else(|e| e.to_string(), |status| status.to_string());
                eprintln!(
                    "meloet: {} is no plugin host of this meloet ({why}; then {ended}); the \
                     plugin scan is given up",
                    context.exe_of(host).display()
                );
            }
            None
        }
    }
}

/// A child that scans the bundle, and our end of what it writes to.
fn start_child(
    context: &Context,
    (format, host): (PluginFormat, HostKind),
    bundle: &Path,
    skip: &[String],
) -> Option<(launch::Channel, Child)> {
    let (ours, theirs) = launch::Channel::pair().ok()?;
    let mut command = match (host, &context.wine) {
        (HostKind::Native, _) => {
            launch::scan_command(&context.exe, format, bundle, skip, &theirs, None)
        }
        (HostKind::Wine, Some(options)) => os::wine::scan_command(options, bundle, skip, &theirs),
        (HostKind::Wine, None) => return None,
    }
    .inspect_err(|e| eprintln!("meloet: cannot scan {}: {e}", bundle.display()))
    .ok()?;
    // Plugins built on Qt make a Qt application when they are read. Without this they pick
    // a platform that needs a display (X), and abort where there is none. A scan shows no
    // window. The processes plugins sound in are not given this: they do show windows.
    command.env("QT_QPA_PLATFORM", "offscreen");
    // The X display stays, slow as it makes some (LSP's VST3 bundle: 38 s with it, 8 s
    // without): without it those plugins say they have no window.
    command.envs(context.env.iter().map(|(name, value)| (name, value)));
    let child = launch::spawn(&mut command)
        .inspect_err(|e| {
            eprintln!(
                "meloet: cannot start {}: {e}",
                context.exe_of(host).display()
            )
        })
        .ok()?;
    // The command holds a copy of the socket: with it open here, the child's end would
    // never read as closed.
    drop((command, theirs));
    Some((ours, child))
}

/// What the frames of one child came to.
enum Heard {
    Ended(End),
    /// meloet is ending.
    Ending,
    /// It ended, went quiet or said something else before its `Hello` of this meloet's
    /// version: why, for the log.
    NotOurs(String),
}

/// Reads what a child writes to `ours` until it is over.
fn read_child(
    context: &Context,
    ours: &mut launch::Channel,
    found: &mut Vec<PluginInfo>,
    broken: &mut Vec<(String, Option<String>)>,
) -> Heard {
    // The time limit runs from the last `Probing`; before the first one, from the greeting,
    // and before that from the start.
    let mut last = Instant::now();
    let mut greeted = false;
    let mut at: Option<(String, Option<String>)> = None;
    loop {
        if context.stop.load(Relaxed) {
            return Heard::Ending;
        }
        let left = (last + context.timeout).saturating_duration_since(Instant::now());
        if left.is_zero() {
            if !greeted {
                return Heard::NotOurs("it said nothing".into());
            }
            return Heard::Ended(End::Stopped {
                at,
                reason: StopReason::TimedOut,
            });
        }
        if !launch::wait_readable(ours, left.min(STOP_TICK)) {
            continue;
        }
        let _ = ours.set_read_timeout(Some(left));
        let frame = read_frame::<ScanOutput>(ours).map(|(frame, _)| frame);
        if !greeted {
            match frame {
                Ok(ScanOutput::Hello { version }) if version == WIRE_VERSION => {
                    greeted = true;
                    last = Instant::now();
                    continue;
                }
                Ok(ScanOutput::Hello { version }) => {
                    let why = format!("it speaks version {version}, this meloet {WIRE_VERSION}");
                    return Heard::NotOurs(why);
                }
                Ok(_) => return Heard::NotOurs("it did not begin with hello".into()),
                Err(e) => return Heard::NotOurs(format!("before hello: {e}")),
            }
        }
        match frame {
            Ok(ScanOutput::Probing { id, name }) => {
                last = Instant::now();
                at = Some((id, name));
            }
            Ok(ScanOutput::Found { plugin }) => {
                at = None;
                found.push(plugin);
            }
            Ok(ScanOutput::PluginBroken { id, .. }) => {
                let name = at
                    .take()
                    .filter(|(probed, _)| *probed == id)
                    .and_then(|a| a.1);
                broken.push((id, name));
            }
            Ok(ScanOutput::Broken { .. }) => return Heard::Ended(End::Broken),
            Ok(ScanOutput::Done) => return Heard::Ended(End::Done),
            Err(WireError::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                return Heard::Ended(End::Stopped {
                    at,
                    reason: StopReason::TimedOut,
                });
            }
            Ok(ScanOutput::Hello { .. }) | Err(_) => {
                return Heard::Ended(End::Stopped {
                    at,
                    reason: StopReason::Crashed,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::temp_dir;

    fn bundle(root: &Path, path: &str) -> PathBuf {
        let bundle = root.join(path);
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("plugin.so"), [0u8; 16]).unwrap();
        bundle
    }

    fn info(id: &str) -> PluginInfo {
        PluginInfo {
            key: meloet_plugin::PluginKey::lv2(id).unwrap(),
            name: id.into(),
            vendor: String::new(),
            version: String::new(),
            kind: meloet_plugin::PluginKind::Effect(meloet_plugin::EffectCategory::Other),
            editor: meloet_plugin::EditorKind::None,
            audio_inputs: 2,
            audio_outputs: 2,
        }
    }

    fn stopped(id: Option<&str>) -> StoppedEntry {
        StoppedEntry {
            id: id.map(str::to_owned),
            name: "n".into(),
            reason: StopReason::Crashed,
        }
    }

    fn known(path: &Path, plugins: &[&str], stops: &[Option<&str>]) -> ScanCache {
        ScanCache {
            bundles: vec![BundleRecord {
                path: path.into(),
                format: PluginFormat::Lv2,
                stamp: BundleStamp::read(path).unwrap(),
                plugins: plugins.iter().map(|id| info(id)).collect(),
                stopped: stops.iter().map(|id| stopped(*id)).collect(),
                host: HostKind::Native,
            }],
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_scan_file_is_written_while_a_scan_runs() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp_dir("save-while-scanning");
        let path = bundle(&root, "lv2/slow.lv2");
        // A child that says nothing: its bundle is scanned until the time limit.
        let exe = root.join("quiet-host");
        std::fs::write(&exe, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cache_dir = root.join("cache");
        let options = PluginOptions {
            host_exe: exe,
            cache_dir: Some(cache_dir.clone()),
            usual_places: Vec::new(),
            scan_timeout: Duration::from_secs(3),
            child_env: Vec::new(),
            wait_for_screen: false,
            wine: None,
        };
        let (news_tx, news) = mpsc::channel();
        let scanner = Scanner::start(&options, move |n| {
            let _ = news_tx.send(n);
        });
        scanner.scan(ScanJob {
            id: 1,
            what: ScanWhat::Places {
                places: vec![root.join("lv2")],
                all: false,
            },
            known: ScanCache::default(),
        });
        let counted = news.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(counted, ScanNews::Counted { total: 1, .. }));

        let began = Instant::now();
        scanner.save(known(&path, &["urn:a"], &[]));
        while !ScanCache::is_saved(&cache_dir) {
            assert!(began.elapsed() < Duration::from_secs(1), "not written");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            news.try_recv().is_err(),
            "written before the scan had anything to say"
        );
        assert_eq!(ScanCache::load(&cache_dir).plugins().count(), 1);

        // Ending gives the scan up, and what was asked for last is what the file holds.
        scanner.save(ScanCache::default());
        scanner.save(known(&path, &["urn:a", "urn:b"], &[]));
        drop(scanner);
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "waited for the child"
        );
        assert_eq!(ScanCache::load(&cache_dir).plugins().count(), 2);
    }

    #[test]
    fn no_bundle_is_taken_once_meloet_is_ending() {
        let root = temp_dir("none-taken-once-ending");
        let todo = |n: u32| {
            let path = bundle(&root, &format!("b{n}.lv2"));
            let stamp = BundleStamp::read(&path).unwrap();
            Todo::fresh(path, (PluginFormat::Lv2, HostKind::Native), stamp, None)
        };
        let queue = Mutex::new((0..4).map(todo).collect::<VecDeque<_>>());
        let context = context(Duration::from_secs(1));
        let unusable = Unusable::default();
        assert!(next_todo(&context, &queue, &unusable).is_some());
        unusable.native.store(true, Relaxed);
        assert!(next_todo(&context, &queue, &unusable).is_none());
        unusable.native.store(false, Relaxed);
        assert!(next_todo(&context, &queue, &unusable).is_some());
        context.stop.store(true, Relaxed);
        assert!(next_todo(&context, &queue, &unusable).is_none());
        assert_eq!(
            queue.lock().unwrap().len(),
            2,
            "the bundles left are not taken"
        );
    }

    fn context(timeout: Duration) -> Context {
        Context {
            exe: PathBuf::from("no-host"),
            env: Vec::new(),
            timeout,
            stop: Arc::new(AtomicBool::new(false)),
            news: Arc::new(|_| {}),
            wine: None,
        }
    }

    /// What `read_child` makes of a child that writes `frames` and then ends.
    fn heard(frames: Vec<ScanOutput>) -> (Heard, Vec<PluginInfo>) {
        let (mut ours, mut theirs) = launch::Channel::pair().unwrap();
        let writer = std::thread::spawn(move || {
            for frame in frames {
                meloet_plugin::wire::write_frame(&mut theirs, &frame, &[]).unwrap();
            }
        });
        let (mut found, mut broken) = (Vec::new(), Vec::new());
        let heard = read_child(
            &context(Duration::from_secs(10)),
            &mut ours,
            &mut found,
            &mut broken,
        );
        writer.join().unwrap();
        (heard, found)
    }

    fn not_ours(heard: &Heard) -> bool {
        matches!(heard, Heard::NotOurs(_))
    }

    /// A program beside meloet that is not its plugin host (another build's, one that cannot
    /// run here) is told apart from a plugin that stopped the scan: it does not begin with
    /// the hello of this meloet's version.
    #[test]
    fn a_child_is_a_scan_of_this_meloet_only_after_its_hello() {
        let hello = || ScanOutput::Hello {
            version: WIRE_VERSION,
        };
        let probing = || ScanOutput::Probing {
            id: "urn:a".into(),
            name: Some("A".into()),
        };
        // Ended before it said anything, as a plugin host of an older build does.
        assert!(not_ours(&heard(vec![]).0));
        let other = ScanOutput::Hello {
            version: WIRE_VERSION + 1,
        };
        assert!(not_ours(&heard(vec![other]).0));
        assert!(not_ours(&heard(vec![probing(), ScanOutput::Done]).0));

        let found = ScanOutput::Found {
            plugin: info("urn:a"),
        };
        let (ended, plugins) = heard(vec![hello(), probing(), found, ScanOutput::Done]);
        assert!(matches!(ended, Heard::Ended(End::Done)));
        assert_eq!(plugins, [info("urn:a")]);
        // After its hello, a child that ends is a plugin that stopped it.
        let (crashed, _) = heard(vec![hello(), probing()]);
        assert!(
            matches!(
                &crashed,
                Heard::Ended(End::Stopped { at: Some((id, _)), reason: StopReason::Crashed })
                    if id == "urn:a"
            ),
            "{}",
            not_ours(&crashed)
        );
        let (whole, _) = heard(vec![hello()]);
        assert!(matches!(
            whole,
            Heard::Ended(End::Stopped {
                at: None,
                reason: StopReason::Crashed
            })
        ));

        // A child that says nothing for the whole time limit.
        let (mut ours, _theirs) = launch::Channel::pair().unwrap();
        let quiet = read_child(
            &context(Duration::from_millis(200)),
            &mut ours,
            &mut Vec::new(),
            &mut Vec::new(),
        );
        assert!(not_ours(&quiet));
    }

    #[test]
    fn bundles_are_found_in_a_place_and_in_its_folders() {
        let root = temp_dir("places");
        let a = bundle(&root, "lv2/a.lv2");
        let b = bundle(&root, "vst3/maker/b.vst3");
        bundle(&root, "vst3/c.clap");
        bundle(&root, "vst3/1/2/3/4/too-deep.vst3");
        std::fs::write(root.join("lv2/readme.txt"), "x").unwrap();
        let places = [root.join("lv2"), root.join("vst3"), root.join("missing")];
        let found = bundles_in(&places);
        assert_eq!(
            found,
            [(a.clone(), PluginFormat::Lv2), (b, PluginFormat::Vst3)]
        );
        // A place inside another gives each bundle once.
        let found = bundles_in(&[root.join("lv2"), root.join("lv2")]);
        assert_eq!(found, [(a, PluginFormat::Lv2)]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_bundle_that_is_a_link_is_found_while_it_points_somewhere() {
        let root = temp_dir("linked-places");
        let target = bundle(&root, "elsewhere/a.lv2");
        let place = root.join("lv2");
        std::fs::create_dir_all(&place).unwrap();
        std::os::unix::fs::symlink(&target, place.join("a.lv2")).unwrap();
        std::os::unix::fs::symlink(root.join("gone.lv2"), place.join("b.lv2")).unwrap();
        let found = bundles_in(std::slice::from_ref(&place));
        assert_eq!(found, [(place.join("a.lv2"), PluginFormat::Lv2)]);
    }

    #[test]
    fn a_scan_passes_over_what_has_not_changed_and_what_stopped_but_a_full_one() {
        let root = temp_dir("todo");
        let path = bundle(&root, "a.lv2");
        let lv2 = (PluginFormat::Lv2, HostKind::Native);
        let todo = |known: &ScanCache, all| places_todo(path.clone(), lv2, known, all);

        // Not known: all of it.
        let fresh = todo(&ScanCache::default(), false).unwrap();
        assert!(fresh.skip.is_empty() && fresh.stopped.is_empty() && fresh.before.is_none());

        // Unchanged: left alone, and with "もう一度スキャン" read again as a whole, what
        // stopped too; it is in the record again only if it stops again.
        let cache = known(&path, &["urn:a"], &[Some("urn:b")]);
        assert!(todo(&cache, false).is_none());
        let again = todo(&cache, true).unwrap();
        assert!(again.skip.is_empty() && again.stopped.is_empty() && again.plugins.is_empty());
        assert_eq!(again.before, cache.get(&path).cloned());

        // A bundle that stopped as a whole: the same.
        let cache = known(&path, &[], &[None]);
        assert!(todo(&cache, false).is_none());
        let again = todo(&cache, true).unwrap();
        assert!(again.skip.is_empty() && again.stopped.is_empty() && again.plugins.is_empty());

        // Changed: all of it, whatever stopped before; the old record gives the names.
        std::fs::write(path.join("plugin.so"), [0u8; 17]).unwrap();
        let changed = todo(&cache, false).unwrap();
        assert!(changed.skip.is_empty() && changed.stopped.is_empty());
        assert!(changed.before.is_some());
    }

    #[test]
    fn trying_again_reads_the_one_plugin_or_the_whole_bundle() {
        let root = temp_dir("retry");
        let path = bundle(&root, "a.lv2");
        let cache = known(&path, &["urn:a"], &[Some("urn:b"), Some("urn:c")]);
        let lv2 = (PluginFormat::Lv2, HostKind::Native);
        let one = retry_todo(path.clone(), lv2, Some("urn:b".into()), &cache).unwrap();
        assert_eq!(one.skip, ["urn:a", "urn:c"]);
        assert_eq!(one.plugins.len(), 1);
        assert_eq!(one.stopped, [stopped(Some("urn:c"))]);

        let whole = retry_todo(path.clone(), lv2, None, &cache).unwrap();
        assert!(whole.skip.is_empty() && whole.plugins.is_empty() && whole.stopped.is_empty());

        // The bundle changed since: the whole of it.
        std::fs::write(path.join("plugin.so"), [0u8; 17]).unwrap();
        let changed = retry_todo(path.clone(), lv2, Some("urn:b".into()), &cache).unwrap();
        assert!(changed.skip.is_empty() && changed.plugins.is_empty());

        assert!(retry_todo(root.join("gone.lv2"), lv2, None, &cache).is_none());
    }

    /// What the fake host programs of a test write: a scan of one plugin.
    #[cfg(target_os = "linux")]
    fn frames(plugin: PluginInfo) -> Vec<u8> {
        let mut bytes = Vec::new();
        let hello = ScanOutput::Hello {
            version: WIRE_VERSION,
        };
        for frame in [hello, ScanOutput::Found { plugin }, ScanOutput::Done] {
            meloet_plugin::wire::write_frame(&mut bytes, &frame, &[]).unwrap();
        }
        bytes
    }

    #[cfg(target_os = "linux")]
    fn script(path: &Path, text: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The news of one job, until it is done.
    #[cfg(target_os = "linux")]
    fn job(options: &PluginOptions, places: Vec<PathBuf>, known: ScanCache) -> Vec<ScanNews> {
        let (news_tx, news) = mpsc::channel();
        let scanner = Scanner::start(options, move |n| {
            let _ = news_tx.send(n);
        });
        scanner.scan(ScanJob {
            id: 1,
            what: ScanWhat::Places { places, all: false },
            known,
        });
        let mut said = Vec::new();
        loop {
            let one = news.recv_timeout(Duration::from_secs(20)).unwrap();
            let done = matches!(one, ScanNews::Done { .. });
            said.push(one);
            if done {
                return said;
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn records(news: &[ScanNews]) -> Vec<BundleRecord> {
        let mut records: Vec<BundleRecord> = (news.iter())
            .filter_map(|n| match n {
                ScanNews::Bundle { record, .. } => Some((**record).clone()),
                _ => None,
            })
            .collect();
        records.sort_by(|a, b| a.path.cmp(&b.path));
        records
    }

    /// A Windows bundle (in meloet's prefix, or with only a Windows library, or a single
    /// file) is scanned by the Windows host under Wine and recorded so; a bundle for Linux
    /// beside it by the native host as before. Nothing of Wine runs, and no prefix is made,
    /// while there is no Windows bundle. Without Wine, or with one older than 11.0, the
    /// Windows bundles are not scanned and their records go. Wine and both hosts are scripts
    /// here that write what the hosts would.
    #[cfg(target_os = "linux")]
    #[test]
    fn windows_bundles_are_scanned_under_wine_and_not_without_it() {
        let root = temp_dir("wine-scan");
        let lib = |bundle: &Path, dir: &str| {
            std::fs::create_dir_all(bundle.join("Contents").join(dir)).unwrap();
            std::fs::write(bundle.join("Contents").join(dir).join("x.so"), [0u8; 4]).unwrap();
        };
        let prefix = root.join("prefix");
        let prefix_place = prefix.join("drive_c/Program Files/Common Files/VST3");
        let in_prefix = prefix_place.join("In Prefix.vst3");
        lib(&in_prefix, "x86_64-win");
        let place = root.join("vst3");
        let windows_only = place.join("Windows Only.vst3");
        lib(&windows_only, "x86_64-win");
        let single = place.join("Single.vst3");
        std::fs::write(&single, b"MZ").unwrap();
        let linux = place.join("Both.vst3");
        lib(&linux, "x86_64-linux");
        lib(&linux, "x86_64-win");
        let linux_place = root.join("linux");
        let linux_only = linux_place.join("Linux.vst3");
        lib(&linux_only, "x86_64-linux");

        let windows_plugin = PluginInfo {
            key: "vst3:DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD".parse().unwrap(),
            ..info("urn:windows")
        };
        let linux_plugin = PluginInfo {
            key: "vst3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".parse().unwrap(),
            ..info("urn:linux")
        };
        std::fs::write(root.join("wine-frames"), frames(windows_plugin.clone())).unwrap();
        std::fs::write(root.join("native-frames"), frames(linux_plugin.clone())).unwrap();
        let root_text = root.to_str().unwrap();
        let wine = root.join("bin").join("wine");
        std::fs::create_dir_all(wine.parent().unwrap()).unwrap();
        std::fs::write(root.join("version"), "wine-11.0\n").unwrap();
        script(
            &wine,
            &format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = --version ]; then echo asked >> '{root_text}/asked'; exec cat '{root_text}/version'; fi\n\
                 if [ \"$1\" = wineboot ]; then echo \"$WINEARCH\" > '{root_text}/booted'; exit 0; fi\n\
                 printf '%s|%s\\n' \"$WINEPREFIX\" \"$*\" >> '{root_text}/wine-args'\n\
                 exec cat '{root_text}/wine-frames'\n"
            ),
        );
        let exe = root.join("native-host");
        script(
            &exe,
            &format!("#!/bin/sh\nexec cat '{root_text}/native-frames'\n"),
        );
        let host_exe = PathBuf::from("/opt/meloet/meloet-plughost.exe");
        let wine_options = || WineOptions::new(wine.clone(), host_exe.clone(), prefix.clone());
        let mut options = PluginOptions {
            host_exe: exe,
            cache_dir: None,
            usual_places: Vec::new(),
            scan_timeout: Duration::from_secs(10),
            child_env: Vec::new(),
            wait_for_screen: false,
            wine: Some(wine_options()),
        };

        let news = job(&options, vec![linux_place.clone()], ScanCache::default());
        let found = records(&news);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].host, HostKind::Native);
        for nothing in ["asked", "booted", "wine-args", "prefix/meloet-prefix.json"] {
            assert!(!root.join(nothing).exists(), "{nothing}");
        }

        let places = vec![prefix_place.clone(), place.clone()];

        let news = job(&options, places.clone(), ScanCache::default());
        let found = records(&news);
        let kinds: Vec<(&Path, HostKind, &[PluginInfo])> = (found.iter())
            .map(|r| (r.path.as_path(), r.host, &r.plugins[..]))
            .collect();
        let windows = std::slice::from_ref(&windows_plugin);
        let linux_one = std::slice::from_ref(&linux_plugin);
        assert_eq!(
            kinds,
            [
                (in_prefix.as_path(), HostKind::Wine, windows),
                (linux.as_path(), HostKind::Native, linux_one),
                (single.as_path(), HostKind::Wine, windows),
                (windows_only.as_path(), HostKind::Wine, windows),
            ]
        );
        // Wine was asked its version once, and the prefix was made ready first, for 64
        // bits, with its places.
        assert_eq!(
            std::fs::read_to_string(root.join("asked")).unwrap(),
            "asked\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("booted")).unwrap(),
            "win64\n"
        );
        assert!(prefix.join("meloet-prefix.json").is_file());
        assert!(prefix_place.is_dir());
        let mut said: Vec<String> = std::fs::read_to_string(root.join("wine-args"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        said.sort();
        let prefix_text = prefix.to_str().unwrap();
        let z = |path: &Path| path.to_str().unwrap().replace('/', "\\");
        let exe_text = r"Z:\opt\meloet\meloet-plughost.exe";
        assert_eq!(
            said,
            [
                format!(
                    r"{prefix_text}|{exe_text} scan vst3 C:\Program Files\Common Files\VST3\In Prefix.vst3 --wine"
                ),
                format!("{prefix_text}|{exe_text} scan vst3 Z:{} --wine", z(&single)),
                format!(
                    "{prefix_text}|{exe_text} scan vst3 Z:{} --wine",
                    z(&windows_only)
                ),
            ]
        );

        // Without Wine: nothing of Windows is scanned, and its records go.
        options.wine = None;
        let mut known = ScanCache::default();
        for record in found.clone() {
            known.put(record);
        }
        std::fs::remove_file(root.join("wine-args")).unwrap();
        let news = job(&options, places.clone(), known);
        let Some(ScanNews::Counted { total, gone, .. }) = news.first() else {
            panic!("{news:?}");
        };
        assert_eq!(*total, 0, "the bundle for Linux has not changed");
        let mut gone = gone.clone();
        gone.sort();
        assert_eq!(
            gone,
            [in_prefix.clone(), single.clone(), windows_only.clone()]
        );
        assert!(!root.join("wine-args").exists());

        // The same with a Wine older than 11.0.
        std::fs::write(root.join("version"), "wine-10.0 (Staging)\n").unwrap();
        options.wine = Some(wine_options());
        let mut known = ScanCache::default();
        for record in found.clone() {
            known.put(record);
        }
        let news = job(&options, places.clone(), known);
        let Some(ScanNews::Counted { total, gone, .. }) = news.first() else {
            panic!("{news:?}");
        };
        assert_eq!(*total, 0);
        let mut gone = gone.clone();
        gone.sort();
        assert_eq!(
            gone,
            [in_prefix.clone(), single.clone(), windows_only.clone()]
        );
        assert!(!root.join("wine-args").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("asked")).unwrap(),
            "asked\nasked\n"
        );

        // A Windows host that is none of this meloet's leaves the native scan as it was.
        std::fs::write(root.join("version"), "wine-11.0\n").unwrap();
        std::fs::write(root.join("wine-frames"), []).unwrap();
        options.wine = Some(wine_options());
        let news = job(&options, places, ScanCache::default());
        let found = records(&news);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            (found[0].path.as_path(), found[0].host),
            (linux.as_path(), HostKind::Native)
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
