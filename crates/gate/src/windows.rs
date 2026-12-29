//! The few Windows calls the gate needs. Called directly rather than through tools like
//! tasklist, which are slow to start exactly when the PC is short of memory.
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
};

use crate::rules::Process;

/// Closes the handle when dropped.
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: only made from handles that a successful call gave us to close.
        unsafe { CloseHandle(self.0) };
    }
}

pub fn processes() -> io::Result<Vec<Process>> {
    // SAFETY: `entry` is a valid PROCESSENTRY32W with its size set, as these calls need.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = Handle(snapshot);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

        let mut found = Vec::new();
        let mut more = Process32FirstW(snapshot.0, &mut entry);
        while more != 0 {
            let name = entry.szExeFile;
            let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            found.push(Process {
                pid: entry.th32ProcessID,
                name: String::from_utf16_lossy(&name[..end]),
            });
            more = Process32NextW(snapshot.0, &mut entry);
        }
        Ok(found)
    }
}

pub fn close(pid: u32) -> io::Result<()> {
    // SAFETY: plain calls; the handle is checked before use.
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        let process = Handle(process);
        if TerminateProcess(process.0, 1) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Show a message box without waiting for it. Does nothing while one is still open, so
/// relaunching a game doesn't pile them up.
pub fn notify(text: String) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (text, title) = (wide(&text), wide("Bulletin Board"));
        // SAFETY: both strings end in a zero and outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
            )
        };
        OPEN.store(false, Ordering::Release);
    });
}

/// Free memory in MB, for the log.
pub fn free_memory_mb() -> Option<u64> {
    // SAFETY: `status` is a valid MEMORYSTATUSEX with its size set, as the call needs.
    unsafe {
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut status) != 0).then_some(status.ullAvailPhys / 1024 / 1024)
    }
}
