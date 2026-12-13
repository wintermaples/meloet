//! Startup commands on Linux: `sh -c` with the line, or the Wine of the plugin hosts with the
//! arguments of the Windows command line, each in a process group of its own, behind
//! `setpriv --pdeathsig KILL` when there is one: the kernel ends the command when the thread
//! that started it ends, also when meloet is killed.

use std::ffi::OsString;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use super::winline::windows_args;
use crate::plugins::WineOptions;

pub(super) const SUPPORTED: bool = true;

pub(super) fn command(line: &str, wine: Option<&WineOptions>) -> io::Result<Command> {
    let mut argv: Vec<OsString> = Vec::new();
    if let Some(setpriv) = setpriv() {
        argv.extend([
            setpriv.into(),
            "--pdeathsig".into(),
            "KILL".into(),
            "--".into(),
        ]);
    }
    match wine {
        Some(wine) => {
            let args = windows_args(line);
            if args.is_empty() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            argv.push(wine.wine.clone().into_os_string());
            argv.extend(args.into_iter().map(OsString::from));
        }
        None => argv.extend(["/bin/sh".into(), "-c".into(), line.into()]),
    }
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]).process_group(0);
    if let Some(wine) = wine {
        for (name, value) in wine.env() {
            command.env(name, value);
        }
    }
    Ok(command)
}

/// `setpriv` of util-linux, looked for on `PATH` once.
fn setpriv() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let found = std::env::var_os("PATH").and_then(|path| {
                std::env::split_paths(&path)
                    .map(|dir| dir.join("setpriv"))
                    .find(|file| file.is_file())
            });
            if found.is_none() {
                eprintln!(
                    "meloet: no setpriv; a startup command is not ended with meloet when meloet is killed"
                );
            }
            found
        })
        .as_ref()
}
