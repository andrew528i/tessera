#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{REACH, harden, host_name};
#[cfg(target_os = "macos")]
pub use macos::{REACH, harden, host_name};
#[cfg(unix)]
pub use unix::{create_state, stopped};
#[cfg(windows)]
pub use windows::{REACH, create_state, harden, host_name, network_permission, stopped};

#[cfg(not(windows))]
pub fn network_permission() -> Option<&'static str> {
    None
}
