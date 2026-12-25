use std::io;

use tessera_core::windows::wide;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Tessera";

pub const ICON: &str = "";

pub fn program() -> String {
    std::env::current_exe().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn set(enabled: bool, program: &str, _icon: &str) -> io::Result<()> {
    set_in(KEY, enabled, program)
}

fn set_in(key: &str, enabled: bool, program: &str) -> io::Result<()> {
    let (key, name) = (wide(key), wide(NAME));
    let status = if enabled {
        let value = wide(format!("\"{program}\" --service"));
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32) }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
    };
    match status {
        ERROR_SUCCESS => Ok(()),
        ERROR_FILE_NOT_FOUND if !enabled => Ok(()),
        status => Err(io::Error::from_raw_os_error(status as i32)),
    }
}

#[cfg(test)]
mod tests {
    use std::ptr;

    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW};

    use super::*;

    fn value(key: &str) -> Option<String> {
        let mut buffer = [0u16; 512];
        let mut size = size_of_val(&buffer) as u32;
        let status = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(NAME).as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), buffer.as_mut_ptr().cast(), &mut size)
        };
        (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..size as usize / 2 - 1]))
    }

    #[test]
    fn login_starts_the_quoted_program_quietly_until_it_is_turned_off() {
        let key = format!(r"Software\Tessera test {}", std::process::id());
        set_in(&key, false, "").unwrap();
        set_in(&key, true, r"C:\Program Files\Tessera\tessera-desktop.exe").unwrap();
        assert_eq!(value(&key).as_deref(), Some(r#""C:\Program Files\Tessera\tessera-desktop.exe" --service"#));
        set_in(&key, false, "").unwrap();
        assert_eq!(value(&key), None);
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&key).as_ptr()) };
    }
}
