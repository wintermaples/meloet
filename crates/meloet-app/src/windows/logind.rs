//! Before the session ends (the PC powers off or restarts, the person signs out, or an installer
//! closes meloet through the Restart Manager), Windows asks each window with
//! `WM_QUERYENDSESSION`, and waits 5 s for an answer before it shows the screen of the programs
//! that hold the ending up. meloet answers once the recovery file is written (at most
//! `ENDING_WAIT`): the time inside the answer is what logind's delay lock is on Linux. The
//! answer is always yes: a program that says no holds the ending up until the person chooses.
//!
//! `WM_ENDSESSION` then says whether the session ends. When it does, the file is written again
//! if something changed since (nothing is written twice), and tao's own hidden window ends the
//! process on the same message (`RunEvent::Exit` first); which of the two windows hears it
//! first is Windows' choice. When the ending is called off meloet goes on, as on Linux: a
//! recording stopped for the file stays stopped.
//!
//! Sleep and hibernation are not heard, as on Linux.

use std::panic::AssertUnwindSafe;
use std::sync::Weak;

use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_ENDSESSION, WM_NCDESTROY, WM_QUERYENDSESSION,
};

use crate::core_handle::CoreHandle;

/// Tells this subclass of the window from wry's and Tauri's.
const SUBCLASS: usize = 0x6d65_6c6f;

/// Hears the main window's messages. On the main thread (the setup hook): a window is
/// subclassed from the thread that made it.
pub fn watch(window: &WebviewWindow, core: Weak<dyn CoreHandle>) {
    let hwnd = match window.hwnd() {
        Ok(hwnd) => hwnd.0,
        Err(e) => {
            eprintln!("meloet: no window to hear the session's end on: {e}");
            return;
        }
    };
    let core = Box::into_raw(Box::new(core));
    // SAFETY: a live window of this thread; `core` is freed on WM_NCDESTROY, or below when the
    // subclass is not set.
    if unsafe { SetWindowSubclass(hwnd, Some(on_message), SUBCLASS, core as usize) } == 0 {
        eprintln!("meloet: cannot hear the session's end on the window");
        // SAFETY: the box made above, which nothing else has.
        drop(unsafe { Box::from_raw(core) });
    }
}

unsafe extern "system" fn on_message(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    core: usize,
) -> LRESULT {
    let core = core as *mut Weak<dyn CoreHandle>;
    match message {
        // SAFETY: the box `watch` made, alive until WM_NCDESTROY.
        WM_QUERYENDSESSION => write(unsafe { &*core }),
        // SAFETY: as above.
        WM_ENDSESSION if wparam != 0 => write(unsafe { &*core }),
        WM_NCDESTROY => {
            // SAFETY: the window's last message: the subclass goes, then the box `watch` made.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(on_message), SUBCLASS);
                drop(Box::from_raw(core));
            }
        }
        _ => {}
    }
    // SAFETY: hands the message on to the window's next handler.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Writes the recovery file when there are unsaved changes, waiting for it no longer than
/// `ENDING_WAIT`. A panic stays here: it must not unwind into Windows.
fn write(core: &Weak<dyn CoreHandle>) {
    let written = std::panic::catch_unwind(AssertUnwindSafe(|| {
        core.upgrade()
            .map(|core| core.pc_ending(crate::ENDING_WAIT))
    }));
    match written {
        Ok(Some(false)) => eprintln!("meloet: the recovery file was not written in time"),
        Err(_) => eprintln!("meloet: the recovery file could not be written"),
        Ok(_) => {}
    }
}
