use tessera_api::local::Reach;

pub const REACH: Reach = Reach::Owner;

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
