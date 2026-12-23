//! Lock, suspend, log out, restart and power off

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::run;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::run;
