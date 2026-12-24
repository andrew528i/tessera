use std::io;
use std::path::{Path, PathBuf};

use tessera_api::local::Reach;
use tokio::signal::unix::{SignalKind, signal};

pub const REACH: Reach = Reach::AnyUser;

pub fn state_directory() -> PathBuf {
    PathBuf::from("/var/lib/tessera")
}

pub fn create_state(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

pub fn harden() {
    unsafe {
        libc::umask(0o077);
        #[cfg(target_os = "linux")]
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
        let limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        libc::setrlimit(libc::RLIMIT_CORE, &limit);
    }
}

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
