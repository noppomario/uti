//! Launch at login

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::{is_enabled, set_enabled};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{is_enabled, set_enabled};
