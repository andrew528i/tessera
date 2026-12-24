use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux::Copied;
#[cfg(target_os = "macos")]
use macos::Copied;
#[cfg(windows)]
use windows::Copied;

pub const CLEAR_AFTER: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Clipboard {
    copied: Option<Copied>,
    expires: Option<Instant>,
}

impl Clipboard {
    pub fn copy(&mut self, value: &str) -> Result<(), String> {
        self.copied = Some(Copied::copy(value).map_err(|error| format!("cannot copy: {error}"))?);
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
        self.copied.as_ref().is_some_and(Copied::is_ours)
    }

    fn clear(&mut self) {
        if let Some(copied) = self.copied.take().filter(Copied::is_ours) {
            copied.clear();
        }
        self.expires = None;
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        self.clear();
    }
}
