//! The development hooks that need WebView2: the page's picture (`MELOET_SNAPSHOT`, by
//! `CapturePreview`) and the page's console on stderr (`MELOET_PAGE_LOG=1`, by the DevTools
//! protocol). And the picture of the PC's window (`MELOET_PCWINDOW_SHOT`, by `PrintWindow`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use tauri::webview::PlatformWebview;
use tauri::{AppHandle, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, ICoreWebView2,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler,
    DevToolsProtocolEventReceivedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, HPALETTE, ReleaseDC,
    SelectObject,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, IWICImagingFactory, WICBitmapEncoderNoCache,
    WICBitmapIgnoreAlpha,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, STGM_CREATE, STGM_WRITE,
};
use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    PW_RENDERFULLCONTENT,
};
use windows::core::{BOOL, HSTRING, PWSTR};

/// Writes the PNG of the page, and with `exit` ends the app after it. On the main thread.
pub fn snapshot(platform: PlatformWebview, path: PathBuf, exit: Option<AppHandle>) {
    if let Err(e) = capture(&platform, &path, exit.clone()) {
        eprintln!("MELOET_SNAPSHOT: {e}");
        if let Some(app) = exit {
            app.exit(1);
        }
    }
}

fn capture(
    platform: &PlatformWebview,
    path: &Path,
    exit: Option<AppHandle>,
) -> windows::core::Result<()> {
    // SAFETY: COM calls on the main thread, which Tauri hands the web view to; the stream
    // stays alive until the capture is over (the handler holds it).
    unsafe {
        let webview = platform.controller().CoreWebView2()?;
        let stream = SHCreateStreamOnFileEx(
            &HSTRING::from(path),
            (STGM_CREATE | STGM_WRITE).0,
            FILE_ATTRIBUTE_NORMAL.0,
            true,
            None,
        )?;
        let (kept, shown) = (stream.clone(), path.to_path_buf());
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            // The file is closed with its last reference.
            drop(kept);
            let code = match result {
                Ok(()) => {
                    eprintln!("MELOET_SNAPSHOT: wrote {}", shown.display());
                    0
                }
                Err(e) => {
                    eprintln!("MELOET_SNAPSHOT: {e}");
                    1
                }
            };
            if let Some(app) = exit {
                app.exit(code);
            }
            Ok(())
        }));
        webview.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &handler,
        )
    }
}

/// Main thread only, right after the PC's window titled `title` was asked for. 1.5 s later,
/// prints how many windows of meloet are up with that title and draws the first into the PNG
/// `MELOET_PCWINDOW_SHOT` names (with the edges Windows keeps around a window for resizing).
pub fn after_pc_window(title: &'static str) {
    let Some(path) = std::env::var_os("MELOET_PCWINDOW_SHOT").map(PathBuf::from) else {
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        let shown = windows_titled(title);
        eprintln!(
            "MELOET_PCWINDOW_SHOT: {} window(s) titled {title:?}",
            shown.len()
        );
        let Some(&window) = shown.first() else {
            return;
        };
        match draw(HWND(window as *mut core::ffi::c_void), &path) {
            Ok((width, height)) => {
                eprintln!("MELOET_PCWINDOW_SHOT: {width}x{height}");
                eprintln!("MELOET_PCWINDOW_SHOT: wrote {}", path.display());
            }
            Err(e) => eprintln!("MELOET_PCWINDOW_SHOT: {e}"),
        }
    });
}

/// The windows of this process that are on the screen with this title.
fn windows_titled(title: &str) -> Vec<isize> {
    struct Looking {
        title: Vec<u16>,
        process: u32,
        found: Vec<isize>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `Looking` `EnumWindows` was given, alive through the call;
        // the window is one the system just named, and the buffer is this function's.
        unsafe {
            let looking = &mut *(lparam.0 as *mut Looking);
            let mut process = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut process));
            if process == looking.process && IsWindowVisible(hwnd).as_bool() {
                let mut text = [0u16; 256];
                let length = usize::try_from(GetWindowTextW(hwnd, &mut text)).unwrap_or(0);
                if text[..length] == looking.title[..] {
                    looking.found.push(hwnd.0 as isize);
                }
            }
        }
        true.into()
    }
    let mut looking = Looking {
        title: title.encode_utf16().collect(),
        process: std::process::id(),
        found: Vec::new(),
    };
    // SAFETY: the callback reads windows and writes into `looking`, which outlives the call.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut looking as isize)) };
    looking.found
}

/// Draws `window` as it is now into a PNG at `path`. Its size, in px of the screen.
fn draw(window: HWND, path: &Path) -> windows::core::Result<(i32, i32)> {
    let _com = super::pcwindow::Com::enter()?;
    // SAFETY: the device contexts and the bitmap made here are given back and deleted here,
    // the bitmap after it is out of its device context; COM was entered on this thread.
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(window, &mut rect)?;
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(dc, bitmap.into());
        let printed = PrintWindow(window, dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        SelectObject(dc, before);
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        let written = if printed {
            png(bitmap, path)
        } else {
            Err(E_FAIL.into())
        };
        let _ = DeleteObject(bitmap.into());
        written.map(|()| (width, height))
    }
}

/// # Safety
/// On a thread that entered COM; `bitmap` is in no device context.
unsafe fn png(
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    path: &Path,
) -> windows::core::Result<()> {
    // SAFETY: as the caller says; the stream lives until the encoder is done with it.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let source =
            factory.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapIgnoreAlpha)?;
        let stream = SHCreateStreamOnFileEx(
            &HSTRING::from(path),
            (STGM_CREATE | STGM_WRITE).0,
            FILE_ATTRIBUTE_NORMAL.0,
            true,
            None,
        )?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(windows::core::Error::from(E_FAIL))?;
        frame.Initialize(None)?;
        frame.WriteSource(&source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

/// `MELOET_PAGE_LOG=1`: what the page writes to its console, and what it throws that nobody
/// catches, goes to stderr, a line each (`page <kind>: <text>`). Asked for as the window is
/// made, so that the page's first lines are there too.
pub fn page_log(window: &WebviewWindow) {
    if std::env::var_os("MELOET_PAGE_LOG").is_none_or(|v| v.is_empty() || v == "0") {
        return;
    }
    let asked = window.with_webview(|platform| {
        if let Err(e) = follow_console(&platform) {
            eprintln!("MELOET_PAGE_LOG: {e}");
        }
    });
    if let Err(e) = asked {
        eprintln!("MELOET_PAGE_LOG: {e}");
    }
}

fn follow_console(platform: &PlatformWebview) -> windows::core::Result<()> {
    // SAFETY: COM calls on the main thread, which Tauri hands the web view to.
    unsafe {
        let webview = platform.controller().CoreWebView2()?;
        for event in [
            "Runtime.consoleAPICalled",
            "Runtime.exceptionThrown",
            "Log.entryAdded",
        ] {
            let receiver = webview.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?;
            let handler =
                DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut json = PWSTR::null();
                        args.ParameterObjectAsJson(&mut json)?;
                        let json = take_pwstr(json);
                        if let Ok(value) = serde_json::from_str::<Value>(&json) {
                            eprintln!("{}", line(event, &value));
                        }
                    }
                    Ok(())
                }));
            let mut token = 0;
            receiver.add_DevToolsProtocolEventReceived(&handler, &mut token)?;
        }
        for method in ["Runtime.enable", "Log.enable"] {
            call(&webview, method)?;
        }
    }
    Ok(())
}

/// # Safety
/// On the main thread.
unsafe fn call(webview: &ICoreWebView2, method: &'static str) -> windows::core::Result<()> {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, _| {
        if let Err(e) = result {
            eprintln!("MELOET_PAGE_LOG: {method}: {e}");
        }
        Ok(())
    }));
    // SAFETY: as the caller says.
    unsafe {
        webview.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from("{}"), &done)
    }
}

/// One line of the console: its kind, its text, and where it was said.
fn line(event: &str, value: &Value) -> String {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    match event {
        "Runtime.consoleAPICalled" => {
            let args: Vec<String> = (value["args"].as_array().into_iter().flatten())
                .map(|arg| match &arg["value"] {
                    Value::String(s) => s.clone(),
                    Value::Null => text(&arg["description"]),
                    other => other.to_string(),
                })
                .collect();
            let at = &value["stackTrace"]["callFrames"][0];
            format!(
                "page {}: {}{}",
                text(&value["type"]),
                args.join(" "),
                place(&at["url"], &at["lineNumber"])
            )
        }
        "Runtime.exceptionThrown" => {
            let details = &value["exceptionDetails"];
            let what = match &details["exception"]["description"] {
                Value::String(s) => s.clone(),
                _ => text(&details["text"]),
            };
            format!(
                "page uncaught: {what}{}",
                place(&details["url"], &details["lineNumber"])
            )
        }
        _ => {
            let entry = &value["entry"];
            format!(
                "page {} ({}): {}{}",
                text(&entry["level"]),
                text(&entry["source"]),
                text(&entry["text"]),
                place(&entry["url"], &entry["lineNumber"])
            )
        }
    }
}

/// ` (url:line)` with the line counted from 1, or nothing when the place is not known.
fn place(url: &Value, line: &Value) -> String {
    match (url.as_str().filter(|u| !u.is_empty()), line.as_u64()) {
        (Some(url), Some(line)) => format!(" ({url}:{})", line + 1),
        (Some(url), None) => format!(" ({url})"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_lines() {
        let logged = serde_json::json!({
            "type": "error",
            "args": [{"type": "string", "value": "no context"}, {"type": "number", "value": 12},
                     {"type": "object", "description": "Error: x"}],
            "stackTrace": {"callFrames": [{"url": "http://tauri.localhost/a.js", "lineNumber": 4}]}
        });
        assert_eq!(
            line("Runtime.consoleAPICalled", &logged),
            "page error: no context 12 Error: x (http://tauri.localhost/a.js:5)"
        );
        let thrown = serde_json::json!({
            "exceptionDetails": {"text": "Uncaught", "url": "", "lineNumber": 0,
                                 "exception": {"description": "TypeError: y is undefined"}}
        });
        assert_eq!(
            line("Runtime.exceptionThrown", &thrown),
            "page uncaught: TypeError: y is undefined"
        );
        let entry = serde_json::json!({
            "entry": {"level": "warning", "source": "network", "text": "failed", "url": "u"}
        });
        assert_eq!(
            line("Log.entryAdded", &entry),
            "page warning (network): failed (u)"
        );
    }
}
