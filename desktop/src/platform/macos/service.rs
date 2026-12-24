use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::cocoa;

const READY: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);
const RESTART_PAUSE: Duration = Duration::from_secs(1);
const QUICK_FAILURE: Duration = Duration::from_secs(5);
const TRIES: u32 = 5;

pub struct Service {
    child: Arc<Mutex<Option<Child>>>,
    stopping: Arc<AtomicBool>,
}

fn program() -> Option<PathBuf> {
    std::env::var_os("TESSERAD").map(PathBuf::from).or_else(|| Some(std::env::current_exe().ok()?.with_file_name("tesserad"))).filter(|path| path.is_file())
}

fn launch(program: &Path) -> std::io::Result<Child> {
    let mut command = Command::new(program);
    command.arg("--with-parent").arg("--owner").arg(unsafe { libc::getuid() }.to_string());
    if let Some(name) = cocoa::computer_name() {
        command.arg("--name").arg(name);
    }
    command.stdin(Stdio::piped()).stdout(Stdio::null()).spawn()
}

fn answers() -> bool {
    UnixStream::connect(tessera_api::default_socket()).is_ok()
}

impl Service {
    pub fn start() -> Result<Self, String> {
        let program = program().ok_or("The Tessera service is missing from the application")?;
        let mut first = launch(&program).map_err(|error| format!("Cannot start the Tessera service: {error}"))?;
        let started = Instant::now();
        while !answers() {
            if let Ok(Some(status)) = first.try_wait() {
                return Err(format!("The Tessera service ended at once: {status}"));
            }
            if started.elapsed() > READY {
                return Err("The Tessera service did not answer".to_owned());
            }
            thread::sleep(POLL);
        }
        let service = Self { child: Arc::new(Mutex::new(Some(first))), stopping: Arc::default() };
        service.watch(program);
        Ok(service)
    }

    fn watch(&self, program: PathBuf) {
        let (child, stopping) = (self.child.clone(), self.stopping.clone());
        thread::spawn(move || {
            let (mut started, mut failures) = (Instant::now(), 0);
            while !stopping.load(Ordering::SeqCst) {
                thread::sleep(RESTART_PAUSE);
                let mut running = child.lock().unwrap_or_else(PoisonError::into_inner);
                let ended = running.as_mut().is_none_or(|child| !matches!(child.try_wait(), Ok(None)));
                if !ended || stopping.load(Ordering::SeqCst) {
                    continue;
                }
                failures = if started.elapsed() < QUICK_FAILURE { failures + 1 } else { 0 };
                if failures >= TRIES {
                    eprintln!("The Tessera service keeps ending, it is not started again");
                    return;
                }
                eprintln!("The Tessera service ended, starting it again");
                started = Instant::now();
                *running = launch(&program).map_err(|error| eprintln!("Cannot start the Tessera service: {error}")).ok();
            }
        });
    }

    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(mut child) = self.child.lock().unwrap_or_else(PoisonError::into_inner).take() {
            drop(child.stdin.take());
            let _ = child.wait();
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}
