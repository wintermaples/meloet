//! The hook of OLE's `DoDragDrop` in a host under Wine (`crate::dragout`; docs/architecture.md
//! 20-17).
//!
//! A plugin drags files out of its window with `DoDragDrop`. Wine's looks for a target among
//! Wine's windows only (`WindowFromPoint`), so a release over meloet's window, a window of the
//! Linux desktop, finds none, and the drag ends with nothing dropped. The hook lets Wine's
//! `DoDragDrop` run as it is; when nothing took the files and the buttons were let go outside
//! every window of this process, it puts their Unix paths in `crate::dragout`. Only the files
//! of `CF_HDROP` are read; a drag of anything else is only passed on.
//!
//! The hook is a jump written over the first bytes of `ole32!DoDragDrop`. Wine's own function
//! is called by writing those bytes back for the time of the call and the jump again after
//! it, so that none of its instructions have to be copied and run elsewhere (that would need
//! them decoded). Meanwhile a second `DoDragDrop`, inside the first or on another thread, runs
//! Wine's alone and is not looked at; a count of the calls inside Wine's keeps the bytes back
//! until the last one returns. A thread that enters the first bytes at the moment they are
//! written would run a mix of the two; plugins drag on the thread of their windows, the main
//! thread here, one drag at a time.
//!
//! Where the buttons were let go: Wine's loop takes the messages of the thread and decides on
//! the cursor of the last one it took (`msg.pt`); a hook of the thread's messages
//! (`WH_GETMESSAGE`) sees the same messages. When it saw none, the cursor and the buttons
//! right after the call stand in.
//!
//! Installed only under Wine: on Windows the files go to the target the person shows, as
//! Windows finds it.

use std::cell::Cell;
use std::ffi::c_void;
use std::io::Write;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::{Mutex, OnceLock, PoisonError};

use meloet_plugin::wine;
use windows_sys::Win32::Foundation::{E_UNEXPECTED, HGLOBAL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
use windows_sys::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL};
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    GlobalLock, GlobalSize, GlobalUnlock, PAGE_EXECUTE_READWRITE, VirtualProtect,
};
use windows_sys::Win32::System::Ole::{CF_HDROP, DROPEFFECT, DROPEFFECT_NONE, ReleaseStgMedium};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetActiveWindow, GetAsyncKeyState, GetCapture, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GA_ROOTOWNER, GetAncestor, GetCursorPos, GetDesktopWindow, GetForegroundWindow,
    GetWindowThreadProcessId, HC_ACTION, HHOOK, MSG, PM_REMOVE, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_GETMESSAGE, WM_KEYDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WindowFromPoint,
};
use windows_sys::core::HRESULT;

use super::window::id_of;
use crate::dragout::{self, DraggedOut, Ending, Names};

/// `jmp [rip+0]` and the address after it: 14 bytes, no register touched.
const JUMP: usize = 14;
/// A `CF_HDROP` block longer than this is read no further.
const MOST_BYTES: usize = 4 << 20;

type DoDragDrop =
    unsafe extern "system" fn(*mut c_void, *mut c_void, DROPEFFECT, *mut DROPEFFECT) -> HRESULT;

struct Patch {
    /// Wine's `DoDragDrop`, and where its first bytes are.
    wine: DoDragDrop,
    at: usize,
    original: [u8; JUMP],
    jump: [u8; JUMP],
    /// How many calls are inside Wine's function: the jump is written again when the last
    /// one returns.
    inside: Mutex<u32>,
}

static PATCH: OnceLock<Patch> = OnceLock::new();

fn log(what: std::fmt::Arguments) {
    let _ = writeln!(std::io::stderr().lock(), "meloet-plughost: {what}");
}

impl Patch {
    /// Writes `bytes` over the first bytes of Wine's function. False when its page could not
    /// be made writable.
    fn write(&self, bytes: &[u8; JUMP]) -> bool {
        let at = self.at as *mut c_void;
        let mut was = 0;
        // SAFETY: `at` is the start of a function of a library that stays loaded, at least
        // `JUMP` bytes long; its page is made writable for the copy and given back its
        // protection after.
        unsafe {
            if VirtualProtect(at, JUMP, PAGE_EXECUTE_READWRITE, &mut was) == 0 {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast::<u8>(), JUMP);
            let mut back = 0;
            VirtualProtect(at, JUMP, was, &mut back);
            FlushInstructionCache(GetCurrentProcess(), at, JUMP);
        }
        true
    }

    /// Wine's `DoDragDrop`, with its first bytes back for the time of the call.
    ///
    /// # Safety
    /// The arguments as a plugin gave them to `DoDragDrop`.
    unsafe fn call(
        &self,
        data: *mut c_void,
        source: *mut c_void,
        allowed: DROPEFFECT,
        effect: *mut DROPEFFECT,
    ) -> HRESULT {
        {
            let mut inside = self.inside.lock().unwrap_or_else(PoisonError::into_inner);
            // Calling it with the jump still there would come back here for ever.
            if *inside == 0 && !self.write(&self.original) {
                log(format_args!(
                    "DoDragDrop could not be called: its first bytes could not be put back"
                ));
                return E_UNEXPECTED;
            }
            *inside += 1;
        }
        // SAFETY: Wine's function as it is again, with the plugin's arguments.
        let result = unsafe { (self.wine)(data, source, allowed, effect) };
        let mut inside = self.inside.lock().unwrap_or_else(PoisonError::into_inner);
        *inside -= 1;
        if *inside == 0 && !self.write(&self.jump) {
            log(format_args!(
                "drags out of plugins are not watched any more: the jump could not be put back"
            ));
        }
        result
    }
}

/// Puts the hook in place, once, before any plugin is loaded. Nothing is done when this Wine
/// cannot say the Unix path of a file (the paths could not be told), nor on a processor
/// other than x86-64, whose code the jump is.
pub fn install() {
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    if !wine::has_unix_paths() {
        log(format_args!(
            "this Wine has no wine_get_unix_file_name: drags out of plugins are not watched"
        ));
        return;
    }
    let name: Vec<u16> = "ole32.dll".encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated name; ole32 is loaded (`super::process::begin` set up OLE).
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    // SAFETY: a module of this process, or null, which finds nothing.
    let found = (!module.is_null())
        .then(|| unsafe { GetProcAddress(module, c"DoDragDrop".as_ptr().cast()) })
        .flatten();
    let Some(found) = found else {
        log(format_args!("no DoDragDrop in ole32.dll"));
        return;
    };
    let at = found as usize;
    let mut original = [0; JUMP];
    // SAFETY: the first bytes of an exported function, which is longer than a jump.
    unsafe { std::ptr::copy_nonoverlapping(at as *const u8, original.as_mut_ptr(), JUMP) };
    let mut jump = [0xFF, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    jump[6..].copy_from_slice(&(do_drag_drop as DoDragDrop as usize as u64).to_le_bytes());
    let patch = Patch {
        // SAFETY: Windows declares it `HRESULT DoDragDrop(LPDATAOBJECT, LPDROPSOURCE, DWORD,
        // LPDWORD)`.
        wine: unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, DoDragDrop>(found)
        },
        at,
        original,
        jump,
        inside: Mutex::new(0),
    };
    if PATCH.set(patch).is_err() {
        return;
    }
    if let Some(patch) = PATCH.get()
        && !patch.write(&patch.jump)
    {
        log(format_args!(
            "drags out of plugins are not watched: the jump could not be written"
        ));
    }
}

/// What the hook of the thread's messages saw during one drag.
#[derive(Clone, Copy, Default)]
struct Seen {
    /// The cursor of the last message taken.
    last: Option<(i32, i32)>,
    /// The cursor of the last message of a mouse button going up.
    up: Option<(i32, i32)>,
    escape: bool,
}

thread_local! {
    static SEEN: Cell<Seen> = const {
        Cell::new(Seen {
            last: None,
            up: None,
            escape: false,
        })
    };
}

unsafe extern "system" fn watch(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: with `HC_ACTION`, `lparam` is the message just taken.
    let message = match code as u32 == HC_ACTION && wparam == PM_REMOVE as WPARAM {
        true => unsafe { (lparam as *const MSG).as_ref() },
        false => None,
    };
    if let Some(message) = message {
        SEEN.with(|seen| {
            let mut now = seen.get();
            let at = (message.pt.x, message.pt.y);
            now.last = Some(at);
            match message.message {
                WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => now.up = Some(at),
                WM_KEYDOWN | WM_SYSKEYDOWN if message.wParam == WPARAM::from(VK_ESCAPE) => {
                    now.escape = true;
                }
                _ => {}
            }
            seen.set(now);
        });
    }
    // SAFETY: the hook's arguments, passed on as they came.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// The hook of this thread's messages for the time of one drag.
struct Watch(HHOOK);

impl Watch {
    fn start() -> Watch {
        SEEN.with(|seen| seen.set(Seen::default()));
        // SAFETY: a hook of this thread only, with a procedure of this program.
        Watch(unsafe {
            SetWindowsHookExW(WH_GETMESSAGE, Some(watch), null_mut(), GetCurrentThreadId())
        })
    }

    fn end(self) -> Seen {
        if !self.0.is_null() {
            // SAFETY: the hook `start` made, taken away once.
            unsafe { UnhookWindowsHookEx(self.0) };
        }
        SEEN.with(Cell::get)
    }
}

fn down(key: u16) -> bool {
    // SAFETY: a plain question.
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn cursor() -> Option<(i32, i32)> {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: a plain question with a live POINT.
    (unsafe { GetCursorPos(&mut at) } != 0).then_some((at.x, at.y))
}

fn under((x, y): (i32, i32)) -> HWND {
    // SAFETY: a plain question.
    unsafe { WindowFromPoint(POINT { x, y }) }
}

fn own(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: a plain question; 0 for a handle that is no window.
    !window.is_null()
        && unsafe { GetWindowThreadProcessId(window, &mut process) } != 0
        && process == unsafe { GetCurrentProcessId() }
}

/// The top-level window of this process the drag began in: the one that holds the mouse
/// (the plugin's window took it when the button went down), else the one under the cursor,
/// else the active one, else the one in front; then the window of this host it is in or that
/// owns it.
fn source_window() -> Option<u32> {
    // SAFETY: plain questions about windows.
    let (held, active, front) = unsafe { (GetCapture(), GetActiveWindow(), GetForegroundWindow()) };
    let pointed = cursor().map_or(null_mut(), under);
    let window = [held, pointed, active, front]
        .into_iter()
        .find(|w| own(*w))?;
    // SAFETY: a window of this process.
    let top = unsafe { GetAncestor(window, GA_ROOTOWNER) };
    Some(id_of(if top.is_null() { window } else { top }))
}

/// The bytes of the global memory block `memory`, as far as [`MOST_BYTES`].
///
/// # Safety
/// `memory` is a live global memory block.
unsafe fn global_bytes(memory: HGLOBAL) -> Option<Vec<u8>> {
    if memory.is_null() {
        return None;
    }
    // SAFETY: as the caller says; the block is read only while it is locked.
    unsafe {
        let size = GlobalSize(memory).min(MOST_BYTES);
        let at = GlobalLock(memory).cast::<u8>();
        if at.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(at, size).to_vec();
        GlobalUnlock(memory);
        Some(bytes)
    }
}

/// The start of `IDataObject`'s table, up to `GetData`.
#[repr(C)]
struct DataObjectTable {
    _unknown: [usize; 3],
    get_data: unsafe extern "system" fn(*mut c_void, *const FORMATETC, *mut STGMEDIUM) -> HRESULT,
}

/// The `CF_HDROP` block of the data object `data`, when it has one in global memory.
///
/// # Safety
/// `data` is null or a live `IDataObject`.
unsafe fn file_block(data: *mut c_void) -> Option<Vec<u8>> {
    if data.is_null() {
        return None;
    }
    let format = FORMATETC {
        cfFormat: CF_HDROP,
        ptd: null_mut(),
        dwAspect: DVASPECT_CONTENT,
        lindex: -1,
        tymed: TYMED_HGLOBAL as u32,
    };
    let mut medium = STGMEDIUM::default();
    // SAFETY: as the caller says: the object's first word points at its table, whose fourth
    // entry is `GetData`; the medium is released by the rule of `ReleaseStgMedium`.
    unsafe {
        let table = *data.cast::<*const DataObjectTable>();
        if table.is_null() || ((*table).get_data)(data, &format, &mut medium) < 0 {
            return None;
        }
        let block = match medium.tymed == TYMED_HGLOBAL as u32 {
            true => global_bytes(medium.u.hGlobal),
            false => None,
        };
        ReleaseStgMedium(&mut medium);
        block
    }
}

/// A name in the PC's code page as UTF-16.
fn widened(name: &[u8]) -> Option<Vec<u16>> {
    let length = i32::try_from(name.len()).ok()?;
    // SAFETY: `name` lives through both calls; the second writes no more than `units`.
    unsafe {
        let units = MultiByteToWideChar(CP_ACP, 0, name.as_ptr(), length, null_mut(), 0);
        let mut wide = vec![0u16; usize::try_from(units).ok().filter(|&n| n > 0)?];
        let made = MultiByteToWideChar(CP_ACP, 0, name.as_ptr(), length, wide.as_mut_ptr(), units);
        wide.truncate(usize::try_from(made).ok()?);
        Some(wide)
    }
}

/// The Unix paths of the files `data` holds as `CF_HDROP`; none when it holds no files.
///
/// # Safety
/// As for [`file_block`].
unsafe fn unix_paths(data: *mut c_void) -> Vec<PathBuf> {
    // SAFETY: as the caller says.
    let block = unsafe { file_block(data) };
    let names = match block.as_deref().and_then(dragout::names) {
        Some(Names::Wide(names)) => names,
        Some(Names::Narrow(names)) => names.iter().filter_map(|n| widened(n)).collect(),
        None => return Vec::new(),
    };
    (names.into_iter())
        .filter_map(|mut name| {
            name.push(0);
            wine::unix_path(&name)
        })
        .collect()
}

/// What stands in for `ole32!DoDragDrop`.
unsafe extern "system" fn do_drag_drop(
    data: *mut c_void,
    source: *mut c_void,
    allowed: DROPEFFECT,
    effect: *mut DROPEFFECT,
) -> HRESULT {
    let Some(patch) = PATCH.get() else {
        return E_UNEXPECTED;
    };
    // SAFETY: the data object of the drag, alive through the call.
    let paths = unsafe { unix_paths(data) };
    if paths.is_empty() {
        // SAFETY: as the plugin called it.
        return unsafe { patch.call(data, source, allowed, effect) };
    }
    let window = source_window();
    let watch = Watch::start();
    // SAFETY: as the plugin called it.
    let result = unsafe { patch.call(data, source, allowed, effect) };
    let seen = watch.end();
    let buttons_up = !down(VK_LBUTTON) && !down(VK_RBUTTON);
    let point = seen.up.or(seen.last).or_else(cursor);
    let over = point.map_or(null_mut(), under);
    let ending = Ending {
        result,
        // SAFETY: `DoDragDrop` wrote its effect there (it refuses a null one).
        effect: match effect.is_null() {
            true => DROPEFFECT_NONE,
            false => unsafe { *effect },
        },
        released: seen.up.is_some() || buttons_up,
        escape: seen.escape || down(VK_ESCAPE),
        over_own: own(over),
    };
    let went_out = ending.went_out();
    // SAFETY: a plain question.
    let desktop = over.is_null() || over == unsafe { GetDesktopWindow() };
    log(format_args!(
        "a plugin dragged {} file(s): DoDragDrop gave {result:#x} with the effect {}, let go: \
         {}, Escape: {}, at {point:?} over {}, messages seen: {}; out: {went_out}",
        paths.len(),
        ending.effect,
        ending.released,
        ending.escape,
        match (ending.over_own, desktop) {
            (true, _) => "a window of this process",
            (false, true) => "no window of Wine",
            (false, false) => "a window of another process of Wine",
        },
        seen.last.is_some(),
    ));
    if went_out {
        dragout::push(DraggedOut { window, paths });
    }
    result
}
