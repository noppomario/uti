//! What GIO's app list does not say on every OS

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::categories;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::categories;
