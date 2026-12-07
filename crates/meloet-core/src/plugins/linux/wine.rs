//! The host processes under Wine (docs/architecture.md 20-17): their start, the end of their
//! wakes' folder and the real-time priority meloet gives their audio threads.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::Path;
use std::process::Command;

use meloet_plugin::ipc::{Geometry, IpcError, Mapping};
use meloet_plugin::launch::{self, Channel, WineLaunch};

use crate::plugins::wine::{Promotion, WineOptions};

fn launch_of(wine: &WineOptions, env: &[(OsString, OsString)]) -> WineLaunch {
    WineLaunch {
        wine: wine.wine.clone(),
        exe: wine.exe.clone(),
        prefix: wine.prefix.clone(),
        env: env.to_vec(),
    }
}

/// The shared memory of a host process under Wine, with its wakes.
pub(crate) fn mapping(geometry: Geometry) -> Result<Mapping, IpcError> {
    Mapping::create_for_wine(geometry)
}

/// `launch::wine_host_command`, with `env` added to the child's environment.
pub(crate) fn host_command(
    wine: &WineOptions,
    env: &[(OsString, OsString)],
    control: &Channel,
    map: &Mapping,
    log: Option<&File>,
    offline: bool,
) -> io::Result<Command> {
    launch::wine_host_command(&launch_of(wine, env), control, map, log, offline)
}

/// `launch::wine_scan_command`.
pub(crate) fn scan_command(
    wine: &WineOptions,
    bundle: &Path,
    skip: &[String],
    out: &Channel,
) -> io::Result<Command> {
    launch::wine_scan_command(&launch_of(wine, &[]), bundle, skip, out, None)
}

/// The host process answered its hello: it has opened its wakes, whose folder goes.
pub(crate) fn greeted(map: &Mapping) {
    map.forget_wine_dir();
}

/// `meloet_plugin::wine::promote_audio_threads`.
pub(crate) fn promote(pid: u32, raised: &mut BTreeSet<i32>) -> Promotion {
    let promoted = meloet_plugin::wine::promote_audio_threads(pid, raised);
    Promotion {
        raised: promoted.raised,
        failed: promoted.failed,
    }
}

/// The wakes' folders that host processes of a meloet that is gone left.
pub(crate) fn sweep_stale() -> io::Result<()> {
    meloet_plugin::wine::sweep_stale()
}
