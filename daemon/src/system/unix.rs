use std::io;
use std::path::{Path, PathBuf};

use tessera_api::local::Reach;
use tokio::signal::unix::{SignalKind, signal};

#[cfg(not(target_os = "macos"))]
pub const REACH: Reach = Reach::AnyUser;
#[cfg(target_os = "macos")]
pub const REACH: Reach = Reach::Owner;

#[cfg(not(target_os = "macos"))]
pub fn state_directory() -> PathBuf {
    PathBuf::from("/var/lib/tessera")
}

#[cfg(target_os = "macos")]
pub fn state_directory() -> PathBuf {
    tessera_api::home().join("vault.noindex")
}

pub fn create_state(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

pub fn harden() {
    unsafe {
        libc::umask(0o077);
        #[cfg(target_os = "linux")]
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
        #[cfg(all(target_os = "macos", not(debug_assertions)))]
        libc::ptrace(libc::PT_DENY_ATTACH, 0, std::ptr::null_mut(), 0);
        let limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        libc::setrlimit(libc::RLIMIT_CORE, &limit);
    }
}

#[cfg(target_os = "macos")]
pub fn host_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    if unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0 {
        return None;
    }
    let name = std::ffi::CStr::from_bytes_until_nul(&buffer).ok()?.to_string_lossy();
    Some(name.trim_end_matches(".local").to_owned()).filter(|name| !name.is_empty())
}

#[cfg(not(target_os = "macos"))]
pub fn host_name() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

pub async fn stopped() -> io::Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    Ok(())
}
