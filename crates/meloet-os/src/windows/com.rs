//! COM on a thread, and the blocks COM hands over for the caller to free.

use std::io;
use std::marker::PhantomData;
use std::ptr::{self, NonNull};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows_sys::Win32::System::Com::{
    CO_MTA_USAGE_COOKIE, COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows_sys::core::HRESULT;

/// COM on the calling thread, from [`Apartment::enter`] or [`Apartment::enter_kept`] until the
/// drop. Declare it before every COM object of the thread, so that it is dropped after them.
pub struct Apartment {
    uninitialize: bool,
    /// `CoUninitialize` must run on the thread that initialised.
    _here: PhantomData<*const ()>,
}

impl Apartment {
    /// Joins the multithreaded apartment. A thread that is in a single-threaded apartment
    /// already stays there (COM works in it too), and nothing is undone at the drop.
    pub fn enter() -> io::Result<Apartment> {
        // SAFETY: no reserved pointer is passed; the drop balances a call that succeeded
        // (S_OK or S_FALSE), on this same thread (the type is not Send).
        let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32) };
        if hr == RPC_E_CHANGED_MODE {
            return Ok(Apartment {
                uninitialize: false,
                _here: PhantomData,
            });
        }
        failed(hr)?;
        Ok(Apartment {
            uninitialize: true,
            _here: PhantomData,
        })
    }

    /// As [`Apartment::enter`], and from the first call on the multithreaded apartment is
    /// kept for the rest of the process, also while no thread is in it (`CoIncrementMTAUsage`,
    /// once, never given back). For threads that use WinRT: the `windows` crate keeps the
    /// factories it fetched in statics for the life of the process, and they hold only while
    /// COM stays loaded. When the last thread of the apartment leaves it, COM unloads what made
    /// them, and the next call through one fails or crashes.
    pub fn enter_kept() -> io::Result<Apartment> {
        static KEPT: OnceLock<HRESULT> = OnceLock::new();
        let hr = *KEPT.get_or_init(|| {
            let mut cookie: CO_MTA_USAGE_COOKIE = ptr::null_mut();
            // SAFETY: `cookie` is a live pointer the call writes; it is never given back, so
            // the apartment stays.
            unsafe { CoIncrementMTAUsage(&mut cookie) }
        });
        failed(hr)?;
        Apartment::enter()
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

fn failed(hr: HRESULT) -> io::Result<()> {
    if hr < 0 {
        return Err(io::Error::from_raw_os_error(hr));
    }
    Ok(())
}

/// A block COM allocated with `CoTaskMemAlloc` and handed over to the caller (the mix format
/// `IAudioClient::GetMixFormat` gives), freed with `CoTaskMemFree` at the drop. `T` is what
/// the block starts with, as the caller's bindings declare it.
pub struct TaskMem<T> {
    block: NonNull<T>,
}

impl<T> TaskMem<T> {
    /// Takes `block` over; `None` when it is null.
    ///
    /// # Safety
    ///
    /// A `block` that is not null was allocated with `CoTaskMemAlloc`, is the caller's to free
    /// and is freed by nothing else, and starts with a `T` (aligned or not) that stays as it is
    /// while the value lives.
    pub unsafe fn take(block: *mut T) -> Option<TaskMem<T>> {
        NonNull::new(block).map(|block| TaskMem { block })
    }

    /// The block, for a call that reads it; it stays owned here.
    pub fn as_ptr(&self) -> *const T {
        self.block.as_ptr()
    }

    /// The `T` the block starts with, read unaligned.
    pub fn read(&self) -> T
    where
        T: Copy,
    {
        // SAFETY: as `take` was told, the block starts with a `T` and lives until the drop.
        unsafe { ptr::read_unaligned(self.block.as_ptr()) }
    }
}

impl<T> Drop for TaskMem<T> {
    fn drop(&mut self) {
        // SAFETY: allocated with CoTaskMemAlloc and handed over (`take`); freed exactly once,
        // here.
        unsafe { CoTaskMemFree(self.block.as_ptr().cast()) };
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use windows_sys::Win32::Foundation::{CO_E_NOTINITIALIZED, S_FALSE, S_OK};
    use windows_sys::Win32::System::Com::{
        APTTYPE, APTTYPE_MTA, APTTYPEQUALIFIER, APTTYPEQUALIFIER_IMPLICIT_MTA,
        COINIT_APARTMENTTHREADED, CoGetApartmentType, CoTaskMemAlloc,
    };

    use super::*;

    /// The apartment of the calling thread, as COM says it; `Err` with the HRESULT when the
    /// thread is in none.
    fn apartment_here() -> Result<(APTTYPE, APTTYPEQUALIFIER), HRESULT> {
        let (mut kind, mut qualifier) = (0, 0);
        // SAFETY: both point at live values the call writes.
        let hr = unsafe { CoGetApartmentType(&mut kind, &mut qualifier) };
        if hr < 0 {
            Err(hr)
        } else {
            Ok((kind, qualifier))
        }
    }

    #[test]
    fn a_thread_leaves_the_apartment_as_it_found_it() {
        thread::spawn(|| {
            for _ in 0..3 {
                let apartment = Apartment::enter().expect("COM on this thread");
                assert_eq!(apartment_here().map(|(kind, _)| kind), Ok(APTTYPE_MTA));
                drop(apartment);
                // SAFETY: a plain call; balanced right below.
                let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32) };
                assert_eq!(hr, S_OK, "the drop left the apartment it entered");
                // SAFETY: balances the call above, on this thread.
                unsafe { CoUninitialize() };
            }
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_thread_in_a_single_threaded_apartment_stays_in_it() {
        thread::spawn(|| {
            // SAFETY: a plain call; balanced at the end of this thread.
            let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
            assert_eq!(hr, S_OK);
            for kept in [false, true] {
                let apartment = if kept {
                    Apartment::enter_kept()
                } else {
                    Apartment::enter()
                };
                drop(apartment.expect("COM on this thread"));
            }
            // SAFETY: a plain call; the apartment is still the one this thread entered first.
            let again = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
            assert_eq!(again, S_FALSE, "the apartments did not leave it");
            // SAFETY: balances the two calls above, on this thread.
            unsafe {
                CoUninitialize();
                CoUninitialize();
            }
        })
        .join()
        .unwrap();
    }

    /// A thread that never entered COM is in the multithreaded apartment while it is there
    /// (the "implicit" one), and in none when no thread keeps it.
    #[test]
    fn the_kept_apartment_stays_after_its_threads_leave() {
        thread::spawn(|| drop(Apartment::enter_kept().expect("COM on this thread")))
            .join()
            .unwrap();
        thread::spawn(|| {
            let here = apartment_here();
            assert_ne!(here, Err(CO_E_NOTINITIALIZED), "the apartment was let go");
            assert_eq!(here, Ok((APTTYPE_MTA, APTTYPEQUALIFIER_IMPLICIT_MTA)));
        })
        .join()
        .unwrap();
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    #[repr(C, packed(1))]
    struct Head {
        tag: u16,
        channels: u16,
        rate: u32,
    }

    #[test]
    fn a_block_is_read_and_freed() {
        // SAFETY: a plain call; the block is handed to `TaskMem` at once.
        let block = unsafe { CoTaskMemAlloc(size_of::<Head>()) }.cast::<Head>();
        assert!(!block.is_null());
        let head = Head {
            tag: 0xFFFE,
            channels: 2,
            rate: 48_000,
        };
        // SAFETY: the block is as large as a `Head`, which is read and written unaligned.
        unsafe { ptr::write_unaligned(block, head) };
        // SAFETY: allocated with CoTaskMemAlloc above, freed by nothing else, holding a `Head`.
        let taken = unsafe { TaskMem::take(block) }.expect("not null");
        assert_eq!(taken.as_ptr(), block.cast_const());
        assert_eq!(taken.read(), head);
        drop(taken);
        // SAFETY: a null block is not taken.
        assert!(unsafe { TaskMem::<Head>::take(ptr::null_mut()) }.is_none());
    }
}
