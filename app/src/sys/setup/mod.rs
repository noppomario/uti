//! `uti --setup`: what a package cannot do for a user

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::run;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::run;
