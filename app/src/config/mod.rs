//! Configuration management module
//!
//! Handles loading, saving, and validating application configuration.

pub mod defaults;

use crate::state::size::Size;
use defaults::{
    DEFAULT_CLIPBOARD_LIMIT, DEFAULT_COLOR, DEFAULT_COLOR_SCHEME, DEFAULT_LANGUAGE,
    DEFAULT_SCROLLBAR, DEFAULT_SIZE,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Theme configuration
///
/// Defines color and size theme settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeConfig {
    /// Ignored, but in every file: uti wrote its default, 'dark', for years.
    /// What counts is `color_scheme`.
    #[serde(default = "default_color")]
    pub color: String,

    /// 'system' (follow it), 'light' or 'dark'
    #[serde(default = "default_color_scheme", rename = "colorScheme")]
    pub color_scheme: String,

    /// Frosted glass, where the desktop blurs what is behind a window
    #[serde(default = "default_glass")]
    pub glass: bool,

    /// Size theme: 'minimal', 'normal', or 'wide'
    #[serde(default = "default_size")]
    pub size: String,

    /// List scrollbar: 'overlay', 'always', or 'hidden'
    #[serde(default = "default_scrollbar")]
    pub scrollbar: String,

    /// Window width and height set by resizing, by size theme
    #[serde(
        default,
        rename = "windowSizes",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub window_sizes: BTreeMap<String, (i32, i32)>,

    /// Custom accent color (hex format, e.g., '#3584e4')
    #[serde(
        default,
        rename = "accentColor",
        skip_serializing_if = "Option::is_none"
    )]
    pub accent_color: Option<String>,

    /// Keys this version does not know, kept when saving.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

fn default_color() -> String {
    DEFAULT_COLOR.to_string()
}

fn default_color_scheme() -> String {
    DEFAULT_COLOR_SCHEME.to_string()
}

fn default_glass() -> bool {
    true
}

fn default_size() -> String {
    DEFAULT_SIZE.to_string()
}

fn default_scrollbar() -> String {
    DEFAULT_SCROLLBAR.to_string()
}

fn default_language() -> String {
    DEFAULT_LANGUAGE.to_string()
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            color: default_color(),
            color_scheme: default_color_scheme(),
            glass: default_glass(),
            size: default_size(),
            scrollbar: default_scrollbar(),
            window_sizes: BTreeMap::new(),
            accent_color: None,
            extra: serde_json::Map::new(),
        }
    }
}

impl ThemeConfig {
    /// Window width and height of the current size theme.
    pub fn window_size(&self) -> (i32, i32) {
        self.window_sizes
            .get(&self.size)
            .map_or_else(|| Size::parse(&self.size).window_size(), |&(w, h)| (w.max(1), h.max(1)))
    }

    /// Whether the window of the current size theme was resized.
    pub fn resized(&self) -> bool {
        self.window_sizes.contains_key(&self.size)
    }

    /// Keeps a new window size for the current size theme.
    pub fn resize(&mut self, size: (i32, i32)) {
        self.window_sizes.insert(self.size.clone(), size);
    }

    /// Back to the default window size of the current size theme.
    pub fn reset_window_size(&mut self) {
        self.window_sizes.remove(&self.size);
    }

    /// Validate theme values
    pub fn validate(&mut self) {
        // Validate color
        if !matches!(self.color.as_str(), "midnight" | "dark" | "light") {
            eprintln!("Invalid color theme '{}', falling back to '{}'", self.color, DEFAULT_COLOR);
            self.color = DEFAULT_COLOR.to_string();
        }

        if !matches!(self.color_scheme.as_str(), "system" | "light" | "dark") {
            eprintln!(
                "Invalid color scheme '{}', falling back to '{}'",
                self.color_scheme, DEFAULT_COLOR_SCHEME
            );
            self.color_scheme = DEFAULT_COLOR_SCHEME.to_string();
        }

        // Validate size
        if !matches!(self.size.as_str(), "minimal" | "normal" | "wide") {
            eprintln!("Invalid size theme '{}', falling back to '{}'", self.size, DEFAULT_SIZE);
            self.size = DEFAULT_SIZE.to_string();
        }

        if !matches!(self.scrollbar.as_str(), "overlay" | "always" | "hidden") {
            eprintln!(
                "Invalid scrollbar '{}', falling back to '{}'",
                self.scrollbar, DEFAULT_SCROLLBAR
            );
            self.scrollbar = DEFAULT_SCROLLBAR.to_string();
        }
    }
}

/// Optional mouse launch triggers (all off by default)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MouseConfig {
    /// Show the window on a left double click on the desktop background
    #[serde(default)]
    pub desktop_double_click: bool,

    /// Show the window on a right click while left is held (grabs mice)
    #[serde(default)]
    pub left_right_click: bool,

    /// Keys this version does not know, kept when saving.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

/// Application configuration
///
/// This struct represents the user's configuration for the uti application.
/// The configuration is stored in `~/.config/uti/config.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// Theme configuration
    #[serde(default)]
    pub theme: ThemeConfig,

    /// Maximum number of clipboard items to store
    #[serde(default = "default_clipboard_limit")]
    pub clipboard_history_limit: usize,

    /// UI language: 'en' or 'ja'
    #[serde(default = "default_language")]
    pub language: String,

    /// Mouse launch triggers
    #[serde(default)]
    pub mouse: MouseConfig,

    /// Windows: a shortcut such as `Ctrl+Shift+V` that replaces double Ctrl,
    /// for PCs whose security software blocks keyboard hooks (read at start)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,

    /// Keys this version does not know, kept when saving.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,

    /// The file could be neither read nor kept.
    #[serde(skip)]
    at_risk: bool,

    /// The file as last read or written; `None` when it did not exist.
    #[serde(skip)]
    on_disk: Option<String>,
}

fn default_clipboard_limit() -> usize {
    DEFAULT_CLIPBOARD_LIMIT
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeConfig::default(),
            clipboard_history_limit: default_clipboard_limit(),
            language: default_language(),
            mouse: MouseConfig::default(),
            hotkey: None,
            extra: serde_json::Map::new(),
            at_risk: false,
            on_disk: None,
        }
    }
}

impl AppConfig {
    /// Get the path to the config file
    ///
    /// Returns `~/.config/uti/config.json` (see [`crate::sys::paths`])
    pub fn get_config_path() -> PathBuf {
        Self::get_config_dir().join("config.json")
    }

    /// Get the path to the config directory
    ///
    /// Returns `~/.config/uti/` (see [`crate::sys::paths`])
    pub fn get_config_dir() -> PathBuf {
        crate::sys::paths::config_dir()
    }

    /// Validate configuration values
    pub fn validate(&mut self) {
        // Validate theme
        self.theme.validate();

        // Validate clipboard_history_limit
        if self.clipboard_history_limit == 0 {
            eprintln!(
                "clipboard_history_limit cannot be 0, using default ({})",
                DEFAULT_CLIPBOARD_LIMIT
            );
            self.clipboard_history_limit = DEFAULT_CLIPBOARD_LIMIT;
        }

        // Validate language
        if !matches!(self.language.as_str(), "en" | "ja") {
            eprintln!(
                "Invalid language '{}', falling back to '{}'",
                self.language, DEFAULT_LANGUAGE
            );
            self.language = DEFAULT_LANGUAGE.to_string();
        }
    }

    /// Load configuration from file
    ///
    /// If the file doesn't exist or can't be read, returns default config.
    pub fn load() -> Self {
        let path = Self::get_config_path();
        let mut at_risk = false;
        let on_disk = crate::sys::fs::read_or_keep(&path, &mut at_risk);
        let mut config = match on_disk.as_deref().map(serde_json::from_str::<Self>) {
            Some(Ok(mut config)) => {
                println!("Loaded config from: {:?}", path);
                config.validate();
                config
            },
            Some(Err(e)) => {
                eprintln!("Failed to parse config file: {}", e);
                at_risk = !crate::sys::fs::keep_broken(&path);
                Self::default()
            },
            None => {
                println!("Using the default config");
                Self::default()
            },
        };
        config.on_disk = on_disk;
        config.at_risk = at_risk;
        config
    }

    /// Reads the file again if it changed since it was read or written (by
    /// hand); `true` when these are other settings now. One that is invalid is
    /// kept beside the next one saved.
    pub fn reload_if_changed(&mut self) -> bool {
        let path = Self::get_config_path();
        self.reload_from(&path)
    }

    fn reload_from(&mut self, path: &std::path::Path) -> bool {
        // One that cannot be read is kept each time: a save may follow.
        let now = crate::sys::fs::read_or_keep(path, &mut self.at_risk);
        if now == self.on_disk {
            return false;
        }
        let read = now.as_deref().map(serde_json::from_str::<Self>);
        self.on_disk = now.clone();
        match read {
            Some(Ok(mut config)) => {
                config.validate();
                config.on_disk = now;
                *self = config;
                true
            },
            Some(Err(_)) => {
                self.at_risk = !crate::sys::fs::keep_broken(path);
                false
            },
            None => false,
        }
    }

    /// Save configuration to file
    ///
    /// Creates the config directory if it doesn't exist.
    pub fn save(&mut self) -> Result<(), String> {
        let path = Self::get_config_path();

        // Ensure directory exists
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {}", e))?;
        }

        // Write config file
        let contents = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;

        crate::sys::fs::replace(&path, contents.as_bytes(), &mut self.at_risk)
            .map_err(|e| format!("Failed to write config file: {}", e))?;

        println!("Config saved to: {:?}", path);
        self.on_disk = Some(contents);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_became_unreadable_is_kept_and_changes_no_setting() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("config.json");
        let mut config = AppConfig {
            clipboard_history_limit: 7,
            ..Default::default()
        };
        for (kept, broken) in
            [("config.json.broken", &b"{ oops"[..]), ("config.json.broken-2", b"{\0}\0\xff")]
        {
            std::fs::write(&path, broken).unwrap();
            assert!(!config.reload_from(&path));
            assert_eq!(config.clipboard_history_limit, 7);
            assert_eq!(std::fs::read(dir.path().join(kept)).unwrap(), broken);
        }
    }

    #[test]
    fn each_size_theme_keeps_its_own_window_size() {
        let mut theme = ThemeConfig::default();
        assert_eq!(theme.window_size(), Size::Normal.window_size());
        theme.resize((450, 800));
        assert!(theme.resized());
        theme.size = "wide".to_string();
        assert!(!theme.resized());
        assert_eq!(theme.window_size(), Size::Wide.window_size());
        theme.size = "normal".to_string();
        assert_eq!(theme.window_size(), (450, 800));
    }

    #[test]
    fn resetting_restores_the_default_of_the_current_size_theme_only() {
        let mut theme: ThemeConfig =
            serde_json::from_str(r#"{"windowSizes": {"normal": [450, 800], "wide": [700, 900]}}"#)
                .unwrap();
        theme.reset_window_size();
        assert_eq!(theme.window_size(), Size::Normal.window_size());
        theme.size = "wide".to_string();
        assert_eq!(theme.window_size(), (700, 900));
    }

    #[test]
    fn window_sizes_are_saved_only_when_resized() {
        let mut theme = ThemeConfig::default();
        assert!(!serde_json::to_string(&theme).unwrap().contains("windowSizes"));
        theme.resize((450, 800));
        let json = serde_json::to_string(&theme).unwrap();
        assert!(json.contains(r#""windowSizes":{"normal":[450,800]}"#), "{json}");
    }

    #[test]
    fn a_file_of_an_older_version_stays_with_the_system_and_gets_glass() {
        let json = r#"{"theme": {"color": "dark", "size": "normal"}}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.theme.color_scheme, "system");
        assert!(config.theme.glass);
    }

    #[test]
    fn an_invalid_color_scheme_falls_back_to_the_system() {
        let mut theme = ThemeConfig {
            color_scheme: "midnight".into(),
            ..Default::default()
        };
        theme.validate();
        assert_eq!(theme.color_scheme, "system");
        theme.color_scheme = "light".into();
        theme.validate();
        assert_eq!(theme.color_scheme, "light");
    }

    #[test]
    fn scrollbar_defaults_to_overlay_and_invalid_values_fall_back() {
        let mut theme: ThemeConfig = serde_json::from_str(r#"{"size": "wide"}"#).unwrap();
        assert_eq!(theme.scrollbar, "overlay");
        theme.scrollbar = "nope".to_string();
        theme.validate();
        assert_eq!(theme.scrollbar, "overlay");
    }

    #[test]
    fn keys_this_version_does_not_know_stay() {
        let text =
            r#"{"theme": {"size": "wide", "font": "x"}, "mouse": {"wheel": 1}, "future": {}}"#;
        let config: AppConfig = serde_json::from_str(text).unwrap();
        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(
            (&saved["theme"]["font"], &saved["theme"]["size"]),
            (&"x".into(), &"wide".into())
        );
        assert_eq!(saved["mouse"]["wheel"], 1);
        assert!(saved["future"].is_object());
    }

    #[test]
    fn hotkey_is_optional_and_kept_only_when_set() {
        let config: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.hotkey, None);
        assert!(!serde_json::to_string(&config).unwrap().contains("hotkey"));
        let config: AppConfig = serde_json::from_str(r#"{"hotkey": "Ctrl+Shift+V"}"#).unwrap();
        assert_eq!(config.hotkey.as_deref(), Some("Ctrl+Shift+V"));
    }
}
