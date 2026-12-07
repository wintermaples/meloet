//! Children on Windows.
//!
//! A child gets what it is handed as its standard handles, which `std::process::Command`
//! lets it inherit: copies made for the start and closed after it. Nothing else of this
//! crate can be inherited (every handle made here is made so), and what the two processes
//! share besides is opened by name (`super::wake`).
//!
//! Every child is put into one job of this process that ends its processes when its last
//! handle closes: when meloet ends, however it ends. A child also watches its parent itself
//! ([`die_with_parent`]), for the moment between its start and the job.

use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
    SetHandleInformation, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_PIPE, GetFileType, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::Pipes::GetNamedPipeInfo;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetCurrentProcess, GetCurrentThread, GetProcessTimes, INFINITE, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, SetThreadPriority,
    THREAD_PRIORITY_LOWEST, TerminateProcess, WaitForSingleObject,
};

use super::security::UNNAMED;
use super::{wait_ms, wide};
use crate::launch::Handed;

pub(crate) use super::channel::{
    Channel, channel_from, flush, pair, read, read_now, set_read_timeout, set_write_timeout,
    wait_readable, wait_readable_with, wait_writable, wine_channel_from, write, write_now,
};

/// A handle of this process.
pub(crate) type Handle = OwnedHandle;

pub(crate) fn hand_channel(channel: &Channel) -> io::Result<Stdio> {
    Ok(Stdio::from(super::channel::copy_of(channel)?))
}

pub(crate) fn hand_file(file: &File) -> io::Result<Stdio> {
    Ok(Stdio::from(file.try_clone()?))
}

pub(crate) fn file_from(handle: Handle) -> File {
    File::from(handle)
}

/// The job every child is put into; `None` when it could not be made.
fn job() -> Option<HANDLE> {
    struct Job(OwnedHandle);
    static JOB: OnceLock<Option<Job>> = OnceLock::new();
    let made = JOB.get_or_init(|| {
        // SAFETY: no name, default security; the result is checked.
        let job = unsafe { CreateJobObjectW(UNNAMED, null()) };
        if job.is_null() {
            return None;
        }
        // SAFETY: a new handle nobody else owns.
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation:
                windows_sys::Win32::System::JobObjects::JOBOBJECT_BASIC_LIMIT_INFORMATION {
                    LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    ..Default::default()
                },
            ..Default::default()
        };
        // SAFETY: `limits` is the struct of this class and lives through the call.
        let set = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        (set != 0).then_some(Job(job))
    });
    made.as_ref().map(|job| job.0.as_raw_handle())
}

/// Starts `command` without a console window of its own and puts the child into the job.
pub(crate) fn spawn(command: &mut Command) -> io::Result<Child> {
    let child = command.creation_flags(CREATE_NO_WINDOW).spawn()?;
    if let Some(job) = job() {
        // A child that could not be put there still watches its parent itself.
        // SAFETY: two live handles.
        unsafe { AssignProcessToJobObject(job, child.as_raw_handle()) };
    }
    Ok(child)
}

/// The calling thread only: Windows has no priority a thread hands on to what it starts.
pub(crate) fn low_priority() {
    // SAFETY: the pseudo handle of this thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
}

/// The process of a child: it stays that process whatever happens to its id.
pub(crate) struct PidFd(OwnedHandle);

impl PidFd {
    pub(crate) fn open(pid: u32) -> io::Result<PidFd> {
        open_process(pid, PROCESS_SYNCHRONIZE | PROCESS_TERMINATE).map(PidFd)
    }

    pub(crate) fn exited(&self, timeout: Duration) -> bool {
        // SAFETY: a live handle with the right to wait.
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), wait_ms(timeout)) == WAIT_OBJECT_0 }
    }

    pub(crate) fn kill(&self) -> io::Result<()> {
        // SAFETY: a live handle with the right to end the process.
        if unsafe { TerminateProcess(self.0.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

fn open_process(pid: u32, rights: u32) -> io::Result<OwnedHandle> {
    // SAFETY: a plain call; the result is checked.
    let process = unsafe { OpenProcess(rights, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle nobody else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(process) })
}

/// A standard handle of this process, when it has one.
fn standard(which: STD_HANDLE) -> Option<HANDLE> {
    // SAFETY: a plain call.
    let handle = unsafe { GetStdHandle(which) };
    (!handle.is_null() && handle != INVALID_HANDLE_VALUE).then_some(handle)
}

pub(crate) fn take_stdio(log: bool) -> Handed {
    let started_with: Vec<HANDLE> = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
        .into_iter()
        .filter_map(standard)
        .collect();
    let take = |which| {
        let handle = standard(which)?;
        // A process this one starts must not get it.
        // SAFETY: a live handle of this process, which from here on only the `Handle` owns:
        // the standard handle is replaced below.
        unsafe {
            SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            Some(crate::launch::Handle(OwnedHandle::from_raw_handle(handle)))
        }
    };
    let handed = Handed {
        input: take(STD_INPUT_HANDLE),
        output: take(STD_OUTPUT_HANDLE),
    };
    let name = wide("NUL");
    // SAFETY: `name` is NUL-terminated; no child inherits the handle. It is never closed: it
    // is this process's standard handle from here on.
    let null_device = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            UNNAMED,
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    // Without the device: no standard handle at all, which reads and writes nothing.
    let null_device = (null_device != INVALID_HANDLE_VALUE).then_some(null_device);
    let out = match log {
        true => standard(STD_ERROR_HANDLE),
        false => null_device,
    };
    super::crt::point(
        &started_with,
        null_device.unwrap_or(null_mut()),
        out.unwrap_or(null_mut()),
    );
    // After the runtimes, which set the standard handles to their own copies.
    // SAFETY: plain calls; a handle is live or null.
    unsafe {
        SetStdHandle(STD_INPUT_HANDLE, null_device.unwrap_or(null_mut()));
        SetStdHandle(STD_OUTPUT_HANDLE, out.unwrap_or(null_mut()));
        SetStdHandle(STD_ERROR_HANDLE, out.unwrap_or(null_mut()));
    }
    handed
}

/// Whether `handle` is an end of a pipe, as a channel is.
pub(crate) fn is_socket(handle: &Handle) -> bool {
    let handle = handle.as_raw_handle();
    // SAFETY: a live handle; nothing but whether the second call works is asked for.
    unsafe {
        GetFileType(handle) == FILE_TYPE_PIPE
            && GetNamedPipeInfo(handle, null_mut(), null_mut(), null_mut(), null_mut()) != 0
    }
}

/// Under Wine: whether `handle` is a Unix socket, as the control channel is. Wine shows a
/// socket or a FIFO it was handed as a file whose type is a pipe (`get_device_info` of Wine
/// 11.0's `ntdll`), but not as a named pipe: [`is_socket`] would say no. A console says no.
pub(crate) fn is_wine_socket(handle: &Handle) -> bool {
    // SAFETY: a live handle; only its type is asked for.
    let kind = unsafe { GetFileType(handle.as_raw_handle()) };
    eprintln!("meloet-plughost: the control channel is a file of type {kind} under Wine");
    kind == FILE_TYPE_PIPE
}

/// When a process began, in the 100 ns of a FILETIME.
fn began(process: HANDLE) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: four live FILETIMEs, which the call only writes.
    if unsafe { GetProcessTimes(process, created, exited, kernel, user) } == 0 {
        return None;
    }
    Some(u64::from(times[0].dwHighDateTime) << 32 | u64::from(times[0].dwLowDateTime))
}

pub(crate) fn end_now() -> ! {
    // SAFETY: ends this process at once, without running what its libraries registered for
    // the end.
    unsafe { TerminateProcess(GetCurrentProcess(), 0) };
    std::process::abort()
}

/// Ends this process when the process `parent` ends, watched by a thread of its own; at once
/// when it is gone already, or when the id is by now that of a process younger than this one.
pub(crate) fn die_with_parent(parent: Option<u32>) {
    let Some(parent) = parent else {
        return;
    };
    let rights = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
    let Ok(process) = open_process(parent, rights) else {
        end_now()
    };
    // SAFETY: the pseudo handle of this process.
    let mine = began(unsafe { GetCurrentProcess() });
    if let (Some(theirs), Some(mine)) = (began(process.as_raw_handle()), mine)
        && theirs > mine
    {
        end_now()
    }
    let watch = move || {
        // SAFETY: a live handle with the right to wait, owned by this thread.
        unsafe { WaitForSingleObject(process.as_raw_handle(), INFINITE) };
        end_now()
    };
    let _ = std::thread::Builder::new()
        .name("meloet-parent".into())
        .spawn(watch);
}
