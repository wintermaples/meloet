use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, STILL_ACTIVE,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

/// Gone: no process has the id (Windows refuses the id itself), or the one that has it has
/// ended. An ended process keeps its id while someone holds a handle to it (as its parent
/// does), so the id is not another process's yet. A process this user may not look at (of
/// another user, or protected) is not gone; nor is one that ended with the code 259, which
/// reads as still running.
pub(crate) fn is_gone(pid: u32) -> bool {
    // SAFETY: a plain call; the handle it gives is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        // SAFETY: a plain call, right after the one that failed.
        return unsafe { GetLastError() } == ERROR_INVALID_PARAMETER;
    }
    let mut code = 0u32;
    // SAFETY: `process` is a live handle with the right to ask, and `code` is writable.
    let read = unsafe { GetExitCodeProcess(process, &mut code) } != 0;
    // SAFETY: the handle opened above, closed once.
    unsafe { CloseHandle(process) };
    read && code != STILL_ACTIVE as u32
}

/// `AllowSetForegroundWindow`. Never `ASFW_ANY` (every process), which is `u32::MAX`.
pub(crate) fn let_to_front(pid: u32) -> std::io::Result<()> {
    if pid == u32::MAX {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    // SAFETY: a plain call; it only changes what Windows lets `pid` do.
    match unsafe { AllowSetForegroundWindow(pid) } {
        0 => Err(std::io::Error::last_os_error()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_not_gone_and_an_ended_one_is() {
        assert!(!is_gone(std::process::id()));
        let mut child = (std::process::Command::new("cmd"))
            .args(["/c", "exit 0"])
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        // Ended, with its handle still held by `child`.
        assert!(is_gone(pid));
        drop(child);
        assert!(is_gone(pid));
    }

    #[test]
    fn a_running_child_is_not_gone() {
        let mut child = (std::process::Command::new("cmd"))
            .args(["/c", "ping -n 30 127.0.0.1 >nul"])
            .spawn()
            .unwrap();
        assert!(!is_gone(child.id()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(is_gone(child.id()));
    }

    #[test]
    fn every_process_at_once_is_never_let_to_the_front() {
        let refused = let_to_front(u32::MAX).unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput);
    }

    #[test]
    fn an_id_no_process_has_is_gone_and_the_system_is_not() {
        assert!(is_gone(u32::MAX));
        // The System process, which this user may not be allowed to look at.
        assert!(!is_gone(4));
    }
}

pub(crate) fn signal_group(_: u32, _: bool) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub(crate) fn wait_ended(_: u32) -> std::io::Result<crate::process::Ended> {
    Err(std::io::ErrorKind::Unsupported.into())
}
