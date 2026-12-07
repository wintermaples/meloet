//! The real-time priority of the audio threads of a host process under Wine. Wine gives its
//! threads none of its own (a time-critical Windows priority is a nice value), so meloet finds
//! them by the name the child gave them, which Wine passes on to Linux, and raises them from
//! outside.

use std::collections::BTreeSet;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use meloet_os::rt::{self, Ask};

/// What the audio threads of `meloet-plughost` are named (`plughost-audio-<n>`); Linux keeps
/// the first 15 bytes of a thread's name.
const AUDIO_THREAD: &str = "plughost-audio";

/// As the host process asks for itself where it can (`meloet-plughost`'s `rt.rs`): below
/// meloet's own audio thread.
const ASK: Ask = Ask {
    priority: 20,
    reset_on_fork: false,
    guard: false,
};

/// The hard and soft `RLIMIT_RTTIME` the process gets before rtkit is asked, in microseconds:
/// rtkit's own default. The soft one is not lower, so no SIGXCPU comes first: what Wine does
/// with one is not known.
const RTTIME_US: u64 = 200_000;

/// Whether a thread that lost its priority was told of in the log.
static LOST_TOLD: AtomicBool = AtomicBool::new(false);

/// What [`promote_audio_threads`] did.
#[derive(Debug, Default)]
pub struct Promoted {
    /// The threads raised, with the priority each got.
    pub raised: Vec<(i32, u32)>,
    /// The threads that could not be raised, with why.
    pub failed: Vec<(i32, String)>,
    /// The threads raised before that had lost their priority (and were raised again, or
    /// are in `failed`).
    pub lost: Vec<i32>,
}

/// Gives the audio threads of the host process `pid`, which runs under Wine, the real-time
/// priority its own threads cannot ask for. `done` holds the threads raised before; they are
/// not raised again unless they lost their priority. Threads that ended leave `done`.
/// Reads `/proc` and may wait for the system bus: not for the audio thread.
pub fn promote_audio_threads(pid: u32, done: &mut BTreeSet<i32>) -> Promoted {
    let mut promoted = Promoted::default();
    let threads = match audio_threads(pid) {
        Ok(threads) => threads,
        Err(e) => {
            promoted.failed.push((0, format!("/proc/{pid}/task: {e}")));
            return promoted;
        }
    };
    done.retain(|tid| threads.contains(tid));
    for tid in threads {
        if done.contains(&tid) {
            if is_fifo(tid) {
                continue;
            }
            promoted.lost.push(tid);
            if !LOST_TOLD.swap(true, Ordering::Relaxed) {
                eprintln!(
                    "meloet: the audio thread {tid} of the host process {pid} under Wine lost its real-time priority; raising it again"
                );
            }
            done.remove(&tid);
        }
        match raise(pid, tid) {
            Ok(priority) => {
                done.insert(tid);
                promoted.raised.push((tid, priority));
            }
            Err(e) => promoted.failed.push((tid, e.to_string())),
        }
    }
    promoted
}

/// Within the limits of this process (and of `pid`, which started with them), else through
/// rtkit.
fn raise(pid: u32, tid: i32) -> io::Result<u32> {
    match rt::by_limit(tid, ASK) {
        Ok(priority) => Ok(priority),
        Err(limit) => rt::limit_rttime_of(pid, RTTIME_US)
            .and_then(|()| rt::by_rtkit_of(pid, tid, ASK))
            .map_err(|rtkit| io::Error::other(format!("{limit}; {rtkit}"))),
    }
}

fn is_fifo(tid: i32) -> bool {
    // SAFETY: a plain call.
    let policy = unsafe { libc::sched_getscheduler(tid) };
    policy >= 0 && policy & !libc::SCHED_RESET_ON_FORK == libc::SCHED_FIFO
}

/// The threads of `pid` whose name starts with [`AUDIO_THREAD`], by id, in order.
fn audio_threads(pid: u32) -> io::Result<Vec<i32>> {
    let mut threads = Vec::new();
    for entry in std::fs::read_dir(format!("/proc/{pid}/task"))? {
        let entry = entry?;
        let Some(tid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<i32>().ok())
        else {
            continue;
        };
        // A thread that ended between the listing and the read is passed over.
        let Ok(name) = std::fs::read(entry.path().join("comm")) else {
            continue;
        };
        if name.starts_with(AUDIO_THREAD.as_bytes()) {
            threads.push(tid);
        }
    }
    threads.sort_unstable();
    Ok(threads)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    /// A thread of this process named as a host's audio thread, until the sender is dropped.
    fn named(name: &str) -> (i32, mpsc::Sender<()>, std::thread::JoinHandle<()>) {
        let (tid_tx, tid_rx) = mpsc::channel();
        let (end_tx, end_rx) = mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                tid_tx.send(rt::thread_id()).unwrap();
                let _ = end_rx.recv();
            })
            .unwrap();
        (tid_rx.recv().unwrap(), end_tx, thread)
    }

    #[test]
    fn the_audio_threads_are_found_by_their_name() {
        let (audio, end_audio, audio_thread) = named("plughost-audio-9");
        let (other, end_other, other_thread) = named("plughost-main");
        let found = audio_threads(std::process::id()).unwrap();
        drop((end_audio, end_other));
        audio_thread.join().unwrap();
        other_thread.join().unwrap();
        assert!(found.contains(&audio));
        assert!(!found.contains(&other));
        assert!(!found.contains(&rt::thread_id()));
    }

    #[test]
    fn a_process_that_is_gone_raises_nothing() {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        let mut done = BTreeSet::from([pid as i32]);
        let promoted = promote_audio_threads(pid, &mut done);
        assert!(promoted.raised.is_empty());
        assert_eq!(promoted.failed.len(), 1);
        assert_eq!(done.len(), 1);
    }

    /// Needs a real-time priority from this PC's limits or from rtkit.
    #[test]
    #[ignore]
    fn the_audio_threads_are_raised_once_and_again_when_they_lose_it() {
        let (audio, end_audio, audio_thread) = named("plughost-audio-9");
        let pid = std::process::id();
        let mut done = BTreeSet::new();
        let first = promote_audio_threads(pid, &mut done);
        assert!(first.failed.is_empty(), "{:?}", first.failed);
        assert!(first.raised.iter().any(|&(tid, p)| tid == audio && p >= 1));
        assert!(is_fifo(audio));
        assert!(done.contains(&audio));

        let second = promote_audio_threads(pid, &mut done);
        assert!(second.raised.iter().all(|&(tid, _)| tid != audio));

        let normal = libc::sched_param { sched_priority: 0 };
        // SAFETY: a plain call; `normal` lives through it.
        assert_eq!(
            unsafe { libc::sched_setscheduler(audio, libc::SCHED_OTHER, &normal) },
            0
        );
        let third = promote_audio_threads(pid, &mut done);
        assert_eq!(third.lost, [audio]);
        assert!(third.raised.iter().any(|&(tid, _)| tid == audio));
        assert!(is_fifo(audio));

        drop(end_audio);
        audio_thread.join().unwrap();
        promote_audio_threads(pid, &mut done);
        assert!(!done.contains(&audio));
    }
}
