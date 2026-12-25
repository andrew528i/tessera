use std::io;
use std::path::Path;
use std::ptr;

use tessera_api::local::Reach;
use tessera_core::files;
use tessera_core::windows::wide;
use tokio::signal::windows::{ctrl_c, ctrl_close, ctrl_logoff, ctrl_shutdown};
use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
use windows_sys::Win32::System::ErrorReporting::{WER_FAULT_REPORTING_FLAG_NOHEAP, WerSetFlags};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RegCloseKey, RegEnumValueW, RegGetValueW, RegOpenKeyExW};
use windows_sys::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};

pub const REACH: Reach = Reach::Owner;
const FIREWALL: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy";
const PROFILES: [&str; 3] = ["DomainProfile", "StandardProfile", "PublicProfile"];
const LONGEST_RULE: usize = 16 * 1024;

pub fn create_state(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    files::create_private_directory(path)
}

pub fn harden() {
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP);
    }
}

pub fn host_name() -> Option<String> {
    let mut length = 0;
    unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, ptr::null_mut(), &mut length) };
    let mut name = vec![0u16; length as usize];
    let read = unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, name.as_mut_ptr(), &mut length) };
    name.truncate(if read == 0 { 0 } else { length as usize });
    (!name.is_empty()).then(|| String::from_utf16_lossy(&name))
}

pub fn network_permission() -> Option<&'static str> {
    if !PROFILES.iter().any(|profile| firewall_guards(profile)) {
        return None;
    }
    let program = std::env::current_exe().ok()?;
    match crate::firewall::permission(firewall_rules(), &program.to_string_lossy()) {
        Some(true) => None,
        Some(false) => Some("blocked"),
        None => Some("asks"),
    }
}

fn firewall_guards(profile: &str) -> bool {
    let (mut enabled, mut size) = (0u32, size_of::<u32>() as u32);
    let (key, name) = (wide(format!(r"{FIREWALL}\{profile}")), wide("EnableFirewall"));
    let status = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, ptr::null_mut(), ptr::from_mut(&mut enabled).cast(), &mut size) };
    status == ERROR_SUCCESS && enabled != 0
}

fn firewall_rules() -> Vec<String> {
    let mut key = ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide(format!(r"{FIREWALL}\FirewallRules")).as_ptr(), 0, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let (mut name, mut rule) = (vec![0u16; LONGEST_RULE], vec![0u16; LONGEST_RULE]);
    let rules = (0..)
        .map_while(|index| {
            let (mut name_length, mut size) = (name.len() as u32, (rule.len() * 2) as u32);
            let status = unsafe { RegEnumValueW(key, index, name.as_mut_ptr(), &mut name_length, ptr::null(), ptr::null_mut(), rule.as_mut_ptr().cast(), &mut size) };
            (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&rule[..size as usize / 2]).trim_end_matches('\0').to_owned())
        })
        .collect();
    unsafe { RegCloseKey(key) };
    rules
}

pub async fn stopped() -> io::Result<()> {
    let (mut interrupt, mut close, mut logoff, mut shutdown) = (ctrl_c()?, ctrl_close()?, ctrl_logoff()?, ctrl_shutdown()?);
    tokio::select! {
        _ = interrupt.recv() => {}
        _ = close.recv() => {}
        _ = logoff.recv() => {}
        _ = shutdown.recv() => {}
    }
    Ok(())
}
