//! The top-level windows that plugins put their own windows into, and what the person does to
//! them from outside the plugin: closing, resizing, moving them to a monitor of another
//! scale, coming in and going away with the keyboard.
//!
//! A window's number is its handle: Windows gives window handles that only their lower 32
//! bits tell apart, so a handle is cut to 32 bits and sign-extended back ("Interprocess
//! communication" of the Win32 documentation).
//!
//! The window procedure only puts [`WindowEvent`]s into a list of the thread, which
//! [`Display::events`] takes; it never calls into a plugin or into `crate::control`, also not
//! for what Windows sends while a call of this module runs (`WM_SIZE` inside `SetWindowPos`).
//! The messages are dispatched by `super::main_loop`.
//!
//! Sizes are the pixels of the window's monitor (the process is per-monitor aware, version
//! 2: `super::process::begin`). A window keeps its size in pixels when it moves to a monitor
//! of another scale, and its plugin is told the new scale ([`WindowEvent::Scaled`]); a plugin
//! that draws at that scale then asks for its new size.
//!
//! Main thread only.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BLACK_BRUSH, GetMonitorInfoW, GetStockObject, HBRUSH, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MapWindowPoints, MonitorFromPoint, MonitorFromWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DefWindowProcW, DestroyWindow, GW_CHILD, GW_HWNDNEXT,
    GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IDC_ARROW, IsIconic, LoadCursorW, MINMAXINFO,
    RegisterClassExW, SIZE_MINIMIZED, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WM_ACTIVATE, WM_CLOSE, WM_DPICHANGED, WM_GETDPISCALEDSIZE, WM_GETMINMAXINFO,
    WM_SHOWWINDOW, WM_SIZE, WNDCLASSEXW, WS_CAPTION, WS_CLIPCHILDREN, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
};

use crate::window::{FocusAt, WindowEvent};

/// What a window is made with, before the plugin says its size.
const FIRST_SIZE: (i32, i32) = (640, 480);
/// How far up the owners of the window that has the keyboard are looked through.
const MOST_OWNERS: usize = 32;
/// The scale of 1.0.
const PLAIN_DPI: u32 = 96;
/// What a window may be made as large as by a plugin (Windows' own limit: the size of the
/// screens); the person cannot drag it larger than the screens all the same.
const LARGEST: i32 = 0x7FFF;
const CLASS: &str = "meloet-plughost-window";
/// Every window made here: a caption with a close and a minimize box, no maximize box (the
/// plugin decides its size); `WS_THICKFRAME` besides for one the person may resize.
const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;

thread_local! {
    static EVENTS: RefCell<Vec<WindowEvent>> = const { RefCell::new(Vec::new()) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The handle of the window numbered `id`.
pub fn hwnd(id: u32) -> HWND {
    id as i32 as isize as HWND
}

/// The number of the window `window`.
pub fn id_of(window: HWND) -> u32 {
    window as isize as u32
}

/// The scale of the monitor `window` is on (1.0 at 96 dots per inch).
pub fn scale_of(window: HWND) -> f32 {
    // SAFETY: a plain question; 0 for a handle that is not a window.
    let dpi = unsafe { GetDpiForWindow(window) };
    match dpi {
        0 => 1.0,
        dpi => dpi as f32 / PLAIN_DPI as f32,
    }
}

fn push(event: WindowEvent) {
    EVENTS.with(|events| {
        if let Ok(mut events) = events.try_borrow_mut()
            && !(event == WindowEvent::Focus && events.last() == Some(&WindowEvent::Focus))
        {
            events.push(event);
        }
    });
}

fn low(value: usize) -> u32 {
    (value & 0xFFFF) as u32
}

fn high(value: usize) -> u32 {
    ((value >> 16) & 0xFFFF) as u32
}

/// The size of the whole window (frame and caption) whose inside is `size`, at `dpi`.
fn outer(window: HWND, (width, height): (i32, i32), dpi: u32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    // SAFETY: plain questions about a window of this thread; `rect` is filled in place.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE) as u32;
        let extended = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        AdjustWindowRectExForDpi(&mut rect, style, 0, extended, dpi);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn rect_of(window: HWND) -> RECT {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: a plain question; `rect` stays empty when `window` is not one.
    unsafe { GetWindowRect(window, &mut rect) };
    rect
}

/// What Windows tells of a monitor: (`rcMonitor`, `rcWork`).
fn monitor_rects(monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<(RECT, RECT)> {
    // SAFETY: an all-zero MONITORINFO is a valid one, with its size set.
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // SAFETY: a monitor Windows gave, and a live struct of the size said.
    (unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then_some((info.rcMonitor, info.rcWork))
}

/// `window`'s procedure: what it is sent becomes an event, and nothing else is done here
/// that a plugin would see.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let id = id_of(window);
    match message {
        // The person asked (the × or Alt+F4): `crate::control` closes it, the plugin first.
        WM_CLOSE => {
            push(WindowEvent::CloseAsked(id));
            return 0;
        }
        WM_SHOWWINDOW if wparam != 0 => push(WindowEvent::Shown(id)),
        WM_SIZE if wparam as u32 != SIZE_MINIMIZED => {
            push(WindowEvent::Sized(
                id,
                low(lparam as usize),
                high(lparam as usize),
            ));
        }
        WM_ACTIVATE => push(WindowEvent::Focus),
        WM_GETMINMAXINFO => {
            // SAFETY: Windows hands in a live MINMAXINFO with this message.
            if let Some(info) = unsafe { (lparam as *mut MINMAXINFO).as_mut() } {
                info.ptMaxTrackSize = POINT {
                    x: LARGEST,
                    y: LARGEST,
                };
            }
            return 0;
        }
        // Before a move to a monitor of another scale: the window keeps its inside in
        // pixels, and its frame takes the new scale.
        WM_GETDPISCALEDSIZE => {
            let mut inside = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            // SAFETY: a window of this thread; Windows hands in a live SIZE.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(window, &mut inside);
                if let Some(size) = (lparam as *mut SIZE).as_mut() {
                    let (cx, cy) = outer(window, (inside.right, inside.bottom), wparam as u32);
                    *size = SIZE { cx, cy };
                    return 1;
                }
            }
        }
        WM_DPICHANGED => {
            // SAFETY: Windows hands in a live RECT, the place it asks the window to take.
            if let Some(at) = unsafe { (lparam as *const RECT).as_ref() } {
                // SAFETY: a window of this thread.
                unsafe {
                    SetWindowPos(
                        window,
                        null_mut(),
                        at.left,
                        at.top,
                        at.right - at.left,
                        at.bottom - at.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
            }
            push(WindowEvent::Scaled(id, low(wparam)));
            return 0;
        }
        _ => {}
    }
    // SAFETY: what is not handled above goes on as Windows does it.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The windows of this thread. Not `Send`: a window belongs to the thread that made it.
pub struct Display {
    _thread: PhantomData<*const ()>,
}

impl Display {
    pub fn open() -> Result<Display, String> {
        let name = wide(CLASS);
        // SAFETY: plain calls; the class's strings and procedure outlive the class (the name
        // is copied by Windows, the procedure is static).
        unsafe {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(procedure),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(null_mut()),
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(BLACK_BRUSH) as HBRUSH,
                lpszMenuName: std::ptr::null(),
                lpszClassName: name.as_ptr(),
                hIconSm: null_mut(),
            };
            if RegisterClassExW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(format!(
                    "RegisterClassEx: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
        Ok(Display {
            _thread: PhantomData,
        })
    }

    /// Windows' windows do not go away with a connection.
    pub fn broken(&self) -> bool {
        false
    }

    /// A window headed `title`, not on the screen yet. It is made on the monitor of the
    /// window the person is in (meloet's, when they asked for it there), so the scale its
    /// plugin is told first is the one it is shown at.
    pub fn create(&self, title: &str) -> Result<u32, String> {
        let (class, title) = (wide(CLASS), wide(title));
        // SAFETY: plain questions; a monitor is asked of a window only if there is one.
        let work = unsafe {
            let front = GetForegroundWindow();
            let monitor = if front.is_null() {
                MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
            } else {
                MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST)
            };
            monitor_rects(monitor).map(|(_, work)| work)
        };
        let (x, y) = work.map_or((0, 0), |work| {
            (
                work.left + (work.right - work.left - FIRST_SIZE.0).max(0) / 2,
                work.top + (work.bottom - work.top - FIRST_SIZE.1).max(0) / 2,
            )
        });
        // SAFETY: the class is this module's; the strings live through the call.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                STYLE,
                x,
                y,
                FIRST_SIZE.0,
                FIRST_SIZE.1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                std::ptr::null(),
            )
        };
        if window.is_null() {
            return Err(format!(
                "CreateWindowEx: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(id_of(window))
    }

    /// Gives the window its frame and the size `size` inside; `centred`: around the middle it
    /// has now, kept on its monitor's work area, else from its top left corner.
    fn size(&self, id: u32, size: (u32, u32), resizable: bool, centred: bool) {
        let window = hwnd(id);
        let size = (size.0.max(1) as i32, size.1.max(1) as i32);
        // SAFETY: plain calls on a window of this thread.
        unsafe {
            let style = match resizable {
                true => STYLE | WS_THICKFRAME,
                false => STYLE,
            };
            let now = GetWindowLongPtrW(window, GWL_STYLE) as u32;
            SetWindowLongPtrW(
                window,
                GWL_STYLE,
                ((now & !(STYLE | WS_THICKFRAME)) | style) as isize,
            );
            let (width, height) = outer(window, size, GetDpiForWindow(window).max(1));
            let was = rect_of(window);
            let (mut left, mut top) = (
                (was.left + was.right - width) / 2,
                (was.top + was.bottom - height) / 2,
            );
            let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            if let Some((_, work)) = monitor_rects(monitor) {
                left = left.min(work.right - width).max(work.left);
                top = top.min(work.bottom - height).max(work.top);
            }
            let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            if !centred {
                flags |= SWP_NOMOVE;
            }
            SetWindowPos(window, null_mut(), left, top, width, height, flags);
        }
    }

    /// Gives the window its size and puts it on the screen, in front with the keyboard as far
    /// as Windows lets this process (meloet, in front, lets it: chapter 20-14);
    /// [`WindowEvent::Shown`] says when it is. `ShowWindow` alone does not use what meloet
    /// let this process do; `SetForegroundWindow` does.
    pub fn show(&self, id: u32, size: (u32, u32), resizable: bool) {
        self.size(id, size, resizable, true);
        // SAFETY: a window of this thread.
        unsafe {
            ShowWindow(hwnd(id), SW_SHOWNORMAL);
            SetForegroundWindow(hwnd(id));
        }
    }

    pub fn resize(&self, id: u32, size: (u32, u32), resizable: bool) {
        self.size(id, size, resizable, false);
    }

    /// Brings the window in front of the others and gives it the keyboard, as far as Windows
    /// lets a program in the background do that (meloet, in front, lets it: chapter 20-14).
    pub fn raise(&self, id: u32) {
        let window = hwnd(id);
        // SAFETY: plain calls on a window of this thread.
        unsafe {
            ShowWindow(
                window,
                if IsIconic(window) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            BringWindowToTop(window);
            SetForegroundWindow(window);
        }
    }

    pub fn destroy(&self, id: u32) {
        // SAFETY: a window of this thread, whose plugin let go of it.
        unsafe { DestroyWindow(hwnd(id)) };
    }

    /// The windows right inside `id`.
    fn children(&self, id: u32) -> Vec<HWND> {
        let mut children = Vec::new();
        // SAFETY: plain questions about windows of this process.
        unsafe {
            let mut child = GetWindow(hwnd(id), GW_CHILD);
            while !child.is_null() && children.len() < 1024 {
                children.push(child);
                child = GetWindow(child, GW_HWNDNEXT);
            }
        }
        children
    }

    /// The room the plugin's window takes inside `id`. For plugins that never say a size.
    pub fn child_size(&self, id: u32) -> Option<(u32, u32)> {
        let child = *self.children(id).first()?;
        let mut at = rect_of(child);
        // SAFETY: two windows of this process; `at` is two points in a row.
        unsafe { MapWindowPoints(null_mut(), hwnd(id), (&raw mut at).cast::<POINT>(), 2) };
        let size = (
            (at.right - at.left) + at.left.max(0),
            (at.bottom - at.top) + at.top.max(0),
        );
        (size.0 > 1 && size.1 > 1).then_some((size.0 as u32, size.1 as u32))
    }

    /// The threads that made the windows right inside `id`: the plugin's. A window of the
    /// same thread that has the keyboard is the plugin's too (its menu or dialog).
    pub fn clients(&self, id: u32) -> Vec<u32> {
        let mut clients: Vec<u32> = (self.children(id).into_iter())
            // SAFETY: a plain question.
            .map(|child| unsafe { GetWindowThreadProcessId(child, null_mut()) })
            .collect();
        clients.sort_unstable();
        clients.dedup();
        clients
    }

    /// Whether a window of this size is larger than the monitor it is on: the one its top
    /// left corner is on, else the nearest.
    pub fn larger_than_screen(&self, id: u32, (width, height): (u32, u32)) -> bool {
        let at = rect_of(hwnd(id));
        // SAFETY: a plain question.
        let monitor = unsafe {
            MonitorFromPoint(
                POINT {
                    x: at.left,
                    y: at.top,
                },
                MONITOR_DEFAULTTONEAREST,
            )
        };
        let Some((screen, _)) = monitor_rects(monitor) else {
            return false;
        };
        width as i32 > screen.right - screen.left || height as i32 > screen.bottom - screen.top
    }

    /// Everything that happened since the last call.
    pub fn events(&self, events: &mut Vec<WindowEvent>) {
        EVENTS.with(|queued| {
            if let Ok(mut queued) = queued.try_borrow_mut() {
                events.append(&mut queued);
            }
        });
    }

    /// Where the keyboard is now, as seen from the windows `mine`: the window in front if it
    /// is one of them or one they own (a dialog of the plugin), else the thread of a window
    /// of this process in front (a menu or dialog the plugin made without an owner).
    pub fn focus(&self, mine: &[u32]) -> FocusAt {
        // SAFETY: plain questions about windows; a window of another process is only asked
        // for its process.
        unsafe {
            let front = GetForegroundWindow();
            if front.is_null() {
                return FocusAt::Elsewhere;
            }
            let mut process = 0;
            let thread = GetWindowThreadProcessId(front, &mut process);
            if process != GetCurrentProcessId() {
                return FocusAt::Elsewhere;
            }
            let mut window = front;
            for _ in 0..MOST_OWNERS {
                if mine.contains(&id_of(window)) {
                    return FocusAt::Window(id_of(window));
                }
                window = GetWindow(window, GW_OWNER);
                if window.is_null() {
                    break;
                }
            }
            FocusAt::Client(thread)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_number_gives_its_handle_back() {
        for handle in [0x0001_0042_isize, 0x7FFF_FFF0, -0x10, 0x1234_5678] {
            assert_eq!(hwnd(id_of(handle as HWND)), handle as HWND);
        }
    }

    #[test]
    fn the_words_of_a_message_are_read_apart() {
        assert_eq!((low(0x0258_0320), high(0x0258_0320)), (800, 600));
    }
}
