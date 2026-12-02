//! Other processes.

/// True only when the OS says that no process has the id `pid` now: what a gone meloet left
/// may then be taken away. False while it runs, and where the OS cannot say.
pub fn is_gone(pid: u32) -> bool {
    crate::imp::process::is_gone(pid)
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
