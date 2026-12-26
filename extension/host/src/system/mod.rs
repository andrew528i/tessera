#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{let_desktop_come_forward, show_quick, started_by};
#[cfg(target_os = "macos")]
pub use macos::{let_desktop_come_forward, show_quick, started_by};
#[cfg(windows)]
pub use windows::{let_desktop_come_forward, show_quick, started_by};
