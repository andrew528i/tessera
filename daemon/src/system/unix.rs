use std::io;
use std::path::Path;

use tokio::signal::unix::{SignalKind, signal};

pub fn create_state(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

pub async fn stopped() -> io::Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    Ok(())
}
