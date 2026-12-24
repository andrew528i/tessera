#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{REACH, create_state, harden, host_name, state_directory, stopped};
#[cfg(windows)]
pub use windows::{REACH, create_state, harden, host_name, state_directory, stopped};
