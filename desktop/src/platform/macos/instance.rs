use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use crate::platform::{Event, Sink};

const ANSWER: Duration = Duration::from_secs(5);
const LONGEST: u64 = 64 * 1024;

fn socket() -> PathBuf {
    tessera_api::home().join("desktop.sock")
}

pub fn prepare_home() -> std::io::Result<()> {
    let home = tessera_api::home();
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&home)?;
    fs::set_permissions(&home, fs::Permissions::from_mode(0o700))
}

pub fn ask(request: &str) -> std::io::Result<()> {
    let mut stream = UnixStream::connect(socket())?;
    stream.set_read_timeout(Some(ANSWER))?;
    stream.write_all(request.replace('\n', " ").as_bytes())?;
    stream.write_all(b"\n")?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    if answer.trim() == "ok" { Ok(()) } else { Err(std::io::Error::other("the running Tessera refused the request")) }
}

fn event(line: &str) -> Option<Event> {
    let (name, value) = line.split_once('\t').unwrap_or((line, ""));
    match (name, value) {
        ("show", "") => Some(Event::Show),
        ("quick", "") => Some(Event::Quick),
        ("close", "") => Some(Event::Close),
        ("quit", "") => Some(Event::Quit),
        ("open", "") => Some(Event::Open(String::new())),
        ("openFile", path) if !path.is_empty() => Some(Event::OpenFile(path.to_owned())),
        ("importTotp", uri) if !uri.is_empty() => Some(Event::ImportTotp(uri.to_owned())),
        _ => None,
    }
}

fn ours(stream: &UnixStream) -> bool {
    let (mut uid, mut gid) = (0, 0);
    unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) == 0 && uid == libc::getuid() }
}

fn serve(stream: UnixStream, sink: &Sink) -> std::io::Result<()> {
    stream.set_read_timeout(Some(ANSWER))?;
    let mut line = String::new();
    BufReader::new((&stream).take(LONGEST)).read_line(&mut line)?;
    let line = line.trim_end_matches('\n');
    if line == "ping" {
        return (&stream).write_all(b"ok\n");
    }
    match event(line) {
        Some(event) => {
            sink(event);
            (&stream).write_all(b"ok\n")
        }
        None => (&stream).write_all(b"unknown\n"),
    }
}

pub struct Instance {
    _lock: File,
}

impl Instance {
    pub fn take(sink: Sink) -> Result<Self, String> {
        prepare_home().map_err(|error| format!("Cannot prepare the folder of Tessera: {error}"))?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(tessera_api::home().join("desktop.lock"))
            .map_err(|error| format!("Cannot open the lock of Tessera: {error}"))?;
        lock.try_lock().map_err(|_| "Another Tessera already runs".to_owned())?;
        let path = socket();
        let _ = fs::remove_file(&path);
        let listener = UnixListener::bind(&path).map_err(|error| format!("Cannot listen on {}: {error}", path.display()))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(|error| error.to_string())?;
        thread::spawn(move || {
            for stream in listener.incoming().flatten().filter(ours) {
                let sink = sink.clone();
                thread::spawn(move || {
                    if let Err(error) = serve(stream, &sink) {
                        eprintln!("A request to the running Tessera failed: {error}");
                    }
                });
            }
        });
        Ok(Self { _lock: lock })
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = fs::remove_file(socket());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_read_whole_and_unknown_ones_are_refused() {
        assert!(matches!(event("quick"), Some(Event::Quick)));
        assert!(matches!(event("openFile\t/tmp/My vault.tessera"), Some(Event::OpenFile(path)) if path == "/tmp/My vault.tessera"));
        assert!(event("openFile").is_none());
        assert!(event("quick\tnow").is_none());
        assert!(event("").is_none());
    }
}
