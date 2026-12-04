//! The plugin host process: runs VST3 and LV2 plugins outside meloet, so that a plugin that
//! crashes or hangs takes only this process with it (docs/architecture.md 20-1).
//!
//! The command line is in `meloet_plugin::launch`. Nothing is read from standard input and
//! nothing meant for meloet is written to standard output or standard error.
//!
//! What the operating system does is in `linux/` or `windows/`; only the one of the OS being
//! built is compiled. On Windows the process starts, takes what it is handed and answers on
//! the control channel; its plugin formats and windows are not written yet.

// The stubs of `windows/` make none of the windows, events and plugins the rest acts on.
#![cfg_attr(windows, allow(dead_code))]

mod control;
mod formats;
mod rt;
mod rtcheck;
mod scan;
mod window;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

use std::path::Path;

use meloet_plugin::PluginFormat;
use meloet_plugin::launch::{self, Channel};

fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(String::as_str)
}

/// Every value of an option that may be given more than once.
fn values(args: &[String], name: &str) -> Vec<String> {
    args.windows(2)
        .filter(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let log = args.iter().any(|a| a == "--log");
    let handed = launch::take_stdio(log);
    #[cfg(any(test, feature = "dev-hooks"))]
    if log {
        os::crashlog::install();
    }
    launch::die_with_parent(value(&args, "--parent").and_then(|pid| pid.parse().ok()));
    #[cfg(any(test, feature = "dev-hooks"))]
    if std::env::var_os("MELOET_PLUGHOST_NO_DUMP").is_some_and(|v| !v.is_empty()) {
        // For tests that crash this process on purpose: no core file, no crash report.
        os::process::no_dump();
    }

    let code = match args.get(1).map(String::as_str) {
        Some("host") => match (handed.input, handed.output) {
            (Some(control), Some(memory)) if launch::is_socket(&control) => {
                let offline = args.iter().any(|a| a == launch::OFFLINE);
                if offline {
                    launch::low_priority();
                }
                control::run(Channel::from(control), memory, offline)
            }
            _ => 2,
        },
        Some("scan") => {
            let format = args.get(2).and_then(|f| PluginFormat::from_prefix(f));
            match (format, args.get(3), handed.output) {
                (Some(format), Some(bundle), Some(out)) => {
                    launch::low_priority();
                    scan::run(format, Path::new(bundle), &values(&args, "--skip"), out)
                }
                _ => 2,
            }
        }
        _ => 2,
    };
    // Not `exit`: that would run what the plugins' libraries registered for the end of the
    // process, which is where a plugin crashes or hangs once more. Everything of meloet's is
    // written by now; the plugins that were unloaded were ended the way their format says.
    os::process::end(code)
}
