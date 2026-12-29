//! Recently used files: the desktop's history on Linux, Explorer's on Windows

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::{files, is_there, remove};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{files, is_there, remove};
