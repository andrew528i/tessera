use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use tessera_api::local::Stream;
use tessera_core::windows::succeeded;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const PROGRAM: &str = "tesserad.exe";
const START: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(50);

pub struct Daemon {
    _child: Child,
    _job: OwnedHandle,
}

impl Daemon {
    pub fn start() -> io::Result<Option<Self>> {
        let address = tessera_api::default_socket();
        if std::env::var_os("TESSERA_SOCKET").is_some() || Stream::connect(&address).is_ok() {
            return Ok(None);
        }
        let program = std::env::current_exe()?.with_file_name(PROGRAM);
        let job = job()?;
        let mut child = Command::new(program).arg("--with-parent").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn()?;
        succeeded(unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) })?;
        let started = Instant::now();
        while Stream::connect(&address).is_err() {
            if let Some(status) = child.try_wait()? {
                return Err(io::Error::other(format!("{PROGRAM} ended with {status}")));
            }
            if started.elapsed() > START {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(POLL);
        }
        Ok(Some(Self { _child: child, _job: job }))
    }
}

fn job() -> io::Result<OwnedHandle> {
    let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    let job = unsafe { OwnedHandle::from_raw_handle(job) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    succeeded(unsafe {
        SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, ptr::from_ref(&limits).cast(), size_of_val(&limits) as u32)
    })?;
    Ok(job)
}
