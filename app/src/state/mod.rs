//! Pure UI state transitions, tested without GTK.

// Omarchy runs only on the Wayland path.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod accent;
pub mod appearance;
pub mod clipboard;
pub mod drag;
pub mod drop;
pub mod editor;
pub mod launcher;
pub mod list;
pub mod menu;
pub mod nav;
pub mod palette;
// Windows and the Wayland layer shell place the window themselves.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub mod place;
pub mod reload;
pub mod rerender;
pub mod scrollbar;
pub mod settings;
pub mod size;
pub mod tree;
pub mod undo;
pub mod window;
