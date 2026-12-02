//! How many threads render the tracks of the playing engine (B-105, user:2026-12-02): the
//! audio thread and `EngineConfig::workers` more. An export's engine gets as many workers,
//! at a normal priority.
//!
//! The setting is only in `settings.json` (`render_threads`): `"auto"` (left out), `"off"`,
//! or a number of threads, the audio thread among them. Auto is the physical cores − 2, at
//! least 1, at most 8. With `dev-hooks`, `MELOET_ENGINE_WORKERS=<n>` gives the number of
//! workers itself, without the limits, for measuring.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most threads a setting can ask for (auto included).
pub const MAX_THREADS: usize = 8;
/// The cores auto leaves for the page, the core thread, PipeWire and the plugin hosts.
const CORES_LEFT: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderThreads {
    #[default]
    Auto,
    /// Only the audio thread.
    Off,
    /// Threads in all, the audio thread among them: `1..=MAX_THREADS`.
    Count(u8),
}

impl RenderThreads {
    /// What the file holds. Anything else (a word a newer meloet wrote, a fraction, a
    /// negative number) gives auto; a number is put into `1..=MAX_THREADS`.
    pub(crate) fn from_disk(value: &serde_json::Value) -> RenderThreads {
        match value {
            serde_json::Value::String(word) => match word.as_str() {
                "off" => RenderThreads::Off,
                _ => RenderThreads::Auto,
            },
            serde_json::Value::Number(n) => match n.as_u64() {
                Some(n) => RenderThreads::Count(n.clamp(1, MAX_THREADS as u64) as u8),
                None => RenderThreads::Auto,
            },
            _ => RenderThreads::Auto,
        }
    }

    /// `None` for auto, which is left out of the file.
    pub(crate) fn to_disk(self) -> Option<serde_json::Value> {
        match self {
            RenderThreads::Auto => None,
            RenderThreads::Off => Some("off".into()),
            RenderThreads::Count(n) => Some(n.into()),
        }
    }
}

/// What the PC has, read once at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cpus {
    /// Physical cores (`None`: not known).
    pub physical: Option<usize>,
    /// The threads this process may run on at once (`available_parallelism`: affinity and
    /// cgroup limits counted).
    pub usable: usize,
}

impl Cpus {
    pub fn of_this_pc() -> Cpus {
        Cpus {
            physical: physical_cores(Path::new("/sys/devices/system/cpu")),
            usable: std::thread::available_parallelism().map_or(1, |n| n.get()),
        }
    }

    /// Physical cores that this process may use. Not known: half the usable threads (as
    /// if each core had two), at least one.
    fn cores(&self) -> usize {
        let usable = self.usable.max(1);
        match self.physical {
            Some(physical) => physical.clamp(1, usable),
            None => usable.div_ceil(2),
        }
    }
}

/// The number of workers for the engine, the audio thread not counted.
pub fn workers(setting: RenderThreads, cpus: Cpus) -> usize {
    let threads = match setting {
        RenderThreads::Auto => cpus.cores().saturating_sub(CORES_LEFT),
        RenderThreads::Off => 1,
        RenderThreads::Count(n) => usize::from(n).min(cpus.usable),
    };
    threads.clamp(1, MAX_THREADS) - 1
}

/// What [`chosen`] said last, for the engines of exports.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

/// The workers an export's engine gets: as many as the playing engine's. 0 until the core
/// has started.
pub fn for_export() -> usize {
    CHOSEN.load(Ordering::Relaxed)
}

/// The workers of the playing engine, with one log line saying why.
pub fn chosen(setting: RenderThreads) -> usize {
    let n = choose(setting);
    CHOSEN.store(n, Ordering::Relaxed);
    n
}

fn choose(setting: RenderThreads) -> usize {
    let cpus = Cpus::of_this_pc();
    #[cfg(feature = "dev-hooks")]
    if let Some(n) = from_env(std::env::var("MELOET_ENGINE_WORKERS").ok().as_deref()) {
        eprintln!("meloet: {n} render workers (MELOET_ENGINE_WORKERS)");
        return n;
    }
    let n = workers(setting, cpus);
    let physical = cpus
        .physical
        .map_or_else(|| "?".to_owned(), |p| p.to_string());
    eprintln!(
        "meloet: {} render threads ({setting:?}; {physical} physical cores, {} usable)",
        n + 1,
        cpus.usable
    );
    n
}

/// `MELOET_ENGINE_WORKERS`: a number of workers. Something else is said on stderr and not
/// used.
#[cfg(feature = "dev-hooks")]
fn from_env(value: Option<&str>) -> Option<usize> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    let n = value.parse::<usize>().ok().filter(|&n| n <= 63);
    if n.is_none() {
        eprintln!("meloet: MELOET_ENGINE_WORKERS={value} is not a number of workers (0 to 63)");
    }
    n
}

/// The (package, die, core) triples of the online CPUs under `cpu` (the sysfs folder).
fn physical_cores(cpu: &Path) -> Option<usize> {
    let read = |path: &Path| -> Option<String> {
        Some(std::fs::read_to_string(path).ok()?.trim().to_owned())
    };
    let mut cores = Vec::new();
    for entry in std::fs::read_dir(cpu).ok()?.flatten() {
        let name = entry.file_name();
        let Some(number) = name.to_str().and_then(|n| n.strip_prefix("cpu")) else {
            continue;
        };
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let dir = entry.path();
        // cpu0 often has no `online`: it cannot be taken off.
        if read(&dir.join("online")).is_some_and(|on| on == "0") {
            continue;
        }
        let topology = dir.join("topology");
        let Some(core) = read(&topology.join("core_id")) else {
            continue;
        };
        let package = read(&topology.join("physical_package_id")).unwrap_or_default();
        let die = read(&topology.join("die_id")).unwrap_or_default();
        let key = (package, die, core);
        if !cores.contains(&key) {
            cores.push(key);
        }
    }
    (!cores.is_empty()).then_some(cores.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cpus(physical: Option<usize>, usable: usize) -> Cpus {
        Cpus { physical, usable }
    }

    #[test]
    fn auto_leaves_two_cores_and_stops_at_eight_threads() {
        let auto = RenderThreads::Auto;
        // This PC: 8 cores, 16 threads: 6 threads, 5 workers.
        assert_eq!(workers(auto, cpus(Some(8), 16)), 5);
        assert_eq!(workers(auto, cpus(Some(4), 8)), 1);
        assert_eq!(workers(auto, cpus(Some(3), 3)), 0);
        assert_eq!(workers(auto, cpus(Some(2), 4)), 0);
        assert_eq!(workers(auto, cpus(Some(1), 1)), 0);
        assert_eq!(workers(auto, cpus(Some(16), 32)), 7);
        assert_eq!(workers(auto, cpus(Some(64), 128)), 7);
    }

    #[test]
    fn auto_counts_only_the_cores_this_process_may_use() {
        // Affinity or a cgroup gives 4 of 16.
        assert_eq!(workers(RenderThreads::Auto, cpus(Some(8), 4)), 1);
        assert_eq!(workers(RenderThreads::Auto, cpus(Some(8), 0)), 0);
    }

    #[test]
    fn auto_without_the_topology_takes_half_the_threads() {
        assert_eq!(workers(RenderThreads::Auto, cpus(None, 16)), 5);
        assert_eq!(workers(RenderThreads::Auto, cpus(None, 5)), 0);
        assert_eq!(workers(RenderThreads::Auto, cpus(None, 1)), 0);
    }

    #[test]
    fn off_and_numbers() {
        let pc = cpus(Some(8), 16);
        assert_eq!(workers(RenderThreads::Off, pc), 0);
        assert_eq!(workers(RenderThreads::Count(1), pc), 0);
        assert_eq!(workers(RenderThreads::Count(4), pc), 3);
        // More than auto is allowed, up to 8 and to what the process may use.
        assert_eq!(workers(RenderThreads::Count(8), pc), 7);
        assert_eq!(workers(RenderThreads::Count(8), cpus(Some(2), 2)), 1);
        assert_eq!(workers(RenderThreads::Count(0), pc), 0);
        assert_eq!(workers(RenderThreads::Count(200), pc), 7);
    }

    #[test]
    fn the_file_value_reads_and_writes() {
        let read = |v: serde_json::Value| RenderThreads::from_disk(&v);
        assert_eq!(read(json!("auto")), RenderThreads::Auto);
        assert_eq!(read(json!("off")), RenderThreads::Off);
        assert_eq!(read(json!(4)), RenderThreads::Count(4));
        assert_eq!(read(json!(0)), RenderThreads::Count(1));
        assert_eq!(read(json!(99)), RenderThreads::Count(8));
        for unknown in [
            json!("many"),
            json!(-2),
            json!(2.5),
            json!(true),
            json!(null),
        ] {
            assert_eq!(read(unknown), RenderThreads::Auto);
        }
        assert_eq!(RenderThreads::Auto.to_disk(), None);
        assert_eq!(RenderThreads::Off.to_disk(), Some(json!("off")));
        assert_eq!(RenderThreads::Count(3).to_disk(), Some(json!(3)));
    }

    #[test]
    fn physical_cores_from_a_made_up_sysfs() {
        let dir = crate::settings::temp_dir("cpus");
        let cpu = |n: usize, package: &str, core: &str, online: Option<&str>| {
            let topology = dir.join(format!("cpu{n}")).join("topology");
            std::fs::create_dir_all(&topology).unwrap();
            std::fs::write(topology.join("physical_package_id"), package).unwrap();
            std::fs::write(topology.join("core_id"), format!("{core}\n")).unwrap();
            if let Some(online) = online {
                std::fs::write(dir.join(format!("cpu{n}")).join("online"), online).unwrap();
            }
        };
        // Two packages of two cores with two threads each; one thread off; one core off.
        cpu(0, "0", "0", None);
        cpu(1, "0", "1", Some("1"));
        cpu(2, "0", "0", Some("1"));
        cpu(3, "0", "1", Some("0"));
        cpu(4, "1", "0", Some("1"));
        cpu(5, "1", "1", Some("0"));
        std::fs::create_dir_all(dir.join("cpufreq")).unwrap();
        std::fs::create_dir_all(dir.join("cpuidle")).unwrap();
        assert_eq!(physical_cores(&dir), Some(3));
        assert_eq!(physical_cores(&dir.join("none")), None);
        assert_eq!(physical_cores(&dir.join("cpufreq")), None);
    }

    #[test]
    fn this_pc_reads() {
        let pc = Cpus::of_this_pc();
        assert!(pc.usable >= 1);
        if let Some(physical) = pc.physical {
            assert!(physical >= 1);
        }
    }

    #[cfg(feature = "dev-hooks")]
    #[test]
    fn the_dev_variable() {
        assert_eq!(from_env(None), None);
        assert_eq!(from_env(Some("")), None);
        assert_eq!(from_env(Some("0")), Some(0));
        assert_eq!(from_env(Some(" 11 ")), Some(11));
        assert_eq!(from_env(Some("63")), Some(63));
        assert_eq!(from_env(Some("64")), None);
        assert_eq!(from_env(Some("auto")), None);
        assert_eq!(from_env(Some("-1")), None);
    }
}
