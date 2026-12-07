//! The shared memory in a host process under Wine: the memfd meloet on Linux made, opened as
//! the file Wine shows at `Z:\proc\<meloet's pid>\fd\<n>` and mapped as a section of that
//! file, which under Wine is a shared mapping of the memfd itself. The file is as long as the
//! mapping, to the byte: it has no tail as a section of Windows has (`super::super::shm`),
//! and the wakes are found by a folder, not by a tag.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileSizeEx,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, PAGE_READWRITE,
};

use super::super::security::UNNAMED;
use super::super::shm::touch_and_lock;
use super::super::wide;

/// The file of the memory, open for reading and writing.
pub(crate) struct WineMemory(OwnedHandle);

/// Opens what is at `path` and must be there, for reading (`GENERIC_READ`), writing
/// (`GENERIC_WRITE`) or both; others may have it open either way. Without a flag for
/// overlapped calls: a read or a write on the handle returns when it is over.
pub(super) fn open_file(path: &str, access: u32) -> io::Result<OwnedHandle> {
    let path = wide(path);
    // SAFETY: `path` is NUL-terminated and lives through the call; the result is checked.
    let file = unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            UNNAMED,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        )
    };
    if file == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle nobody else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(file) })
}

impl WineMemory {
    pub(crate) fn open(path: &str) -> io::Result<WineMemory> {
        open_file(path, GENERIC_READ | GENERIC_WRITE).map(WineMemory)
    }

    /// The bytes of the file: all of them are the mapping's.
    pub(crate) fn len(&self) -> io::Result<usize> {
        let mut len = 0i64;
        // SAFETY: a live handle; `len` is written by the call before it is read.
        if unsafe { GetFileSizeEx(self.0.as_raw_handle(), &mut len) } == 0 {
            return Err(io::Error::last_os_error());
        }
        usize::try_from(len).map_err(|_| io::ErrorKind::InvalidData.into())
    }

    /// meloet sealed the memfd before it named it, and nothing here can ask whether it did.
    pub(crate) fn sealed(&self) -> bool {
        true
    }

    /// Maps the first `len` bytes of the file, which must hold them, shared with whoever
    /// else maps it. Every page is touched here, and locked where this process may lock
    /// that much.
    pub(crate) fn map(&self, len: usize) -> io::Result<*mut u8> {
        if len == 0 || len > self.len()? {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: a live file; no name, default security, the size of the file; the result is
        // checked.
        let section = unsafe {
            CreateFileMappingW(
                self.0.as_raw_handle(),
                UNNAMED,
                PAGE_READWRITE,
                0,
                0,
                null(),
            )
        };
        if section.is_null() {
            return Err(io::Error::last_os_error());
        }
        // The view keeps the section as long as it is mapped.
        // SAFETY: a new handle nobody else owns.
        let section = unsafe { OwnedHandle::from_raw_handle(section) };
        // SAFETY: a new view of the first `len` bytes of a section this holds; the result is
        // checked.
        let ptr = unsafe { MapViewOfFile(section.as_raw_handle(), FILE_MAP_WRITE, 0, 0, len) };
        let ptr: *mut u8 = ptr.Value.cast();
        if ptr.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the view is `len` bytes long.
        unsafe { touch_and_lock(ptr, len) };
        Ok(ptr)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::shm::unmap;
    use super::*;

    /// A plain file stands for the memfd: Windows has no `Z:\proc`.
    #[test]
    fn a_file_is_mapped_whole_and_shared_with_the_file() {
        let dir = meloet_testkit::temp_dir("wine-memory");
        let path = dir.join("memory");
        std::fs::write(&path, vec![3u8; 5000]).unwrap();
        let path = path.to_str().unwrap();

        let memory = WineMemory::open(path).unwrap();
        assert_eq!(memory.len().unwrap(), 5000);
        assert!(memory.sealed());
        let (a, b) = (memory.map(5000).unwrap(), memory.map(64).unwrap());
        assert_ne!(a, b);
        // SAFETY: the views are 5000 and 64 bytes long.
        unsafe {
            assert_eq!(a.add(4999).read_volatile(), 3);
            a.add(63).write_volatile(7);
            assert_eq!(b.add(63).read_volatile(), 7);
            unmap(a, 5000);
            unmap(b, 64);
        }
        assert!(memory.map(5001).is_err());
        assert!(memory.map(0).is_err());
        drop(memory);
        assert_eq!(std::fs::read(path).unwrap()[63], 7);

        assert!(WineMemory::open(dir.join("nothing").to_str().unwrap()).is_err());
    }
}
