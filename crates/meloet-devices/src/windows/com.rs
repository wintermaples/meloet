//! Owners of what COM hands out: a thread's apartment, strings, property values, formats.

use std::{marker::PhantomData, mem::size_of, ptr};

use windows::{
    Win32::{
        Foundation::{PROPERTYKEY, RPC_E_CHANGED_MODE},
        Media::Audio::WAVEFORMATEX,
        System::{
            Com::{
                COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                StructuredStorage::PROPVARIANT,
            },
            Variant::{VT_BLOB, VT_LPWSTR, VT_UI4},
        },
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
    core::{GUID, PWSTR},
};

use crate::mmdevice::Key;

/// COM on this thread, from [`Apartment::enter`] until the drop. Declare it before every COM
/// object of the thread, so that it is dropped after them.
pub(crate) struct Apartment {
    uninitialize: bool,
    /// `CoUninitialize` must run on the thread that initialised.
    _here: PhantomData<*const ()>,
}

impl Apartment {
    /// Joins the multithreaded apartment. A thread that is in a single-threaded apartment
    /// already stays there (COM works in it too) and nothing is undone at the drop.
    pub(crate) fn enter() -> windows::core::Result<Apartment> {
        // SAFETY: no reserved pointer is passed; the drop balances a call that succeeded
        // (S_OK or S_FALSE), on this same thread (the type is not Send).
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == RPC_E_CHANGED_MODE {
            return Ok(Apartment {
                uninitialize: false,
                _here: PhantomData,
            });
        }
        hr.ok()?;
        Ok(Apartment {
            uninitialize: true,
            _here: PhantomData,
        })
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.uninitialize {
            // SAFETY: balances the successful CoInitializeEx of `enter`, on the same thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// A string COM allocated for us (`IMMDevice::GetId`): read once and freed.
pub(crate) fn take_string(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: `text` is a NUL-terminated string from CoTaskMemAlloc that we own: it is read
    // here and freed exactly once, right after.
    let read = String::from_utf16_lossy(unsafe { text.as_wide() });
    // SAFETY: as above; nothing reads `text` after this.
    unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
    Some(read)
}

pub(crate) fn property_key((fmtid, pid): Key) -> PROPERTYKEY {
    PROPERTYKEY {
        fmtid: GUID::from_u128(fmtid),
        pid,
    }
}

/// A property's value. A key the store does not hold reads as `VT_EMPTY`, not as an error.
/// The value clears itself at its drop (windows' `Drop for PROPVARIANT`).
fn value(store: &IPropertyStore, key: Key) -> windows::core::Result<PROPVARIANT> {
    let key = property_key(key);
    // SAFETY: `key` lives across the call; the value returned is ours.
    unsafe { store.GetValue(&key) }
}

/// A `VT_LPWSTR` property; any other type is `Ok(None)`.
pub(crate) fn string(store: &IPropertyStore, key: Key) -> windows::core::Result<Option<String>> {
    let value = value(store, key)?;
    // SAFETY: the union is read as the member its `vt` names: `pwszVal` for VT_LPWSTR, a
    // NUL-terminated string owned by `value`, which outlives the copy made here.
    let text = unsafe {
        let inner = &value.Anonymous.Anonymous;
        let text = inner.Anonymous.pwszVal;
        (inner.vt == VT_LPWSTR && !text.is_null()).then(|| String::from_utf16_lossy(text.as_wide()))
    };
    Ok(text)
}

/// A `VT_UI4` property; any other type, or a failed read, is `None`.
pub(crate) fn number(store: &IPropertyStore, key: Key) -> Option<u32> {
    let value = value(store, key).ok()?;
    // SAFETY: the union is read as the member its `vt` names: `ulVal` for VT_UI4.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        (inner.vt == VT_UI4).then_some(inner.Anonymous.ulVal)
    }
}

/// The channels of a `VT_BLOB` property that holds a `WAVEFORMATEX` (or a longer form of it).
pub(crate) fn format_channels(store: &IPropertyStore, key: Key) -> Option<u16> {
    let value = value(store, key).ok()?;
    // SAFETY: the union is read as the member its `vt` names: `blob` for VT_BLOB. The blob is
    // read only when it holds a whole WAVEFORMATEX, unaligned, while `value` owns it.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        if inner.vt != VT_BLOB {
            return None;
        }
        let blob = inner.Anonymous.blob;
        if blob.pBlobData.is_null() || (blob.cbSize as usize) < size_of::<WAVEFORMATEX>() {
            return None;
        }
        let format = ptr::read_unaligned(blob.pBlobData as *const WAVEFORMATEX);
        Some(format.nChannels).filter(|c| *c > 0)
    }
}

/// A format COM allocated for us (`IAudioClient::GetMixFormat`), freed at the drop.
pub(crate) struct Format(*mut WAVEFORMATEX);

impl Format {
    /// Takes the pointer; `None` when it is null.
    pub(crate) fn take(format: *mut WAVEFORMATEX) -> Option<Format> {
        (!format.is_null()).then_some(Format(format))
    }

    pub(crate) fn channels(&self) -> u16 {
        // SAFETY: the pointer is not null and points at a WAVEFORMATEX that COM allocated and
        // we own until the drop; it is read unaligned by value.
        let format = unsafe { ptr::read_unaligned(self.0) };
        format.nChannels
    }
}

impl Drop for Format {
    fn drop(&mut self) {
        // SAFETY: allocated by COM for us (CoTaskMemAlloc) and freed exactly once, here.
        unsafe { CoTaskMemFree(Some(self.0 as *const _)) };
    }
}
