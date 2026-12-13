//! Startup commands (docs/architecture.md 20-18): the programs the person registered, which
//! meloet starts as children of its own and stops when it ends. The rules are
//! `state/startup.rs`; this runs what they ask for.
//!
//! One thread, `meloet-startup`, started with the first command and alive until meloet ends,
//! starts every command with `meloet_plugin::launch::spawn`, each in a process group of its
//! own and on Linux with a death signal, which the kernel sends when the thread that started
//! it ends. A thread for each command waits for it to end ([`meloet_os::process::wait_ended`])
//! and leaves it not waited for, so that its process group keeps its id while processes the
//! command left behind may still be in it; the group is stopped with the command, and the
//! command is waited for only then.
//!
//! Stopping (a command taken away, meloet ending): SIGTERM to the groups, at most
//! [`STOP_WAIT`] for the commands to end, then SIGKILL to the groups.
//!
//! A Windows command runs under the Wine of the plugin hosts, in its prefix, made ready first
//! ([`WineOptions::prepare`], on a thread of its own: it may take tens of seconds).

#[cfg_attr(windows, allow(dead_code))]
pub(crate) mod winline;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use meloet_os::process::Ended;
use meloet_plugin::launch;

use crate::plugins::WineOptions;

/// Whether this OS runs startup commands.
pub const SUPPORTED: bool = os::SUPPORTED;

/// How long the commands have to end after SIGTERM before SIGKILL.
pub const STOP_WAIT: Duration = Duration::from_secs(1);
/// After SIGKILL, how long a command is waited for before it is left as it is.
const KILL_WAIT: Duration = Duration::from_millis(100);
/// The longest reason of [`StartupNews::Failed`], in characters.
const REASON_MAX: usize = 200;
/// The folder of the commands' output, in meloet's state folder.
const LOG_DIR: &str = "startup-commands";

/// What happened to a command the rules asked for, under the number of that start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupNews {
    /// It could not be started: `reason` as the OS, the shell or Wine said it.
    Failed { id: u32, run: u32, reason: String },
    /// It ended by itself; `code` is `None` when a signal ended it.
    Ended {
        id: u32,
        run: u32,
        code: Option<i32>,
    },
}

/// What the runner works with.
#[derive(Debug, Clone, Default)]
pub struct StartupOptions {
    /// Where each command's output goes (`<dir>/startup-commands/<id>.log`, written anew at
    /// each start of the command). `None`: nowhere.
    pub state_dir: Option<PathBuf>,
    /// The Wine of the plugin hosts; without it a Windows command is not run.
    pub wine: Option<WineOptions>,
}

type News = Arc<dyn Fn(StartupNews) + Send + Sync>;

/// Runs the startup commands. Dropping it stops every command and waits for that.
pub struct Startup {
    options: StartupOptions,
    news: News,
    thread: Option<(Sender<Job>, JoinHandle<()>)>,
}

enum Job {
    Start {
        id: u32,
        run: u32,
        line: String,
        wine: bool,
    },
    /// The prefix was made ready, or not, for the Windows command of that start.
    Prepared {
        id: u32,
        run: u32,
        line: String,
        ready: Result<(), String>,
    },
    Ended {
        id: u32,
        run: u32,
        ended: io::Result<Ended>,
    },
    Stop {
        id: u32,
    },
    End,
}

impl Startup {
    /// `news` is called on the runner's thread.
    pub fn new(
        options: StartupOptions,
        news: impl Fn(StartupNews) + Send + Sync + 'static,
    ) -> Self {
        Startup {
            options,
            news: Arc::new(news),
            thread: None,
        }
    }

    /// Starts the command `line` (with `wine`, a Windows command line); `run` numbers this
    /// start among the starts of `id`.
    pub fn start(&mut self, id: u32, run: u32, line: String, wine: bool) {
        self.send(Job::Start {
            id,
            run,
            line,
            wine,
        });
    }

    /// Stops the command `id` and what it left in its process group, as meloet's end does.
    pub fn stop(&mut self, id: u32) {
        if self.thread.is_some() {
            self.send(Job::Stop { id });
        }
    }

    fn send(&mut self, job: Job) {
        if self.thread.is_none() {
            let (tx, rx) = mpsc::channel();
            let mut runner = Runner {
                options: self.options.clone(),
                news: self.news.clone(),
                tx: tx.clone(),
                runs: HashMap::new(),
                preparing: HashSet::new(),
                later: VecDeque::new(),
            };
            let spawned = std::thread::Builder::new()
                .name("meloet-startup".into())
                .spawn(move || runner.serve(&rx));
            match spawned {
                Ok(thread) => self.thread = Some((tx, thread)),
                Err(e) => {
                    eprintln!("meloet: no thread for the startup commands: {e}");
                    if let Job::Start { id, run, .. } = job {
                        (self.news)(StartupNews::Failed {
                            id,
                            run,
                            reason: e.to_string(),
                        });
                    }
                    return;
                }
            }
        }
        if let Some((tx, _)) = &self.thread {
            let _ = tx.send(job);
        }
    }
}

impl Drop for Startup {
    fn drop(&mut self) {
        if let Some((tx, thread)) = self.thread.take() {
            let _ = tx.send(Job::End);
            let _ = thread.join();
        }
    }
}

/// One start of a command.
struct Run {
    id: u32,
    run: u32,
    wine: bool,
    child: Child,
    /// Its thread said that it ended; it is not waited for yet.
    ended: bool,
}

struct Runner {
    options: StartupOptions,
    news: News,
    /// For the threads that wait for the commands and make the prefix ready.
    tx: Sender<Job>,
    /// Every start of each command not stopped yet, the ones that ended among them.
    runs: HashMap<u32, Vec<Run>>,
    /// The starts of Windows commands that wait for the prefix.
    preparing: HashSet<(u32, u32)>,
    /// What came while commands were being stopped.
    later: VecDeque<Job>,
}

impl Runner {
    fn serve(&mut self, rx: &Receiver<Job>) {
        loop {
            let job = match self.later.pop_front() {
                Some(job) => job,
                None => match rx.recv() {
                    Ok(job) => job,
                    Err(_) => Job::End,
                },
            };
            match job {
                Job::Start {
                    id,
                    run,
                    line,
                    wine: false,
                } => self.spawn(id, run, &line, false),
                Job::Start {
                    id,
                    run,
                    line,
                    wine: true,
                } => self.prepare(id, run, line),
                Job::Prepared {
                    id,
                    run,
                    line,
                    ready,
                } => {
                    if self.preparing.remove(&(id, run)) {
                        match ready {
                            Ok(()) => self.spawn(id, run, &line, true),
                            Err(reason) => self.failed(id, run, reason),
                        }
                    }
                }
                Job::Ended { id, run, ended } => self.ended(id, run, ended),
                Job::Stop { id } => {
                    self.preparing.retain(|(of, _)| *of != id);
                    let runs = self.runs.remove(&id).unwrap_or_default();
                    self.stop(runs, rx);
                }
                Job::End => {
                    self.preparing.clear();
                    let runs = std::mem::take(&mut self.runs).into_values().flatten();
                    self.stop(runs.collect(), rx);
                    return;
                }
            }
        }
    }

    fn failed(&self, id: u32, run: u32, reason: String) {
        (self.news)(StartupNews::Failed { id, run, reason });
    }

    /// Makes the prefix ready on a thread of its own, then starts the command.
    fn prepare(&mut self, id: u32, run: u32, line: String) {
        let Some(wine) = self.options.wine.clone() else {
            self.failed(id, run, "no Wine".into());
            return;
        };
        self.preparing.insert((id, run));
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new()
            .name("meloet-startup-wine".into())
            .spawn(move || {
                let ready = wine.prepare();
                let _ = tx.send(Job::Prepared {
                    id,
                    run,
                    line,
                    ready,
                });
            });
        if let Err(e) = spawned {
            self.preparing.remove(&(id, run));
            self.failed(id, run, e.to_string());
        }
    }

    fn spawn(&mut self, id: u32, run: u32, line: &str, wine: bool) {
        let under = match (wine, &self.options.wine) {
            (false, _) => None,
            (true, Some(options)) => Some(options),
            (true, None) => {
                self.failed(id, run, "no Wine".into());
                return;
            }
        };
        let spawned = os::command(line, under).and_then(|mut command| {
            let (out, err) = self.output_of(id)?;
            command.stdin(Stdio::null()).stdout(out).stderr(err);
            launch::spawn(&mut command)
        });
        let child = match spawned {
            Ok(child) => child,
            Err(e) => {
                self.failed(id, run, short(&e.to_string()));
                return;
            }
        };
        let pid = child.id();
        let tx = self.tx.clone();
        let waits = std::thread::Builder::new()
            .name("meloet-startup-wait".into())
            .spawn(move || {
                let ended = meloet_os::process::wait_ended(pid);
                let _ = tx.send(Job::Ended { id, run, ended });
            });
        if let Err(e) = waits {
            eprintln!("meloet: no thread to wait for a startup command: {e}");
        }
        self.runs.entry(id).or_default().push(Run {
            id,
            run,
            wine,
            child,
            ended: false,
        });
    }

    /// The command's standard output and error: its log, written anew, else nothing.
    fn output_of(&self, id: u32) -> io::Result<(Stdio, Stdio)> {
        let Some(path) = self.log_of(id) else {
            return Ok((Stdio::null(), Stdio::null()));
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = File::create(&path)?;
        Ok((Stdio::from(file.try_clone()?), Stdio::from(file)))
    }

    fn log_of(&self, id: u32) -> Option<PathBuf> {
        let dir = self.options.state_dir.as_deref()?;
        Some(dir.join(LOG_DIR).join(format!("{id}.log")))
    }

    fn ended(&mut self, id: u32, run: u32, ended: io::Result<Ended>) {
        let Some(found) =
            (self.runs.get_mut(&id)).and_then(|runs| runs.iter_mut().find(|r| r.run == run))
        else {
            return;
        };
        found.ended = true;
        let wine = found.wine;
        let code = match ended {
            Ok(Ended::Code(code)) => Some(code),
            Ok(Ended::Signal) => None,
            Err(e) => {
                eprintln!("meloet: a startup command could not be waited for: {e}");
                None
            }
        };
        let news = match code {
            Some(code) if not_started(code, wine) => StartupNews::Failed {
                id,
                run,
                reason: self
                    .log_of(id)
                    .and_then(|log| last_line(&log))
                    .unwrap_or_else(|| format!("exit code {code}")),
            },
            _ => StartupNews::Ended { id, run, code },
        };
        (self.news)(news);
    }

    /// SIGTERM to the groups of `runs`, at most [`STOP_WAIT`] for them to end, SIGKILL to
    /// the groups, and every command that ended is waited for. What comes meanwhile is done
    /// afterwards.
    fn stop(&mut self, mut runs: Vec<Run>, rx: &Receiver<Job>) {
        if runs.is_empty() {
            return;
        }
        for run in &runs {
            let _ = meloet_os::process::signal_group(run.child.id(), false);
        }
        self.wait_for(&mut runs, rx, STOP_WAIT);
        for run in &runs {
            let _ = meloet_os::process::signal_group(run.child.id(), true);
        }
        self.wait_for(&mut runs, rx, KILL_WAIT);
        for mut run in runs {
            if run.ended {
                let _ = run.child.wait();
            } else {
                eprintln!(
                    "meloet: startup command {} did not end after SIGKILL",
                    run.id
                );
            }
        }
    }

    /// Until every one of `runs` ended, at most `wait`.
    fn wait_for(&mut self, runs: &mut [Run], rx: &Receiver<Job>, wait: Duration) {
        let until = Instant::now() + wait;
        while runs.iter().any(|r| !r.ended) {
            let left = until.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok(Job::Ended { id, run, ended }) => {
                    match runs.iter_mut().find(|r| r.id == id && r.run == run) {
                        Some(found) => found.ended = true,
                        None => self.ended(id, run, ended),
                    }
                }
                Ok(job) => self.later.push_back(job),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// Whether an exit with `code` means the program was never run: the shell's "not found" and
/// "cannot run" (127, 126; `setpriv` ends so too when it cannot run the program), and under
/// Wine also Wine's "failed to open" (53).
fn not_started(code: i32, wine: bool) -> bool {
    matches!(code, 126 | 127) || (wine && code == 53)
}

/// The last line of `path` with anything in it, short.
fn last_line(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let line = text.lines().rev().map(str::trim).find(|l| !l.is_empty())?;
    Some(short(line))
}

fn short(text: &str) -> String {
    text.chars().take(REASON_MAX).collect()
}

#[cfg(test)]
mod tests;
