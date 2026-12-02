//! What the tests of this crate and of the crates using it build on. Tests only.

use std::path::PathBuf;

use meloet_model::BuiltinInstrument;

/// A pack in a new temporary folder: every instrument named gets one short tone, looped,
/// for every key.
pub fn tiny_pack(label: &str, instruments: &[BuiltinInstrument]) -> PathBuf {
    let dir = temp_dir(label);
    let mut listed = Vec::new();
    for instrument in instruments {
        let name = instrument.name();
        std::fs::create_dir_all(dir.join(name)).unwrap();
        std::fs::write(dir.join(name).join("tone.wav"), tone_wav()).unwrap();
        std::fs::write(
            dir.join(name).join("instrument.json"),
            format!(
                "{{\"format\": \"meloet-instrument\", \"version\": 1, \"kind\": \"{name}\",\n \
                 \"regions\": [{{\"sample\": \"tone.wav\", \"keyLo\": 0, \"keyHi\": 127, \
                 \"root\": 69, \"loopStart\": 1000, \"loopEnd\": 4000}}]}}\n"
            ),
        )
        .unwrap();
        listed.push(format!("\"{name}\": \"{name}/instrument.json\""));
    }
    std::fs::write(
        dir.join("pack.json"),
        format!(
            "{{\"format\": \"meloet-sounds\", \"version\": 1, \"pack\": \"test\",\n \
             \"instruments\": {{{}}}}}\n",
            listed.join(", ")
        ),
    )
    .unwrap();
    dir
}

/// 0.1 s of 440 Hz, mono, 16 bit, 48 kHz.
fn tone_wav() -> Vec<u8> {
    let frames = 4800u32;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + frames * 2).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(48_000u32.to_le_bytes());
    bytes.extend(96_000u32.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((frames * 2).to_le_bytes());
    for i in 0..frames {
        let phase = std::f64::consts::TAU * 440.0 * f64::from(i) / 48_000.0;
        bytes.extend(((phase.sin() * 0.4 * 32767.0) as i16).to_le_bytes());
    }
    bytes
}

const TEMP_PREFIX: &str = "meloet-soundfiles-test-";

/// An empty folder under the system's temporary folder. It is removed when the test's thread
/// ends (each test has a thread of its own), passed or failed.
pub(crate) fn temp_dir(label: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    static SWEPT: std::sync::Once = std::sync::Once::new();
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

struct TempDirs(std::cell::RefCell<Vec<PathBuf>>);

impl Drop for TempDirs {
    fn drop(&mut self) {
        for dir in self.0.get_mut().drain(..) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

thread_local! {
    static TEMP_DIRS: TempDirs = const { TempDirs(std::cell::RefCell::new(Vec::new())) };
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
