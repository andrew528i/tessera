use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::Path;

pub use std::os::unix::net::UnixStream as Stream;

use super::Reach;

#[cfg(target_os = "linux")]
pub fn default_socket() -> std::path::PathBuf {
    std::path::PathBuf::from("/run/tessera/tessera.sock")
}

#[cfg(target_os = "macos")]
pub fn home() -> std::path::PathBuf {
    std::env::var_os("TESSERA_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join("Library/Application Support/Tessera")))
        .unwrap_or_else(|| std::path::PathBuf::from("/var/empty/Tessera"))
}

#[cfg(target_os = "macos")]
pub fn default_socket() -> std::path::PathBuf {
    home().join("tessera.sock")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User(u32);

impl User {
    pub fn current() -> io::Result<Self> {
        Ok(Self(unsafe { libc::getuid() }))
    }

    pub fn named(user: &str) -> Result<Self, Box<dyn std::error::Error>> {
        if let Ok(uid) = user.parse() {
            return Ok(Self(uid));
        }
        let name = std::ffi::CString::new(user)?;
        let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
        let mut buffer = vec![0 as libc::c_char; 16 * 1024];
        let mut found = std::ptr::null_mut();
        let status = unsafe { libc::getpwnam_r(name.as_ptr(), &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found) };
        if status != 0 || found.is_null() {
            return Err(format!("no user named {user}").into());
        }
        Ok(Self(entry.pw_uid))
    }
}

pub struct Listener(UnixListener);

impl Listener {
    pub fn bind(path: &Path, reach: Reach) -> io::Result<Self> {
        let listener = match UnixListener::bind(path) {
            Err(error) if error.kind() == ErrorKind::AddrInUse && Stream::connect(path).is_err() => {
                std::fs::remove_file(path)?;
                UnixListener::bind(path)?
            }
            bound => bound?,
        };
        let mode = match reach {
            Reach::Owner => 0o600,
            Reach::AnyUser => 0o666,
        };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
        Ok(Self(listener))
    }

    pub fn accept(&self) -> io::Result<Stream> {
        self.0.accept().map(|(stream, _)| stream)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn peer(stream: &Stream) -> io::Result<User> {
    let mut credentials = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    if result != 0 || length as usize != std::mem::size_of::<libc::ucred>() {
        return Err(io::Error::last_os_error());
    }
    Ok(User(credentials.uid))
}

#[cfg(target_os = "macos")]
pub fn peer(stream: &Stream) -> io::Result<User> {
    let (mut uid, mut gid) = (0, 0);
    if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(User(uid))
}
