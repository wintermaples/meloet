use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_ID_INFO, FILE_READ_ATTRIBUTES, FileIdInfo, GetFileInformationByHandleEx,
};

use super::fs::{info, open_no_follow, verbatim};

/// The volume and the file's id on it. An AF_UNIX socket's file is a reparse point, opened
/// itself; NTFS does not give a file's id to another file while a name still has it, and a
/// number in the id grows each time its record is used again.
pub(crate) type FileId = (u64, u128);

pub(crate) fn file_id(path: &Path) -> io::Result<FileId> {
    let handle = open_no_follow(&verbatim(path)?, FILE_READ_ATTRIBUTES)?;
    let mut id = FILE_ID_INFO::default();
    // SAFETY: a live handle and a writable struct of the size given.
    let read = unsafe {
        GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            FileIdInfo,
            (&mut id as *mut FILE_ID_INFO).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if read != 0 {
        return Ok((
            id.VolumeSerialNumber,
            u128::from_le_bytes(id.FileId.Identifier),
        ));
    }
    // File systems without 128-bit ids (FAT) still give the 64-bit index.
    let info = info(&handle)?;
    let index = u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow);
    Ok((u64::from(info.dwVolumeSerialNumber), u128::from(index)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::socket::SocketFile;
    use std::path::PathBuf;

    use windows_sys::Win32::Networking::WinSock::{
        AF_UNIX, INVALID_SOCKET, SOCK_STREAM, SOCKADDR, SOCKADDR_UN, SOCKET, WSADATA, WSAStartup,
        bind, closesocket, socket,
    };

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("oscrate-wsocket-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An AF_UNIX socket bound at `path`, as meloet's sockets will be.
    fn bound(path: &Path) -> SOCKET {
        let mut data = WSADATA::default();
        // SAFETY: `data` is writable; starting twice only counts up.
        assert_eq!(unsafe { WSAStartup(0x0202, &mut data) }, 0);
        // SAFETY: a plain call.
        let socket = unsafe { socket(AF_UNIX as i32, SOCK_STREAM, 0) };
        assert_ne!(socket, INVALID_SOCKET);
        let mut address = SOCKADDR_UN {
            sun_family: AF_UNIX,
            ..Default::default()
        };
        let name = path.to_str().unwrap().as_bytes();
        assert!(name.len() < address.sun_path.len(), "{}", path.display());
        for (to, &from) in address.sun_path.iter_mut().zip(name) {
            *to = from as _;
        }
        // SAFETY: `address` is a whole SOCKADDR_UN of the size given.
        let r = unsafe {
            bind(
                socket,
                (&address as *const SOCKADDR_UN).cast::<SOCKADDR>(),
                size_of::<SOCKADDR_UN>() as i32,
            )
        };
        assert_eq!(r, 0, "{}", io::Error::last_os_error());
        socket
    }

    /// On Windows 11 build 26300 the socket's file could not be opened (`OPEN_REPARSE_POINT`
    /// included) nor removed: every call gave ERROR_CANT_ACCESS_FILE (1920), and a file it
    /// leaves in the temp folder stays. Run it by hand where that is not so.
    #[test]
    #[ignore = "AF_UNIX socket files that cannot be opened or removed stay behind"]
    fn only_the_same_socket_file_is_taken_away() {
        let dir = scratch("same");
        let path = dir.join("a.sock");
        let first_socket = bound(&path);
        let first = SocketFile::of(&path).unwrap();
        let first_id = file_id(&path).unwrap();
        assert_eq!(first.path(), path);
        // SAFETY: the socket made above, closed once.
        unsafe { closesocket(first_socket) };
        assert!(path.exists(), "the file stays after the socket is closed");
        std::fs::remove_file(&path).unwrap();
        let again = bound(&path);
        let second = SocketFile::of(&path).unwrap();
        assert_ne!(file_id(&path).unwrap(), first_id);
        first.remove();
        assert!(path.exists());
        second.remove();
        assert!(!path.exists());
        assert!(SocketFile::of(&path).is_err());
        // SAFETY: the socket made above, closed once.
        unsafe { closesocket(again) };
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plain_file_has_one_id_for_all_its_names() {
        let dir = scratch("plain");
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::write(&a, b"x").unwrap();
        std::fs::hard_link(&a, &b).unwrap();
        assert_eq!(file_id(&a).unwrap(), file_id(&b).unwrap());
        std::fs::write(dir.join("c"), b"x").unwrap();
        assert_ne!(file_id(&a).unwrap(), file_id(&dir.join("c")).unwrap());
        assert!(file_id(&dir.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
