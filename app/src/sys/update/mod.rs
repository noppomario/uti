//! Where updates of uti come from: the command shown in Settings > About, and
//! the page of a store

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::{command, page};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{command, page};
