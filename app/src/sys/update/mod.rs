//! The command that updates uti, as shown in Settings > About

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::command;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::command;
