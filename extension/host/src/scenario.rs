use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::message::{self, Command, Reply};

const MASTER: &str = "correct horse battery";
const HIDDEN: &str = "another battery staple";
const BROKEN: &str = "the extension broke a rule, the chain is above";
const SLICE_SECONDS: u64 = 300;
const SLICE_SEEDS: u64 = 1_000_000;

struct Daemon {
    socket: PathBuf,
    process: Child,
    _directory: TempDir,
}

impl Daemon {
    fn start() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let socket = directory.path().join("tessera.sock");
        let binary = std::env::var_os("TESSERAD").unwrap_or_else(|| "tesserad".into());
        let process = Process::new(&binary)
            .arg("--state")
            .arg(directory.path().join("state"))
            .arg("--socket")
            .arg(&socket)
            .arg("--owner")
            .arg(directory.path().metadata().unwrap().uid().to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| panic!("the scenario needs tesserad, set TESSERAD or put it on PATH ({}: {error})", binary.to_string_lossy()));
        let mut daemon = Self { socket, process, _directory: directory };
        let deadline = Instant::now() + Duration::from_secs(20);
        while UnixStream::connect(&daemon.socket).is_err() {
            assert!(daemon.process.try_wait().unwrap().is_none(), "tesserad stopped at its start");
            assert!(Instant::now() < deadline, "tesserad did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        daemon
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

struct Session {
    writer: UnixStream,
    reader: BufReader<UnixStream>,
}

impl Session {
    fn open(socket: &Path) -> Self {
        let writer = UnixStream::connect(socket).unwrap();
        let reader = BufReader::new(writer.try_clone().unwrap());
        Self { writer, reader }
    }

    fn call(&mut self, request: &Value) -> Value {
        self.writer.write_all(format!("{request}\n").as_bytes()).unwrap();
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
}

fn native(socket: &Path, sent: &Value) -> Value {
    let bytes = serde_json::to_vec(sent).unwrap();
    let mut output = Vec::new();
    match message::parse(&bytes) {
        Ok(Command::Unlock { .. }) => panic!("the scenario never asks the running Tessera Desktop to unlock"),
        Ok(command) => crate::answer(socket, command, &mut output).unwrap(),
        Err(_) => message::write(&mut output, &Reply::<()>::Error("invalid")).unwrap(),
    }
    serde_json::from_slice(&output[4..]).unwrap()
}

#[test]
#[ignore = "needs node and tesserad: make -C extension scenario"]
fn scenario_browser_extension() {
    let number = |name: &str| std::env::var(name).ok().and_then(|value| value.parse::<u64>().ok());
    let Some(seconds) = number("SOAK_SECONDS") else {
        return assert!(walk(&[]), "{BROKEN}");
    };
    let (began, first) = (Instant::now(), number("SCENARIO_SEED").unwrap_or(1));
    let (mut slice, mut whole) = (0, true);
    while began.elapsed().as_secs() < seconds {
        let length = SLICE_SECONDS.min(seconds - began.elapsed().as_secs()).max(1);
        whole &= walk(&[("SOAK_SECONDS", length.to_string()), ("SCENARIO_SEED", (first + slice * SLICE_SEEDS).to_string())]);
        slice += 1;
    }
    assert!(whole, "{BROKEN}");
}

fn walk(settings: &[(&str, String)]) -> bool {
    let daemon = Daemon::start();
    let mut hidden = Session::open(&daemon.socket);
    let mut person = Session::open(&daemon.socket);
    let made = hidden.call(&json!({ "op": "init-with-hidden", "password": MASTER, "hidden": HIDDEN }));
    assert!(made.get("ok").is_some(), "{made}");
    assert!(hidden.call(&json!({ "op": "unlock", "password": HIDDEN })).get("ok").is_some());
    assert!(person.call(&json!({ "op": "unlock", "password": MASTER })).get("ok").is_some());
    let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/scenario/run.js");
    let mut node = Process::new("node").args(std::env::var("NODE_ARGS").iter().flat_map(|all| all.split(' '))).arg(runner).envs(settings.iter().cloned()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut answers = node.stdin.take().unwrap();
    for line in BufReader::new(node.stdout.take().unwrap()).lines() {
        let asked: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let reply = match (&asked["native"], &asked["person"], &asked["hidden"]) {
            (Value::Null, Value::Null, request) => hidden.call(request),
            (Value::Null, request, _) => person.call(request),
            (sent, ..) => native(&daemon.socket, sent),
        };
        writeln!(answers, "{reply}").unwrap();
    }
    node.wait().unwrap().success()
}
