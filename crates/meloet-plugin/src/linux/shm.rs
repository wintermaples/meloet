use std::io;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::PathBuf;
use std::process::Stdio;

/// A memfd.
pub(crate) struct Memory(OwnedFd);

impl Memory {
    /// A memfd of `len` bytes, sealed against shrinking and growing.
    pub(crate) fn create(len: usize) -> io::Result<Memory> {
        // SAFETY: a valid C string and flags; the result is checked.
        let raw = unsafe {
            libc::memfd_create(
                c"meloet-plughost".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
            )
        };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a new descriptor nobody else owns.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        // SAFETY: plain calls on a descriptor this function owns.
        unsafe {
            if libc::ftruncate(raw, len as libc::off_t) != 0 {
                return Err(io::Error::last_os_error());
            }
            let seals = libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL;
            if libc::fcntl(raw, libc::F_ADD_SEALS, seals) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(Memory(fd))
    }

    pub(crate) fn from_handle(handle: super::launch::Handle) -> Memory {
        Memory(handle)
    }

    pub(crate) fn len(&self) -> io::Result<usize> {
        // SAFETY: `stat` is written by fstat before it is read.
        unsafe {
            let mut stat: libc::stat = std::mem::zeroed();
            if libc::fstat(self.0.as_raw_fd(), &mut stat) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(stat.st_size as usize)
        }
    }

    /// Whether it cannot shrink. Memory that can shrink under the mapping would end this
    /// process with SIGBUS.
    pub(crate) fn sealed(&self) -> bool {
        // SAFETY: a plain call on a live descriptor.
        let seals = unsafe { libc::fcntl(self.0.as_raw_fd(), libc::F_GET_SEALS) };
        seals >= 0 && seals & libc::F_SEAL_SHRINK != 0
    }

    /// Maps the first `len` bytes, shared. Every page is touched here, and locked where this
    /// process may lock memory.
    pub(crate) fn map(&self, len: usize) -> io::Result<*mut u8> {
        // SAFETY: a new shared mapping of `len` bytes of a descriptor this owns.
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED | libc::MAP_POPULATE,
                self.0.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        // Best effort: without the right to lock memory the pages are only populated.
        // SAFETY: the range is the mapping just made.
        unsafe { libc::mlock(ptr, len) };
        Ok(ptr.cast())
    }

    pub(crate) fn hand(&self) -> io::Result<Stdio> {
        super::launch::hand(self.0.as_fd())
    }

    /// The number of the memfd in this process.
    pub(crate) fn raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }

    /// The path any process of this user opens the memfd by, while this one holds it: how
    /// a host process under Wine, which is handed no descriptor, gets at it.
    pub(crate) fn proc_path(&self) -> PathBuf {
        PathBuf::from(format!("/proc/{}/fd/{}", std::process::id(), self.raw_fd()))
    }

    #[cfg(test)]
    pub(crate) fn handle(&self) -> crate::launch::Handle {
        crate::launch::Handle(self.0.try_clone().unwrap())
    }
}

/// # Safety
/// `ptr` and `len` are those of a mapping [`Memory::map`] made, and nothing refers to it any
/// more.
pub(crate) unsafe fn unmap(ptr: *mut u8, len: usize) {
    // SAFETY: as the caller says.
    unsafe { libc::munmap(ptr.cast(), len) };
}

/// Memory made the way [`Memory::create`] makes it, for tests of what a mapping refuses.
#[cfg(test)]
pub(crate) mod test_memory {
    use super::*;

    /// A memfd of `len` bytes, sealed against shrinking and growing or not.
    pub(crate) fn memfd(len: usize, sealed: bool) -> crate::launch::Handle {
        // SAFETY: as in `Memory::create`.
        unsafe {
            let raw = libc::memfd_create(
                c"meloet-test".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
            );
            assert!(raw >= 0);
            assert_eq!(libc::ftruncate(raw, len as libc::off_t), 0);
            if sealed {
                assert_eq!(
                    libc::fcntl(
                        raw,
                        libc::F_ADD_SEALS,
                        libc::F_SEAL_SHRINK | libc::F_SEAL_GROW
                    ),
                    0
                );
            }
            crate::launch::Handle(OwnedFd::from_raw_fd(raw))
        }
    }

    /// Writes `bytes` at the start of the memory.
    pub(crate) fn write(memory: &crate::launch::Handle, bytes: &[u8]) {
        // SAFETY: the mapping is valid for `bytes.len()` bytes and does not overlap `bytes`.
        unsafe {
            let to = libc::mmap(
                std::ptr::null_mut(),
                bytes.len(),
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                memory.0.as_raw_fd(),
                0,
            );
            assert_ne!(to, libc::MAP_FAILED);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.cast::<u8>(), bytes.len());
            libc::munmap(to, bytes.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memfd_cannot_be_shrunk_or_grown() {
        let len = 4096;
        let made = Memory::create(len).unwrap();
        let fd = made.0.as_raw_fd();
        // SAFETY: plain calls on a live descriptor.
        unsafe {
            assert_ne!(libc::ftruncate(fd, 64), 0);
            assert_ne!(libc::ftruncate(fd, len as libc::off_t * 2), 0);
            assert_ne!(libc::fcntl(fd, libc::F_ADD_SEALS, libc::F_SEAL_WRITE), 0);
        }
    }
}
