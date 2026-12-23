//! Icons beyond the installed icon theme

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::register;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::register;
