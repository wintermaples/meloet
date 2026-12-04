//! Helpers that the tests of several meloet crates share. Only ever a dev-dependency.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

mod table;

pub use table::write_table;

const TEMP_PREFIX: &str = "meloet-test-";

/// An empty folder of its own under the system's temporary folder, removed when the calling
/// thread ends (each test has a thread of its own), passed or failed.
pub fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    static SWEPT: Once = Once::new();
    SWEPT.call_once(sweep_temp_dirs);
    let dir = std::env::temp_dir().join(format!(
        "{TEMP_PREFIX}{}-{label}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create a temporary directory");
    TEMP_DIRS.with(|made| made.0.borrow_mut().push(dir.clone()));
    dir
}

struct TempDirs(RefCell<Vec<PathBuf>>);

impl Drop for TempDirs {
    fn drop(&mut self) {
        for dir in self.0.get_mut().drain(..) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

thread_local! {
    static TEMP_DIRS: TempDirs = const { TempDirs(RefCell::new(Vec::new())) };
}

/// What a test process that was killed left: the folders of processes that are gone.
fn sweep_temp_dirs() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let pid = (name.to_str())
            .and_then(|name| name.strip_prefix(TEMP_PREFIX))
            .and_then(|rest| rest.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok());
        if let Some(pid) = pid
            && meloet_os::process::is_gone(pid)
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// `unix` (a path from `/`) as an absolute path of this OS: on Windows on the drive `C:`.
pub fn absolute(unix: &str) -> PathBuf {
    match cfg!(windows) {
        true => PathBuf::from(format!("C:{unix}")),
        false => PathBuf::from(unix),
    }
}

/// Asks `done` every 5 ms until it says yes; panics naming `what` once `limit` has passed.
pub fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Writes a wav file of `frames` frames: 16 or 24 bit whole numbers, or 32 bit floats;
/// `sample(frame, channel)` gives each sample in -1..=1.
pub fn write_wav(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits: u16,
    frames: usize,
    sample: impl Fn(usize, usize) -> f32,
) {
    let bytes = usize::from(bits / 8);
    let data = frames * usize::from(channels) * bytes;
    let block = channels * bits / 8;
    let mut out = Vec::with_capacity(44 + data);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&(if bits == 32 { 3u16 } else { 1 }).to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * u32::from(block)).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data as u32).to_le_bytes());
    for i in 0..frames {
        for c in 0..usize::from(channels) {
            let s = sample(i, c);
            match bits {
                16 => out.extend_from_slice(&((s * 32_767.0).round() as i16).to_le_bytes()),
                24 => out.extend_from_slice(&((s * 8_388_607.0).round() as i32).to_le_bytes()[..3]),
                _ => out.extend_from_slice(&s.to_le_bytes()),
            }
        }
    }
    std::fs::write(path, out).unwrap();
}
