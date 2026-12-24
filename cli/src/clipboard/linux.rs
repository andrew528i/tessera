use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;

use wl_clipboard_rs::copy::{self, ClipboardType, MimeType, Options, Seat, Source};

pub struct Copied {
    owned: Arc<AtomicBool>,
}

impl Copied {
    pub fn copy(value: &str) -> Result<Self, String> {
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
        started.recv().map_err(|_| "the clipboard thread stopped".to_owned())??;
        Ok(Self { owned })
    }

    pub fn is_ours(&self) -> bool {
        self.owned.load(Ordering::SeqCst)
    }

    pub fn clear(self) {
        let _ = copy::clear(ClipboardType::Regular, Seat::All);
    }
}
