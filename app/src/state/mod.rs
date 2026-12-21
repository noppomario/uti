//! Pure UI state transitions, tested without GTK.

pub mod drop;
pub mod editor;
pub mod launcher;
pub mod list;
pub mod menu;
pub mod nav;
pub mod palette;
// Only Windows places the window itself.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod place;
pub mod scrollbar;
pub mod settings;
pub mod size;
pub mod tree;
pub mod window;
