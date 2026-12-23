//! Omarchy: the popup follows the theme's accent color.
//!
//! Omarchy sets GNOME's light / dark preference but has no accent setting
//! that libadwaita reads, so uti takes `accent` from the theme's
//! `colors.toml` and watches for theme switches.

use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::state::accent;

/// Directories holding the current theme: Omarchy 4 first, then older ones.
fn current_dirs() -> Vec<PathBuf> {
    [glib::user_state_dir(), glib::user_config_dir()]
        .into_iter()
        .map(|base| base.join("omarchy").join("current"))
        .filter(|dir| dir.is_dir())
        .collect()
}

/// The accent CSS of the first readable theme, or none.
fn css(dirs: &[PathBuf]) -> String {
    dirs.iter()
        .find_map(|dir| std::fs::read_to_string(dir.join("theme").join("colors.toml")).ok())
        .and_then(|toml| accent::omarchy_accent(&toml))
        .and_then(|color| accent::accent_css(&color))
        .unwrap_or_default()
}

/// Keeps the theme watch alive.
pub struct Theme {
    _monitors: Vec<gio::FileMonitor>,
}

impl Theme {
    /// Applies the Omarchy accent and follows theme switches.
    ///
    /// # Returns
    ///
    /// `None` outside Omarchy (no current theme directory).
    pub fn follow() -> Option<Self> {
        let dirs = current_dirs();
        if dirs.is_empty() {
            return None;
        }
        let display = gdk::Display::default()?;
        let provider = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
        let apply = Rc::new({
            let dirs = dirs.clone();
            move || provider.load_from_string(&css(&dirs))
        });
        apply();
        // A theme switch replaces the `theme` directory in `current`.
        let monitors: Vec<gio::FileMonitor> = dirs
            .iter()
            .filter_map(|dir| {
                gio::File::for_path(dir)
                    .monitor_directory(
                        gio::FileMonitorFlags::WATCH_MOVES,
                        None::<&gio::Cancellable>,
                    )
                    .ok()
            })
            .collect();
        for monitor in &monitors {
            let apply = apply.clone();
            monitor.connect_changed(move |_, _, _, _| apply());
        }
        Some(Self {
            _monitors: monitors,
        })
    }
}
