#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{show_quick, started_by};
#[cfg(target_os = "macos")]
pub use macos::{show_quick, started_by};
#[cfg(windows)]
pub use windows::{show_quick, started_by};
