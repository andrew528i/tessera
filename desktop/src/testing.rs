use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::client::Client;
use crate::controller::Clock;

pub const MASTER: &str = "correct horse battery";
const ATTEMPTS: usize = 3;

pub struct Daemon {
    pub socket: PathBuf,
    process: Child,
    managed: bool,
    _directory: TempDir,
}

impl Daemon {
    pub fn start() -> Self {
        Self::initialized(true)
    }

    pub fn start_unmanaged() -> Self {
        Self::initialized(false)
    }

    pub fn empty() -> Self {
        Self::launched(true)
    }

    fn initialized(managed: bool) -> Self {
        let daemon = Self::launched(managed);
        assert!(daemon.request(&[json!({ "op": "init", "password": MASTER })]).get("ok").is_some());
        daemon
    }

    fn launched(managed: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let socket = directory.path().join("tessera.sock");
        let process = (0..ATTEMPTS)
            .find_map(|_| Self::launch(&directory, &socket, managed))
            .unwrap_or_else(|| panic!("tesserad did not start in {ATTEMPTS} attempts"));
        Self { socket, process, managed, _directory: directory }
    }

    fn launch(directory: &TempDir, socket: &Path, managed: bool) -> Option<Child> {
        let binary = std::env::var_os("TESSERAD").unwrap_or_else(|| "tesserad".into());
        let mut command = Command::new(&binary);
        command
            .arg("--state")
            .arg(directory.path().join("state"))
            .arg("--socket")
            .arg(socket)
            .arg("--owner")
            .arg(directory.path().metadata().unwrap().uid().to_string());
        if managed {
            let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            command.arg("--listen").arg(format!("127.0.0.1:{port}")).arg("--advertise").arg("127.0.0.1");
        }
        let mut process = command
            .stdout(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| panic!("the tests need tesserad, set TESSERAD or put it on PATH ({}: {error})", binary.to_string_lossy()));
        let deadline = Instant::now() + Duration::from_secs(20);
        while UnixStream::connect(socket).is_err() {
            if process.try_wait().unwrap().is_some() {
                return None;
            }
            assert!(Instant::now() < deadline, "tesserad did not start");
            thread::sleep(Duration::from_millis(20));
        }
        Some(process)
    }

    pub fn request(&self, requests: &[Value]) -> Value {
        let stream = UnixStream::connect(&self.socket).unwrap();
        let mut writer = stream.try_clone().unwrap();
        let mut reader = BufReader::new(stream);
        let mut reply = Value::Null;
        for request in requests {
            writer.write_all(format!("{request}\n").as_bytes()).unwrap();
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            reply = serde_json::from_str(&line).unwrap();
        }
        reply
    }

    pub fn unlocked(&self, requests: &[Value]) -> Value {
        let mut all = vec![json!({ "op": "unlock", "password": MASTER })];
        all.extend_from_slice(requests);
        self.request(&all)
    }

    pub fn client(&self) -> Client {
        let client = Client::new(&self.socket);
        client.unlock(MASTER).unwrap();
        client
    }

    pub fn state(&self) -> PathBuf {
        self._directory.path().join("state")
    }

    pub fn restart(&mut self) {
        self.kill();
        self.process = (0..ATTEMPTS)
            .find_map(|_| Self::launch(&self._directory, &self.socket, self.managed))
            .unwrap_or_else(|| panic!("tesserad did not start again in {ATTEMPTS} attempts"));
    }

    pub fn silent_peer(&self, name: &str) -> TcpListener {
        let mut other = Self::empty();
        let invited = self.unlocked(&[json!({ "op": "invite", "name": name })]);
        let paired = other.request(&[json!({ "op": "pair", "link": invited["ok"]["link"], "name": name })]);
        assert!(paired.get("ok").is_some(), "{paired}");
        let deadline = Instant::now() + Duration::from_secs(20);
        let address = loop {
            let devices = self.unlocked(&[json!({ "op": "devices" })]);
            let known = devices["ok"].as_array().and_then(|devices| devices.iter().find(|device| device["name"] == name)).and_then(|device| device["addresses"][0].as_str().map(str::to_owned));
            if let Some(address) = known {
                break address;
            }
            assert!(Instant::now() < deadline, "the address of {name} never came");
            thread::sleep(Duration::from_millis(100));
        };
        other.kill();
        TcpListener::bind(address).unwrap()
    }

    pub fn kill(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.kill();
    }
}

#[derive(Clone, Default)]
pub struct FakeClock {
    pub wall: Arc<Mutex<f64>>,
    pub uptime: Arc<Mutex<Duration>>,
}

impl FakeClock {
    pub fn at(wall: f64) -> Self {
        let clock = Self::default();
        *clock.wall.lock().unwrap() = wall;
        clock
    }

    pub fn pass(&self, duration: Duration) {
        *self.uptime.lock().unwrap() += duration;
        *self.wall.lock().unwrap() += duration.as_secs_f64();
    }
}

impl Clock for FakeClock {
    fn wall(&self) -> f64 {
        *self.wall.lock().unwrap()
    }

    fn uptime(&self) -> Duration {
        *self.uptime.lock().unwrap()
    }
}
