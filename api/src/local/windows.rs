use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tessera_core::windows::{self, Access, succeeded, wide};
use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ,
    GENERIC_WRITE, INVALID_HANDLE_VALUE, SetLastError, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::{RevertToSelf, TOKEN_QUERY};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, ImpersonateNamedPipeClient, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentThread, INFINITE, OpenThreadToken, WaitForSingleObject};

use super::Reach;

const PREFIX: &str = r"\\.\pipe\";
const BUFFER: u32 = 64 * 1024;
const BUSY: Duration = Duration::from_secs(5);

pub fn default_socket() -> PathBuf {
    address("tessera")
}

pub fn default_state() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("Tessera")
}

pub fn desktop_address() -> PathBuf {
    address("tessera-desktop")
}

fn address(name: &str) -> PathBuf {
    windows::user_sid().map(|user| PathBuf::from(format!("{PREFIX}{name}-{user}"))).unwrap_or_default()
}

fn pipe_name(path: &Path) -> io::Result<Vec<u16>> {
    let text = path.to_string_lossy();
    if text.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Windows did not say which user runs this program"));
    }
    if text.starts_with(PREFIX) {
        return Ok(wide(path));
    }
    let name: String = text.chars().map(|letter| if letter.is_alphanumeric() { letter } else { '-' }).collect();
    Ok(wide(format!("{PREFIX}tessera-{name}")))
}

fn is(error: &io::Error, code: u32) -> bool {
    error.raw_os_error() == Some(code as i32)
}

fn millis(timeout: Option<Duration>) -> u32 {
    timeout.map_or(INFINITE, |timeout| u32::try_from(timeout.as_millis()).unwrap_or(INFINITE - 1).clamp(1, INFINITE - 1))
}

fn overlapped(handle: &OwnedHandle, wait: u32, start: impl FnOnce(*mut OVERLAPPED) -> i32) -> io::Result<usize> {
    let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    let event = unsafe { OwnedHandle::from_raw_handle(event) };
    let mut operation = OVERLAPPED { hEvent: event.as_raw_handle(), ..Default::default() };
    if let Err(error) = succeeded(start(&mut operation))
        && !is(&error, ERROR_IO_PENDING)
    {
        return Err(error);
    }
    if unsafe { WaitForSingleObject(event.as_raw_handle(), wait) } == WAIT_TIMEOUT {
        unsafe { CancelIoEx(handle.as_raw_handle(), &operation) };
    }
    let mut moved = 0;
    match succeeded(unsafe { GetOverlappedResult(handle.as_raw_handle(), &operation, &mut moved, 1) }) {
        Ok(()) => Ok(moved as usize),
        Err(error) if is(&error, ERROR_OPERATION_ABORTED) => Err(io::ErrorKind::TimedOut.into()),
        Err(error) => Err(error),
    }
}

struct Pipe {
    handle: OwnedHandle,
    accepted: bool,
    read_wait: AtomicU32,
    write_wait: AtomicU32,
    closed: AtomicBool,
}

impl Pipe {
    fn run(&self, wait: u32, start: impl FnOnce(*mut OVERLAPPED) -> i32) -> io::Result<usize> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(io::Error::from_raw_os_error(ERROR_BROKEN_PIPE as i32));
        }
        let moved = overlapped(&self.handle, wait, |operation| {
            let started = start(operation);
            let error = io::Error::last_os_error();
            if started == 0 && is(&error, ERROR_IO_PENDING) && self.closed.load(Ordering::SeqCst) {
                unsafe { CancelIoEx(self.handle.as_raw_handle(), operation) };
                unsafe { SetLastError(ERROR_IO_PENDING) };
            }
            started
        });
        match moved {
            Err(error) if error.kind() == io::ErrorKind::TimedOut && self.closed.load(Ordering::SeqCst) => Err(io::Error::from_raw_os_error(ERROR_BROKEN_PIPE as i32)),
            moved => moved,
        }
    }
}

pub struct Stream {
    pipe: Arc<Pipe>,
}

impl Stream {
    fn new(handle: OwnedHandle, accepted: bool) -> Self {
        Self { pipe: Arc::new(Pipe { handle, accepted, read_wait: AtomicU32::new(INFINITE), write_wait: AtomicU32::new(INFINITE), closed: AtomicBool::new(false) }) }
    }

    pub fn connect(path: impl AsRef<Path>) -> io::Result<Self> {
        let handle = open(&pipe_name(path.as_ref())?)?;
        if User(windows::owner(&handle)?) != User::current()? {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "another user serves this address"));
        }
        Ok(Self::new(handle, false))
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self { pipe: self.pipe.clone() })
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.pipe.read_wait.store(millis(timeout), Ordering::Relaxed);
        Ok(())
    }

    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.pipe.write_wait.store(millis(timeout), Ordering::Relaxed);
        Ok(())
    }

    pub fn shutdown(&self, _: Shutdown) -> io::Result<()> {
        self.pipe.closed.store(true, Ordering::SeqCst);
        unsafe { CancelIoEx(self.pipe.handle.as_raw_handle(), ptr::null()) };
        Ok(())
    }
}

fn open(name: &[u16]) -> io::Result<OwnedHandle> {
    let started = Instant::now();
    loop {
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                ptr::null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            return Ok(unsafe { OwnedHandle::from_raw_handle(handle) });
        }
        let error = io::Error::last_os_error();
        if !is(&error, ERROR_PIPE_BUSY) || started.elapsed() > BUSY {
            return Err(error);
        }
        unsafe { WaitNamedPipeW(name.as_ptr(), 500) };
    }
}

impl Read for &Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let read = self.pipe.run(self.pipe.read_wait.load(Ordering::Relaxed), |operation| unsafe {
            ReadFile(self.pipe.handle.as_raw_handle(), buffer.as_mut_ptr(), length, ptr::null_mut(), operation)
        });
        match read {
            Err(error) if is(&error, ERROR_BROKEN_PIPE) || is(&error, ERROR_PIPE_NOT_CONNECTED) => Ok(0),
            read => read,
        }
    }
}

impl Write for &Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        self.pipe.run(self.pipe.write_wait.load(Ordering::Relaxed), |operation| unsafe {
            WriteFile(self.pipe.handle.as_raw_handle(), bytes.as_ptr(), length, ptr::null_mut(), operation)
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&*self).read(buffer)
    }
}

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User(String);

impl User {
    pub fn current() -> io::Result<Self> {
        windows::user_sid().map(Self)
    }
}

pub fn peer(stream: &Stream) -> io::Result<User> {
    if !stream.pipe.accepted {
        return windows::owner(&stream.pipe.handle).map(User);
    }
    succeeded(unsafe { ImpersonateNamedPipeClient(stream.pipe.handle.as_raw_handle()) })?;
    let mut token = ptr::null_mut();
    let opened = succeeded(unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut token) });
    if unsafe { RevertToSelf() } == 0 {
        std::process::abort();
    }
    opened?;
    windows::token_user(&unsafe { OwnedHandle::from_raw_handle(token) }).map(User)
}

pub struct Listener {
    name: Vec<u16>,
    access: Access,
    next: Mutex<OwnedHandle>,
}

impl Listener {
    pub fn bind(path: &Path, reach: Reach) -> io::Result<Self> {
        if reach != Reach::Owner {
            return Err(io::ErrorKind::Unsupported.into());
        }
        Self::with_access(pipe_name(path)?, Access::pipe()?)
    }

    fn with_access(name: Vec<u16>, access: Access) -> io::Result<Self> {
        let next = Mutex::new(instance(&name, &access, FILE_FLAG_FIRST_PIPE_INSTANCE)?);
        Ok(Self { name, access, next })
    }

    pub fn accept(&self) -> io::Result<Stream> {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            match overlapped(&next, INFINITE, |operation| unsafe { ConnectNamedPipe(next.as_raw_handle(), operation) }) {
                Ok(_) => break,
                Err(error) if is(&error, ERROR_PIPE_CONNECTED) => break,
                Err(error) if is(&error, ERROR_NO_DATA) => succeeded(unsafe { DisconnectNamedPipe(next.as_raw_handle()) })?,
                Err(error) => return Err(error),
            }
        }
        let following = instance(&self.name, &self.access, 0)?;
        Ok(Stream::new(std::mem::replace(&mut *next, following), true))
    }
}

fn instance(name: &[u16], access: &Access, first: u32) -> io::Result<OwnedHandle> {
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            &access.attributes(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::Security::{ImpersonateLoggedOnUser, LOGON32_LOGON_INTERACTIVE, LOGON32_PROVIDER_DEFAULT, LogonUserW};

    use super::*;

    fn as_other_user<T>(act: impl FnOnce() -> T) -> (T, User) {
        let name = std::env::var("TESSERA_OTHER_USER").expect("the name of a second local user");
        let password = std::env::var("TESSERA_OTHER_PASSWORD").expect("the password of that user");
        let mut token = ptr::null_mut();
        succeeded(unsafe {
            LogonUserW(wide(name).as_ptr(), wide(".").as_ptr(), wide(password).as_ptr(), LOGON32_LOGON_INTERACTIVE, LOGON32_PROVIDER_DEFAULT, &mut token)
        })
        .unwrap();
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        succeeded(unsafe { ImpersonateLoggedOnUser(token.as_raw_handle()) }).unwrap();
        let done = act();
        assert_ne!(unsafe { RevertToSelf() }, 0);
        (done, User(windows::token_user(&token).unwrap()))
    }

    #[test]
    #[ignore = "needs a second local user, the Windows workflow makes one"]
    fn another_user_is_stopped_by_the_pipe_and_again_by_the_peer_check() {
        let closed = pipe_name(Path::new("closed to others")).unwrap();
        let _listener = Listener::with_access(closed.clone(), Access::pipe().unwrap()).unwrap();
        let (refused, _) = as_other_user(|| open(&closed));
        assert!(is(&refused.unwrap_err(), ERROR_ACCESS_DENIED));

        let opened = pipe_name(Path::new("open to everyone")).unwrap();
        let everyone = Access::parse(&format!("O:{}D:P(A;;GA;;;WD)", windows::user_sid().unwrap())).unwrap();
        let listener = Listener::with_access(opened.clone(), everyone).unwrap();
        let (client, other) = as_other_user(|| open(&opened));
        let _client = client.unwrap();
        let stream = listener.accept().unwrap();
        assert_eq!(peer(&stream).unwrap(), other);
        assert_ne!(peer(&stream).unwrap(), User::current().unwrap());
    }

    #[test]
    fn an_unknown_user_gets_no_address_instead_of_a_shared_one() {
        assert!(Stream::connect("").is_err());
        assert!(Listener::bind(Path::new(""), Reach::Owner).is_err());
    }
}
