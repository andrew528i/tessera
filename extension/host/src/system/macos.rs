use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use tessera_api::local::Stream;

const APP: &str = "dev.panzer.tessera.Desktop";
const ARC: &str = "Arc.app/Contents/MacOS/Arc";
const START_WAIT: Duration = Duration::from_secs(10);

pub fn started_by(browser: impl Fn(&Path) -> bool) -> bool {
    parent_program().is_some_and(|path| browser(&path) || path.ends_with(ARC))
}

fn parent_program() -> Option<PathBuf> {
    let parent = i32::try_from(std::os::unix::process::parent_id()).ok()?;
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length = unsafe { libc::proc_pidpath(parent, path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(usize::try_from(length).ok().filter(|length| *length > 0)?);
    Some(PathBuf::from(std::ffi::OsString::from_vec(path)))
}

fn ask_quick() -> std::io::Result<()> {
    let mut stream = Stream::connect(tessera_api::home().join("desktop.sock"))?;
    stream.set_read_timeout(Some(START_WAIT))?;
    stream.write_all(b"quick\n")?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    if answer.trim() == "ok" { Ok(()) } else { Err(std::io::Error::other("Tessera Desktop refused the request")) }
}

pub fn let_desktop_come_forward() {}

pub fn show_quick() -> Result<(), String> {
    if ask_quick().is_ok() {
        return Ok(());
    }
    let started = Command::new("/usr/bin/open").args(["-g", "-b", APP, "--args", "--service"]).status().is_ok_and(|status| status.success());
    let deadline = Instant::now() + START_WAIT;
    while started && Instant::now() < deadline {
        if ask_quick().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("it did not answer".to_owned())
}
