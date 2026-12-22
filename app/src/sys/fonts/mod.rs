//! UI font and text rendering

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::apply;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::apply;
