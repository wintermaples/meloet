//! What Windows says besides its MIDI ports, read for [`crate::trouble`]: the devices of the
//! sound and MIDI kind that are plugged in, the MIDI drivers of the old kind (those WinMM loads
//! from the registry, which WinRT does not see), and whether Windows MIDI Services runs. Read
//! on a thread of its own ([`look_aside`]): nothing here is quick enough for the MIDI thread.

use std::sync::Arc;
use std::time::Duration;

use meloet_os::com::Apartment;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_HANDLE,
    SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::core::{HSTRING, PCWSTR, w};

use super::winrt::{self, Inbox, Msg};
use crate::trouble::{Driver, PcFacts, old_driver_file};

/// The list of drivers WinMM loads.
const DRIVERS32: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Drivers32");

/// The entries of [`DRIVERS32`] WinMM reads for MIDI, in its order: `midi`, then `midi1` to
/// `midi9`; any other is never loaded.
const MIDI_ENTRIES: [&str; 10] = [
    "midi", "midi1", "midi2", "midi3", "midi4", "midi5", "midi6", "midi7", "midi8", "midi9",
];

/// The service of Windows MIDI Services. While it runs, a port can be opened by several
/// programs at once; without it, WinRT's ports are opened by one program at a time.
const MIDI_SERVICE: PCWSTR = w!("midisrv");

/// How long the list of devices is waited for.
const DEVICES_WITHIN: Duration = Duration::from_secs(10);

/// Reads on a thread of its own and sends what it read as [`Msg::Looked`]. Nobody waits for
/// the thread. `false`: it could not be started, and nothing is read.
pub(crate) fn look_aside(inbox: &Arc<Inbox>) -> bool {
    let to = inbox.clone();
    std::thread::Builder::new()
        .name("meloet-midi-look".into())
        .spawn(move || {
            let _ = to.tx.send(Msg::Looked(look()));
        })
        .is_ok()
}

/// What the PC says now. What cannot be read is left empty.
pub(crate) fn look() -> PcFacts {
    let devices = Apartment::enter_kept()
        .ok()
        .and_then(|_apartment| winrt::media_devices(DEVICES_WITHIN).ok().flatten());
    PcFacts {
        devices: devices.unwrap_or_default(),
        old_drivers: old_drivers(),
        one_program: !midi_service_runs(),
    }
}

/// The MIDI drivers of the old kind in WinMM's list, in its order.
fn old_drivers() -> Vec<Driver> {
    MIDI_ENTRIES
        .iter()
        .filter_map(|entry| registry_text(DRIVERS32, &HSTRING::from(*entry)))
        .filter_map(|value| old_driver_file(&value).map(driver_of_file))
        .collect()
}

/// A text value under `HKEY_LOCAL_MACHINE`; `None` when there is none.
fn registry_text(key: PCWSTR, value: &HSTRING) -> Option<String> {
    let mut size = 0u32;
    // SAFETY: the key and the value name are NUL-ended; the first call only asks the size.
    let asked = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            value,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if asked != ERROR_SUCCESS || size == 0 {
        return None;
    }
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: `buffer` holds `size` bytes, and RegGetValueW writes no more than that.
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if read != ERROR_SUCCESS {
        return None;
    }
    let text = &buffer[..(size as usize / 2).min(buffer.len())];
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}

/// The driver of a file in WinMM's list, named as the file names itself.
fn driver_of_file(file: &str) -> Driver {
    let path = if file.contains(['\\', '/']) {
        file.to_owned()
    } else {
        format!("{}\\{file}", system_dir())
    };
    let (name, maker) = version_texts(&path);
    let file_name = file.rsplit(['\\', '/']).next().unwrap_or(file);
    Driver {
        name: name.unwrap_or_else(|| file_name.to_owned()),
        maker,
    }
}

fn system_dir() -> String {
    let mut buffer = [0u16; 260];
    // SAFETY: the buffer and its length go together.
    let n = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if n == 0 || n > buffer.len() {
        return String::from(r"C:\Windows\System32");
    }
    String::from_utf16_lossy(&buffer[..n])
}

/// The description and the company the file's version resource gives.
fn version_texts(path: &str) -> (Option<String>, Option<String>) {
    let path = HSTRING::from(path);
    // SAFETY: a NUL-ended path; no handle is asked for.
    let size = unsafe { GetFileVersionInfoSizeW(&path, None) };
    if size == 0 {
        return (None, None);
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` holds `size` bytes.
    if unsafe { GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()) }.is_err() {
        return (None, None);
    }
    let Some(language) = translation(&data) else {
        return (None, None);
    };
    let text = |what: &str| version_text(&data, &format!(r"\StringFileInfo\{language}\{what}"));
    (text("FileDescription"), text("CompanyName"))
}

/// The first language and code page of the version resource, as its block names them
/// ("041104b0").
fn translation(data: &[u8]) -> Option<String> {
    let mut found: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `data` is a version resource GetFileVersionInfoW filled; what is found points into
    // it and is read while `data` lives.
    let ok = unsafe {
        VerQueryValueW(
            data.as_ptr().cast(),
            w!(r"\VarFileInfo\Translation"),
            &mut found,
            &mut len,
        )
    };
    if !ok.as_bool() || found.is_null() || len < 4 {
        return None;
    }
    // SAFETY: at least 4 bytes are there: a language and a code page, u16 each.
    let (language, page) = unsafe {
        let p = found.cast::<u16>();
        (p.read_unaligned(), p.add(1).read_unaligned())
    };
    Some(format!("{language:04x}{page:04x}"))
}

fn version_text(data: &[u8], block: &str) -> Option<String> {
    let block = HSTRING::from(block);
    let mut found: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: as in `translation`; a text value is `len` UTF-16 units, its NUL among them.
    let ok = unsafe { VerQueryValueW(data.as_ptr().cast(), &block, &mut found, &mut len) };
    if !ok.as_bool() || found.is_null() || len == 0 {
        return None;
    }
    // SAFETY: `len` UTF-16 units inside `data`.
    let units = unsafe { std::slice::from_raw_parts(found.cast::<u16>(), len as usize) };
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let text = String::from_utf16_lossy(&units[..end]);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A handle of the service manager, closed at the drop.
struct Service(SC_HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: a handle OpenSCManagerW or OpenServiceW gave, closed once.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

/// Whether Windows MIDI Services runs now. `false` also when it is not there, or cannot be
/// asked.
fn midi_service_runs() -> bool {
    // SAFETY: plain calls; every handle is closed by `Service`, the service's before the
    // manager's.
    unsafe {
        let Ok(manager) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return false;
        };
        let manager = Service(manager);
        let Ok(service) = OpenServiceW(manager.0, MIDI_SERVICE, SERVICE_QUERY_STATUS) else {
            return false;
        };
        let service = Service(service);
        let mut status = SERVICE_STATUS::default();
        QueryServiceStatus(service.0, &mut status).is_ok()
            && status.dwCurrentState == SERVICE_RUNNING
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What this PC says, printed (`--nocapture`); holds on any PC.
    #[test]
    fn this_pcs_devices_drivers_and_midi_service() {
        let pc = look();
        for device in &pc.devices {
            println!("device: {device:?}");
        }
        println!("old drivers: {:?}", pc.old_drivers);
        println!("one program at a time: {}", pc.one_program);
        for entry in MIDI_ENTRIES {
            if let Some(value) = registry_text(DRIVERS32, &HSTRING::from(entry)) {
                println!("{entry} = {value}");
            }
        }
    }

    #[test]
    fn a_driver_file_names_itself_or_goes_by_its_file_name() {
        // A driver of Windows: its version resource names it.
        let wdmaud = driver_of_file("wdmaud.drv");
        assert!(!wdmaud.name.is_empty());
        assert_ne!(wdmaud.name, "wdmaud.drv", "{wdmaud:?}");
        assert!(wdmaud.maker.is_some(), "{wdmaud:?}");
        let missing = driver_of_file("meloet-no-such-driver.drv");
        assert_eq!(
            missing,
            Driver {
                name: "meloet-no-such-driver.drv".into(),
                maker: None,
            }
        );
    }
}
