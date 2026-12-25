use std::io::{BufRead, BufReader, Write};
use std::thread;
use std::time::Duration;

use tessera_api::local::{Listener, Reach, Stream, User, desktop_address, peer};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::target;
use crate::platform::{Event, Sink, guard};

const PATIENCE: Duration = Duration::from_secs(5);
const DONE: &str = "ok";

pub fn running() -> bool {
    guard::check("the running Desktop").is_ok() && Stream::connect(desktop_address()).is_ok()
}

pub fn send(command: &str, value: &str) -> std::io::Result<()> {
    guard::check("the running Desktop").map_err(std::io::Error::other)?;
    let stream = Stream::connect(desktop_address())?;
    stream.set_read_timeout(Some(PATIENCE))?;
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    (&stream).write_all(format!("{command} {value}\n").as_bytes())?;
    let mut answer = String::new();
    BufReader::new(&stream).read_line(&mut answer)?;
    if answer.trim_end() == DONE { Ok(()) } else { Err(std::io::ErrorKind::InvalidData.into()) }
}

fn event(line: &str) -> Option<Event> {
    let (command, value) = line.trim_end().split_once(' ').unwrap_or((line.trim_end(), ""));
    Some(match command {
        "show" => Event::Show,
        "quick" => Event::Quick,
        "quit" => Event::Quit,
        "open" => Event::Open(String::new()),
        "file" if !value.is_empty() => Event::OpenFile(value.to_owned()),
        "totp" if !value.is_empty() => Event::ImportTotp(value.to_owned()),
        _ => return None,
    })
}

pub fn serve(sink: Sink) -> std::io::Result<()> {
    let listener = Listener::bind(&desktop_address(), Reach::Owner)?;
    let owner = User::current()?;
    thread::spawn(move || {
        loop {
            let Ok(stream) = listener.accept() else { continue };
            if !peer(&stream).is_ok_and(|user| user == owner) || stream.set_read_timeout(Some(PATIENCE)).is_err() {
                continue;
            }
            let sink = sink.clone();
            thread::spawn(move || {
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_ok()
                    && let Some(event) = event(&line)
                {
                    if let Some(target) = target::report() {
                        sink(target);
                    }
                    sink(event);
                    let _ = (&stream).write_all(format!("{DONE}\n").as_bytes());
                }
            });
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_from_a_second_start_keep_spaces_in_paths() {
        assert!(matches!(event("quick\n"), Some(Event::Quick)));
        assert!(matches!(event("open \n"), Some(Event::Open(token)) if token.is_empty()));
        assert!(matches!(event("file C:\\My files\\a b.csv\r\n"), Some(Event::OpenFile(path)) if path == "C:\\My files\\a b.csv"));
        assert!(event("file \n").is_none());
        assert!(event("format C:\n").is_none());
    }
}
