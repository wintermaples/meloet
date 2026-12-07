//! The plugin host process: runs VST3 and LV2 plugins outside meloet, so that a plugin that
//! crashes or hangs takes only this process with it (docs/architecture.md 20-1).
//!
//! The command line is in `meloet_plugin::launch`. Nothing is read from standard input and
//! nothing meant for meloet is written to standard output or standard error.
//!
//! The Windows program also runs under Wine, started by meloet on Linux (`--wine`,
//! `meloet_plugin::wine`): the same program, with its control channel, shared memory and
//! wakes made the Wine way.
//!
//! What the operating system does is in `linux/` or `windows/`; only the one of the OS being
//! built is compiled. On Windows only VST3 is read (LV2 answers that it is not supported).

mod control;
mod dragout;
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

use std::ffi::OsString;
use std::path::Path;

use meloet_plugin::PluginFormat;
use meloet_plugin::launch::{self, Channel};

fn value<'a>(args: &'a [OsString], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1)?.to_str()
}

/// Every value of an option that may be given more than once.
fn values(args: &[OsString], name: &str) -> Vec<String> {
    args.windows(2)
        .filter(|pair| pair[0] == name)
        .filter_map(|pair| pair[1].to_str().map(str::to_owned))
        .collect()
}

/// Whether this process runs under Wine; the log says which Wine. Only the Windows program
/// does.
fn under_wine() -> bool {
    #[cfg(windows)]
    if meloet_plugin::wine::is_wine() {
        let version = meloet_plugin::wine::wine_version();
        eprintln!(
            "meloet-plughost: under Wine {}",
            version.as_deref().unwrap_or("of an unknown version")
        );
        return true;
    }
    eprintln!(
        "meloet-plughost: {} without Wine under this process",
        launch::WINE
    );
    false
}

/// `host` under Wine: the control socket as standard input, the shared memory and the wakes
/// by their Windows paths.
#[cfg(windows)]
fn host_under_wine(args: &[OsString], control: Option<launch::Handle>) -> i32 {
    let (Some(control), Some(memory), Some(wakes)) = (
        control,
        value(args, launch::WINE_MEMORY),
        value(args, launch::WINE_WAKES),
    ) else {
        eprintln!(
            "meloet-plughost: host {} needs its control socket, {} and {}",
            launch::WINE,
            launch::WINE_MEMORY,
            launch::WINE_WAKES
        );
        return 2;
    };
    if !launch::is_wine_socket(&control) {
        return 2;
    }
    let offline = args.iter().any(|a| a == launch::OFFLINE);
    if offline {
        launch::low_priority();
    }
    let map = match meloet_plugin::ipc::Mapping::attach_wine(memory, wakes) {
        Ok(map) => map,
        Err(e) => {
            eprintln!("meloet-plughost: {e}");
            return 2;
        }
    };
    if !offline {
        os::dragout::install();
    }
    control::run_with(Channel::from_wine(control), map, offline)
}

fn main() {
    // A bundle's path is the OS's, whatever its bytes: nothing here may stop on it before the
    // scan's hello.
    let args: Vec<OsString> = std::env::args_os().collect();
    let log = args.iter().any(|a| a == "--log");
    let wine = args.iter().any(|a| a == launch::WINE);
    let handed = launch::take_stdio(log);
    if wine && !under_wine() {
        os::process::end(2);
    }
    os::process::begin();
    #[cfg(any(test, feature = "dev-hooks"))]
    if log {
        os::crashlog::install();
    }
    if !wine {
        launch::die_with_parent(value(&args, "--parent").and_then(|pid| pid.parse().ok()));
    }
    #[cfg(any(test, feature = "dev-hooks"))]
    if std::env::var_os("MELOET_PLUGHOST_NO_DUMP").is_some_and(|v| !v.is_empty()) {
        // For tests that crash this process on purpose: no core file, no crash report.
        os::process::no_dump();
    }

    let code = match args.get(1).and_then(|a| a.to_str()) {
        #[cfg(windows)]
        Some("host") if wine => host_under_wine(&args, handed.input),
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
            let format = args
                .get(2)
                .and_then(|f| PluginFormat::from_prefix(f.to_str()?));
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
