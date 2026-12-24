use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;

pub const SOCKET_MODE: u32 = 0o600;

pub fn harden() {
    unsafe {
        libc::umask(0o077);
        #[cfg(not(debug_assertions))]
        libc::ptrace(libc::PT_DENY_ATTACH, 0, std::ptr::null_mut(), 0);
        let limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        libc::setrlimit(libc::RLIMIT_CORE, &limit);
    }
}

pub fn host_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    if unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0 {
        return None;
    }
    let name = std::ffi::CStr::from_bytes_until_nul(&buffer).ok()?.to_string_lossy();
    Some(name.trim_end_matches(".local").to_owned()).filter(|name| !name.is_empty())
}

pub fn peer_uid(stream: &UnixStream) -> Option<u32> {
    let (mut uid, mut gid) = (0, 0);
    (unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } == 0).then_some(uid)
}
