use std::io::Write;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr;

use tessera_api::local::{Stream, desktop_address};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

const SHELL: &str = "cmd.exe";

pub fn started_by(browser: impl Fn(&Path) -> bool) -> bool {
    let Some(parent) = parent(std::process::id()) else { return false };
    let Some(path) = program(parent) else { return false };
    if path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(SHELL)) {
        return self::parent(parent).and_then(program).is_some_and(|path| browser(&path));
    }
    browser(&path)
}

pub fn show_quick() -> Result<(), String> {
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    Stream::connect(desktop_address()).and_then(|mut desktop| desktop.write_all(b"quick\n")).map_err(|error| error.to_string())
}

fn parent(process: u32) -> Option<u32> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut found = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while found != 0 {
        if entry.th32ProcessID == process {
            return Some(entry.th32ParentProcessID);
        }
        found = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    None
}

fn program(process: u32) -> Option<PathBuf> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
    if ptr::eq(handle, ptr::null()) {
        return None;
    }
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut path = vec![0u16; 32 * 1024];
    let mut length = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle.as_raw_handle(), PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&path[..length as usize])))
}
