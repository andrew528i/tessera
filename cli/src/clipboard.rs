use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use wl_clipboard_rs::copy::{self, ClipboardType, MimeType, Options, Seat, Source};

pub const CLEAR_AFTER: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Clipboard {
    owned: Option<Arc<AtomicBool>>,
    expires: Option<Instant>,
}

impl Clipboard {
    pub fn copy(&mut self, value: &str) -> Result<(), String> {
        let owned = Arc::new(AtomicBool::new(true));
        let serving = owned.clone();
        let bytes = value.as_bytes().to_vec().into_boxed_slice();
        let (ready, started) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let mut options = Options::new();
            options.foreground(true).sensitive(true);
            match options.prepare_copy(Source::Bytes(bytes), MimeType::Text) {
                Ok(prepared) => {
                    let _ = ready.send(Ok(()));
                    let _ = prepared.serve();
                }
                Err(error) => {
                    let _ = ready.send(Err(error.to_string()));
                }
            }
            serving.store(false, Ordering::SeqCst);
        });
        started
            .recv()
            .map_err(|_| "the clipboard thread stopped".to_owned())?
            .map_err(|error| format!("cannot copy: {error}"))?;
        self.owned = Some(owned);
        self.expires = Some(Instant::now() + CLEAR_AFTER);
        Ok(())
    }

    pub fn remaining(&self) -> Option<Duration> {
        self.expires.filter(|_| self.owns()).map(|expires| expires.saturating_duration_since(Instant::now()))
    }

    pub fn tick(&mut self) {
        if self.expires.is_some_and(|expires| Instant::now() >= expires) {
            self.clear();
        }
    }

    fn owns(&self) -> bool {
        self.owned.as_ref().is_some_and(|owned| owned.load(Ordering::SeqCst))
    }

    fn clear(&mut self) {
        if self.owns() {
            let _ = copy::clear(ClipboardType::Regular, Seat::All);
        }
        self.owned = None;
        self.expires = None;
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        self.clear();
    }
}
