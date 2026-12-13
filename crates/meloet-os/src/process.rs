//! Other processes.

/// True only when the OS says that no process has the id `pid` now: what a gone meloet left
/// may then be taken away. False while it runs, and where the OS cannot say.
pub fn is_gone(pid: u32) -> bool {
    crate::imp::process::is_gone(pid)
}

/// Lets the process `pid` bring a window of its own to the front, for a window it shows
/// because the person asked for it in a window of this process. Windows gives this only to a
/// process that may take the front itself (the one in front), and takes it back at the
/// person's next key or click that is not for `pid`, or when another process is let instead.
/// An error when Windows refuses. On Linux it does nothing and answers `Ok`: the desktop
/// decides whom a window that asks for the front gets it.
pub fn let_to_front(pid: u32) -> std::io::Result<()> {
    crate::imp::process::let_to_front(pid)
}

/// How a child process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// It ended by itself with this exit code.
    Code(i32),
    /// A signal ended it.
    Signal,
}

/// Sends every process of the process group `group` the signal that asks it to end (SIGTERM),
/// or with `kill` the one that ends it at once (SIGKILL). An error when the group has no
/// process. On Windows: not supported.
pub fn signal_group(group: u32, kill: bool) -> std::io::Result<()> {
    crate::imp::process::signal_group(group, kill)
}

/// Waits until the child `pid` of this process has ended, and leaves it as it is, not yet
/// waited for: its id stays taken, also as the id of its process group, until a wait of the
/// usual kind (`std::process::Child::wait`). On Windows: not supported.
pub fn wait_ended(pid: u32) -> std::io::Result<Ended> {
    crate::imp::process::wait_ended(pid)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::os::unix::process::CommandExt;
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn this_process_is_not_gone_and_an_ended_one_is() {
        assert!(!is_gone(std::process::id()));
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(is_gone(pid));
    }

    #[test]
    fn an_ended_child_stays_until_it_is_waited_for_and_its_group_can_be_signalled() {
        let mut child = std::process::Command::new("sh")
            .args(["-c", "sleep 30 & exit 3"])
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id();
        assert_eq!(wait_ended(pid).unwrap(), Ended::Code(3));
        // Not waited for yet: the id is still this child's, and its group still has the sleep.
        assert!(!is_gone(pid));
        assert_eq!(wait_ended(pid).unwrap(), Ended::Code(3));
        signal_group(pid, false).unwrap();
        let began = Instant::now();
        // The group holds only the child that ended once the sleep is gone; a signal to it
        // still finds that one.
        while group_has_more_than(pid) && began.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!group_has_more_than(pid), "the sleep is still there");
        assert_eq!(child.wait().unwrap().code(), Some(3));
        assert!(is_gone(pid));
        assert!(signal_group(pid, true).is_err());

        let mut killed = std::process::Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        signal_group(killed.id(), true).unwrap();
        assert_eq!(wait_ended(killed.id()).unwrap(), Ended::Signal);
        killed.wait().unwrap();
    }

    /// Whether a process other than `group`'s leader is in the group.
    fn group_has_more_than(group: u32) -> bool {
        std::fs::read_dir("/proc").unwrap().flatten().any(|entry| {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                return false;
            };
            let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
            // pid (comm) state ppid pgrp ...
            let after = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
            let pgrp = after.split_whitespace().nth(2);
            pid != group && pgrp == Some(&group.to_string())
        })
    }
}
