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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_not_gone_and_an_ended_one_is() {
        assert!(!is_gone(std::process::id()));
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(is_gone(pid));
    }
}
