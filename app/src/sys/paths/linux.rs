//! XDG locations

use std::path::PathBuf;

/// `$XDG_CONFIG_HOME/uti` (usually `~/.config/uti`).
pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("uti")
}

/// `$XDG_DATA_HOME/uti` (usually `~/.local/share/uti`).
pub fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("uti")
}
