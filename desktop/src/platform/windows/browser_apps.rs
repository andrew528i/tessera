use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, io, ptr};

use tessera_core::windows::wide;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};

use crate::extension::{Engine, Place};

const REGISTERED: &str = r"Software\Clients\StartMenuInternet";
const LONGEST: usize = 1024;
const KNOWN: [(&str, Engine, &str, &str, &str); 7] = [
    ("Firefox", Engine::Firefox, "APPDATA", r"Mozilla\Firefox\Profiles", "firefox.exe"),
    ("LibreWolf", Engine::Firefox, "APPDATA", r"librewolf\Profiles", "librewolf.exe"),
    ("Brave", Engine::Chromium, "LOCALAPPDATA", r"BraveSoftware\Brave-Browser\User Data", "brave.exe"),
    ("Chrome", Engine::Chromium, "LOCALAPPDATA", r"Google\Chrome\User Data", "chrome.exe"),
    ("Chromium", Engine::Chromium, "LOCALAPPDATA", r"Chromium\User Data", "chromium.exe"),
    ("Edge", Engine::Chromium, "LOCALAPPDATA", r"Microsoft\Edge\User Data", "msedge.exe"),
    ("Vivaldi", Engine::Chromium, "LOCALAPPDATA", r"Vivaldi\User Data", "vivaldi.exe"),
];

pub fn places() -> Vec<Place> {
    let programs = programs();
    KNOWN
        .iter()
        .map(|(name, engine, base, profiles, program)| Place {
            name,
            engine: *engine,
            profiles: env::var_os(base).map(|base| PathBuf::from(base).join(profiles)).into_iter().collect(),
            program: programs.iter().find(|path| path.file_name().is_some_and(|file| file.eq_ignore_ascii_case(program))).cloned(),
            apart: None,
        })
        .collect()
}

pub fn connect() {}

pub fn shipped() -> Option<PathBuf> {
    Some(env::current_exe().ok()?.parent()?.to_owned())
}

pub fn open(program: &Path, file: &Path) -> io::Result<()> {
    Command::new(program).arg(file).spawn().map(drop)
}

fn programs() -> Vec<PathBuf> {
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .flat_map(|root| names(root).into_iter().filter_map(move |name| command(root, &name)))
        .map(|command| PathBuf::from(program_of(&command)))
        .filter(|program| program.is_file())
        .collect()
}

fn program_of(command: &str) -> &str {
    match command.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default(),
        None => command.trim(),
    }
}

fn names(root: HKEY) -> Vec<String> {
    let mut key = ptr::null_mut();
    if unsafe { RegOpenKeyExW(root, wide(REGISTERED).as_ptr(), 0, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let names = (0..)
        .map_while(|index| {
            let mut name = [0u16; 256];
            let mut size = name.len() as u32;
            let status = unsafe { RegEnumKeyExW(key, index, name.as_mut_ptr(), &mut size, ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) };
            (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&name[..size as usize]))
        })
        .collect();
    unsafe { RegCloseKey(key) };
    names
}

fn command(root: HKEY, name: &str) -> Option<String> {
    let mut command = vec![0u16; LONGEST];
    let mut size = (command.len() * 2) as u32;
    let key = wide(format!(r"{REGISTERED}\{name}\shell\open\command"));
    let status = unsafe { RegGetValueW(root, key.as_ptr(), ptr::null(), RRF_RT_REG_SZ, ptr::null_mut(), command.as_mut_ptr().cast(), &mut size) };
    (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&command[..(size as usize / 2).saturating_sub(1)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_read_from_its_registered_command() {
        assert_eq!(program_of(r#""C:\Program Files\Mozilla Firefox\firefox.exe""#), r"C:\Program Files\Mozilla Firefox\firefox.exe");
        assert_eq!(program_of(r#""C:\a b\brave.exe" --flag"#), r"C:\a b\brave.exe");
        assert_eq!(program_of(r"C:\Browser\chrome.exe"), r"C:\Browser\chrome.exe");
    }
}
