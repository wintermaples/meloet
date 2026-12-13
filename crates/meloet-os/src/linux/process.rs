use std::io;
use std::path::Path;

use rustix::process::{Pid, Signal, WaitId, WaitIdOptions};

use crate::process::Ended;

pub(crate) fn is_gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

pub(crate) fn let_to_front(_: u32) -> std::io::Result<()> {
    Ok(())
}

fn pid_of(pid: u32) -> io::Result<Pid> {
    i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or_else(|| io::ErrorKind::InvalidInput.into())
}

pub(crate) fn signal_group(group: u32, kill: bool) -> io::Result<()> {
    let signal = if kill { Signal::KILL } else { Signal::TERM };
    rustix::process::kill_process_group(pid_of(group)?, signal)?;
    Ok(())
}

pub(crate) fn wait_ended(pid: u32) -> io::Result<Ended> {
    let id = WaitId::Pid(pid_of(pid)?);
    loop {
        match rustix::process::waitid(id.clone(), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT) {
            Ok(Some(status)) => {
                return Ok(status.exit_status().map_or(Ended::Signal, Ended::Code));
            }
            Ok(None) => continue,
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
        }
    }
}
