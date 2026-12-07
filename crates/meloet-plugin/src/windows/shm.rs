//! The shared memory as a section the paging file backs: it has no name and no file, and a
//! process gets it only by a handle (the child as its standard output, `super::launch`). It
//! lives while any process holds a handle or a view, so a side that dies takes nothing from
//! the other. Its size is fixed when it is made.
//!
//! A section is whole pages and does not say how many bytes were asked for, and the wakes of
//! a mapping (`super::wake`) need a name both processes know. Both are in a tail at the very
//! end of the section's last page, behind everything `crate::ipc` places:
//!
//! ```text
//! end - 24  len (u64): the bytes asked for
//! end - 16  stamp (u64), end - 8 pid (u32), end - 4 serial (u32): the tag of the names
//! ```

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Stdio;
use std::ptr::null;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_WRITE, MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS,
    MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile, VirtualLock, VirtualQuery,
};

use super::Tag;
use super::security::UNNAMED;
use super::wine::shm::WineMemory;

#[repr(C)]
#[derive(Clone, Copy)]
struct Tail {
    len: u64,
    stamp: u64,
    pid: u32,
    serial: u32,
}

const TAIL_LEN: usize = size_of::<Tail>();
/// The pages of x86-64 and of ARM64 Windows.
const PAGE: usize = 4096;

/// The memory of a mapping: a section, or in a host process under Wine the file meloet on
/// Linux made (`super::wine::shm`).
pub(crate) enum Memory {
    Section(Section),
    Wine(WineMemory),
}

impl Memory {
    pub(crate) fn create(len: usize) -> io::Result<Memory> {
        Section::create(len).map(Memory::Section)
    }

    pub(crate) fn from_handle(handle: super::launch::Handle) -> Memory {
        Memory::Section(Section(handle))
    }

    /// The memory at `path`, a Windows path of Wine for a file of Linux.
    pub(crate) fn wine(path: &str) -> io::Result<Memory> {
        WineMemory::open(path).map(Memory::Wine)
    }

    /// The bytes the mapping's maker asked for.
    pub(crate) fn len(&self) -> io::Result<usize> {
        match self {
            Memory::Section(section) => section.len(),
            Memory::Wine(file) => file.len(),
        }
    }

    /// What the names of this memory's wakes differ by. Only a section has one.
    pub(crate) fn tag(&self) -> io::Result<Tag> {
        match self {
            Memory::Section(section) => section.tag(),
            Memory::Wine(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    pub(crate) fn sealed(&self) -> bool {
        match self {
            Memory::Section(section) => section.sealed(),
            Memory::Wine(file) => file.sealed(),
        }
    }

    /// Maps the memory, which must hold `len` bytes. Every page of them is touched here, and
    /// locked where this process may lock that much.
    pub(crate) fn map(&self, len: usize) -> io::Result<*mut u8> {
        match self {
            Memory::Section(section) => section.map(len),
            Memory::Wine(file) => file.map(len),
        }
    }

    /// For a child's standard output. Only a section is handed on.
    pub(crate) fn hand(&self) -> io::Result<Stdio> {
        match self {
            Memory::Section(section) => section.hand(),
            Memory::Wine(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    #[cfg(test)]
    pub(crate) fn handle(&self) -> crate::launch::Handle {
        match self {
            Memory::Section(section) => section.handle(),
            Memory::Wine(_) => panic!("not a section"),
        }
    }
}

/// A section.
pub(crate) struct Section(OwnedHandle);

/// The whole section, mapped until dropped.
struct View {
    ptr: *mut u8,
    /// Whole pages.
    len: usize,
}

impl View {
    fn of(section: &OwnedHandle) -> io::Result<View> {
        // SAFETY: a new view of all of a section this holds; the result is checked.
        let ptr = unsafe { MapViewOfFile(section.as_raw_handle(), FILE_MAP_WRITE, 0, 0, 0) }.Value;
        if ptr.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut view = View {
            ptr: ptr.cast(),
            len: 0,
        };
        // SAFETY: `info` is written by the call before it is read; a zeroed one is valid.
        let info = unsafe {
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            let size = size_of::<MEMORY_BASIC_INFORMATION>();
            if VirtualQuery(ptr, &mut info, size) == 0 {
                return Err(io::Error::last_os_error());
            }
            info
        };
        if info.RegionSize < TAIL_LEN {
            return Err(io::ErrorKind::InvalidData.into());
        }
        view.len = info.RegionSize;
        Ok(view)
    }

    fn tail(&self) -> *mut Tail {
        // SAFETY: the view is at least a tail long.
        unsafe { self.ptr.add(self.len - TAIL_LEN).cast() }
    }

    /// The tail, when what it says fits the section.
    fn read_tail(&self) -> io::Result<Tail> {
        // SAFETY: inside the view and 8-aligned (the view ends at a page's end); every bit
        // pattern is a valid `Tail`.
        let tail = unsafe { self.tail().read_volatile() };
        let fits = usize::try_from(tail.len)
            .ok()
            .and_then(|len| len.checked_add(TAIL_LEN))
            .is_some_and(|whole| whole <= self.len);
        if !fits {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(tail)
    }

    fn keep(self) -> *mut u8 {
        let ptr = self.ptr;
        std::mem::forget(self);
        ptr
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: the view was mapped by `of` and nothing refers to it any more.
        unsafe { unmap(self.ptr, self.len) };
    }
}

impl Section {
    /// A section of `len` bytes and its tail, all zero but the tail.
    fn create(len: usize) -> io::Result<Section> {
        let whole = len
            .checked_add(TAIL_LEN)
            .ok_or(io::ErrorKind::InvalidInput)? as u64;
        // SAFETY: no file, no name, default security; the result is checked.
        let section = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                UNNAMED,
                PAGE_READWRITE,
                (whole >> 32) as u32,
                whole as u32,
                null(),
            )
        };
        if section.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a new handle nobody else owns.
        let memory = Section(unsafe { OwnedHandle::from_raw_handle(section) });
        let view = View::of(&memory.0)?;
        let tag = Tag::new();
        // SAFETY: inside the view and aligned (see `read_tail`); nobody else has the section yet.
        unsafe {
            view.tail().write_volatile(Tail {
                len: len as u64,
                stamp: tag.stamp,
                pid: tag.pid,
                serial: tag.serial,
            })
        };
        Ok(memory)
    }

    /// The bytes [`Section::create`] was asked for.
    fn len(&self) -> io::Result<usize> {
        Ok(View::of(&self.0)?.read_tail()?.len as usize)
    }

    fn tag(&self) -> io::Result<Tag> {
        let tail = View::of(&self.0)?.read_tail()?;
        Ok(Tag {
            pid: tail.pid,
            serial: tail.serial,
            stamp: tail.stamp,
        })
    }

    /// A section never shrinks or grows.
    fn sealed(&self) -> bool {
        true
    }

    fn map(&self, len: usize) -> io::Result<*mut u8> {
        let view = View::of(&self.0)?;
        if len > view.len - TAIL_LEN {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: the view is at least `len` bytes long.
        unsafe { touch_and_lock(view.ptr, len) };
        Ok(view.keep())
    }

    fn hand(&self) -> io::Result<Stdio> {
        Ok(Stdio::from(self.0.try_clone()?))
    }

    #[cfg(test)]
    fn handle(&self) -> crate::launch::Handle {
        crate::launch::Handle(self.0.try_clone().unwrap())
    }
}

/// Touches every page of a view and locks them where this process may lock that much.
///
/// # Safety
/// `ptr` is a view at least `len` bytes long, mapped for writing.
pub(super) unsafe fn touch_and_lock(ptr: *mut u8, len: usize) {
    for at in (0..len).step_by(PAGE) {
        // A write that changes nothing: the other process may be at this byte already.
        // SAFETY: inside the view; a byte has no alignment.
        unsafe { &*ptr.add(at).cast::<AtomicU8>() }.fetch_or(0, Relaxed);
    }
    // Best effort: more than the working set may hold stays only touched.
    // SAFETY: the range is inside the view.
    unsafe { VirtualLock(ptr.cast(), len) };
}

/// # Safety
/// `ptr` is that of a mapping [`Memory::map`] made, and nothing refers to it any more.
pub(crate) unsafe fn unmap(ptr: *mut u8, _len: usize) {
    // SAFETY: as the caller says.
    unsafe { UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: ptr.cast() }) };
}

/// Memory made the way [`Memory::create`] makes it, for tests of what a mapping refuses.
#[cfg(test)]
pub(crate) mod test_memory {
    use super::*;

    /// A section of `len` bytes; one is always sealed.
    pub(crate) fn memfd(len: usize, _sealed: bool) -> crate::launch::Handle {
        crate::launch::Handle(Section::create(len).unwrap().0)
    }

    /// Writes `bytes` at the start of the memory.
    pub(crate) fn write(memory: &crate::launch::Handle, bytes: &[u8]) {
        let view = View::of(&memory.0).unwrap();
        assert!(bytes.len() <= view.len - TAIL_LEN);
        // SAFETY: the view is valid for `bytes.len()` bytes and does not overlap `bytes`.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), view.ptr, bytes.len()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_says_the_bytes_it_was_asked_for_and_has_a_tag_of_its_own() {
        for len in [
            1,
            64,
            PAGE - TAIL_LEN,
            PAGE - TAIL_LEN + 1,
            PAGE,
            3 * PAGE + 5,
        ] {
            let made = Section::create(len).unwrap();
            assert_eq!(made.len().unwrap(), len);
            let view = View::of(&made.0).unwrap();
            assert_eq!(view.len, (len + TAIL_LEN).next_multiple_of(PAGE));
            assert_eq!(view.ptr as usize % 64, 0);
        }
        let (a, b) = (Section::create(64).unwrap(), Section::create(64).unwrap());
        let (a, b) = (a.tag().unwrap(), b.tag().unwrap());
        assert_eq!(a.pid, std::process::id());
        assert_ne!(a.serial, b.serial);
    }

    #[test]
    fn two_views_are_the_same_memory_and_more_than_there_is_is_refused() {
        let made = Section::create(5000).unwrap();
        let other = Section(made.0.try_clone().unwrap());
        let (a, b) = (made.map(5000).unwrap(), other.map(5000).unwrap());
        assert_ne!(a, b);
        // SAFETY: both views are 5000 bytes long.
        unsafe {
            a.add(4999).write_volatile(7);
            assert_eq!(b.add(4999).read_volatile(), 7);
            assert_eq!(b.read_volatile(), 0);
            unmap(a, 5000);
            unmap(b, 5000);
        }
        assert!(made.map(2 * PAGE).is_err());
        assert_eq!(other.len().unwrap(), 5000);
    }

    #[test]
    fn a_tail_that_says_more_than_the_section_holds_is_refused() {
        let made = Section::create(100).unwrap();
        let view = View::of(&made.0).unwrap();
        // SAFETY: inside the view and aligned.
        unsafe { (*view.tail()).len = PAGE as u64 };
        assert!(made.len().is_err());
        // SAFETY: as above.
        unsafe { (*view.tail()).len = u64::MAX };
        assert!(made.len().is_err());
        assert!(made.tag().is_err());
    }

    #[test]
    fn something_that_is_no_section_is_refused() {
        let file = std::fs::File::open(std::env::current_exe().unwrap()).unwrap();
        let not_memory = Section(OwnedHandle::from(file));
        assert!(not_memory.len().is_err());
        assert!(not_memory.map(64).is_err());
    }
}
