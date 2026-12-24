use std::io;
use std::ptr;
use std::thread;
use std::time::Duration;

use tessera_core::windows::{succeeded, wide};
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use zeroize::Zeroizing;

const PRIVATE: [&str; 3] = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
const TRIES: u32 = 10;

pub struct Copied {
    sequence: u32,
}

struct Open;

impl Open {
    fn new() -> io::Result<Self> {
        for _ in 1..TRIES {
            if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                return Ok(Self);
            }
            thread::sleep(Duration::from_millis(20));
        }
        succeeded(unsafe { OpenClipboard(ptr::null_mut()) }).map(|()| Self)
    }

    fn put(&self, format: u32, bytes: &[u8]) -> io::Result<()> {
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            let target = GlobalLock(memory);
            if target.is_null() {
                return Err(io::Error::last_os_error());
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast(), bytes.len());
            GlobalUnlock(memory);
            if SetClipboardData(format, memory).is_null() {
                let error = io::Error::last_os_error();
                GlobalFree(memory);
                return Err(error);
            }
        }
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

fn put(value: &str) -> io::Result<()> {
    let text = Zeroizing::new(wide(value));
    let bytes = Zeroizing::new(text.iter().flat_map(|unit| unit.to_le_bytes()).collect::<Vec<u8>>());
    let clipboard = Open::new()?;
    succeeded(unsafe { EmptyClipboard() })?;
    for name in PRIVATE {
        clipboard.put(unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) }, &0u32.to_le_bytes())?;
    }
    clipboard.put(u32::from(CF_UNICODETEXT), &bytes)
}

impl Copied {
    pub fn copy(value: &str) -> Result<Self, String> {
        put(value).map_err(|error| error.to_string())?;
        Ok(Self { sequence: unsafe { GetClipboardSequenceNumber() } })
    }

    pub fn is_ours(&self) -> bool {
        unsafe { GetClipboardSequenceNumber() == self.sequence }
    }

    pub fn clear(self) {
        if let Ok(_clipboard) = Open::new() {
            unsafe { EmptyClipboard() };
        }
    }
}
