//! COM on the thread that makes and drops the WinRT objects.

use std::marker::PhantomData;
use std::sync::OnceLock;

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx, CoUninitialize,
};
use windows::core::HRESULT;

/// COM on this thread, from [`Apartment::enter`] until the drop. Declare it before every WinRT
/// object of the thread, so that it is dropped after them.
pub(crate) struct Apartment {
    uninitialize: bool,
    /// `CoUninitialize` must run on the thread that initialised.
    _here: PhantomData<*const ()>,
}

/// The `windows` crate keeps the WinRT factories it has fetched in statics, for the life of the
/// process. They hold only while COM stays loaded: when the last thread of the multithreaded
/// apartment leaves it, COM unloads what made them, and the next call through one of them
/// fails or crashes. So the apartment is kept for the process from the first entry on, also
/// while no thread is in it.
fn keep_the_apartment() -> windows::core::Result<()> {
    static KEPT: OnceLock<HRESULT> = OnceLock::new();
    let hr = *KEPT.get_or_init(|| {
        // SAFETY: a plain call; the cookie is never given back, so the apartment stays.
        match unsafe { CoIncrementMTAUsage() } {
            Ok(_cookie) => HRESULT(0),
            Err(e) => e.code(),
        }
    });
    hr.ok()
}

impl Apartment {
    /// Joins the multithreaded apartment. A thread that is in a single-threaded apartment
    /// already stays there and nothing is undone at the drop.
    pub(crate) fn enter() -> windows::core::Result<Apartment> {
        keep_the_apartment()?;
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
