//! The settings window and the popup: opens it, and makes what was changed there take effect

use std::time::Instant;

use adw::prelude::*;
use gtk::glib;

use crate::app::{send, App, Msg};
use crate::config::AppConfig;
use crate::launcher::edit::Anchor;
use crate::launcher::get_launcher_config_path;
use crate::snippets::SnippetsStore;
use crate::state::list::Tab;
use crate::state::reload::Readable;
use crate::state::settings::SettingsPage;
use crate::state::window::WindowCommand;
use crate::sys::fs::holds;
use crate::ui::main_window::inspect::debug_snapshot;
use crate::ui::main_window::{page_name, tab_label};
use crate::ui::settings;

impl App {
    /// Shows the list of keys, over Settings.
    pub fn open_shortcuts(&mut self) -> Option<WindowCommand> {
        let page = self.settings.as_ref().map(settings::SettingsUi::page);
        self.open_settings(page.unwrap_or_default());
        if let Some(ui) = &self.settings {
            ui.show_shortcuts(&self.config.language);
        }
        self.hide_for_settings()
    }

    /// Shows the settings window at `target`, creating it on first use.
    pub fn open_settings(&mut self, page: SettingsPage) {
        // GNOME does not raise an existing window from the popup (focus
        // stealing prevention), but focuses a new one: open it anew.
        if let Some(ui) = self.settings.take_if(|ui| !ui.window.is_active()) {
            ui.window.destroy();
        }
        if self.settings.is_none() {
            let Some(app) = self.ui.root.application().and_downcast::<adw::Application>() else {
                return;
            };
            let window = settings::new_window(&app);
            let t = self.tx.clone();
            window.connect_close_request(move |_| {
                send(&t, Msg::SettingsClosed);
                glib::Propagation::Proceed
            });
            self.settings = Some(self.populate_settings(&window, page));
        }
        self.sync_glass();
        if let Some(ui) = &self.settings {
            ui.open(page);
            self.desktop.raise(ui.window.upcast_ref());
            debug_snapshot(&ui.window, &[]);
        }
    }

    fn populate_settings(
        &self,
        window: &adw::ApplicationWindow,
        page: SettingsPage,
    ) -> settings::SettingsUi {
        let t = self.tx.clone();
        settings::populate(
            window,
            &self.config,
            &self.launcher,
            page,
            std::rc::Rc::new(move |e| send(&t, Msg::Setting(e))),
        )
    }

    /// Rebuilds the settings window (language or reload), on the same page.
    pub fn repopulate_settings(&mut self) {
        if let Some(ui) = self.settings.take() {
            self.settings = Some(self.populate_settings(&ui.window, ui.page()));
            self.sync_glass();
        }
    }

    /// Applies and saves a settings change.
    pub fn apply_setting(&mut self, event: settings::Event) {
        use settings::Event as E;
        // To what is in the file now, edited by hand or not.
        let reloaded =
            !matches!(event, E::OpenPalette | E::Shortcuts | E::ResetLauncher | E::Reload)
                && self.config.reload_if_changed();
        match event {
            settings::Event::OpenPalette => {
                if self.ui.root.is_visible() && self.nav.tab() == Tab::Launcher {
                    self.open_palette(Anchor::End(None));
                    return;
                }
                if self.ui.root.is_visible() {
                    let effect = self.nav.select_tab(Tab::Launcher);
                    self.navigate(effect);
                    self.open_palette(Anchor::End(None));
                } else if let Some(command) = self.window.show(Instant::now()) {
                    // Opened once the popup is shown (Msg::Present).
                    self.palette_pending = true;
                    self.apply(command);
                }
            },
            settings::Event::Shortcuts => send(&self.tx, Msg::OpenShortcuts),
            settings::Event::Language(lang) => {
                if lang == self.config.language && !reloaded {
                    return;
                }
                self.config.language = lang;
                self.apply_language();
                // Rebuilt after the combo's handler returns.
                let t = self.tx.clone();
                glib::idle_add_local_once(move || send(&t, Msg::RepopulateSettings));
            },
            settings::Event::ColorScheme(scheme) => {
                self.config.theme.color_scheme = scheme;
                self.apply_color_scheme();
            },
            settings::Event::Glass(on) => {
                self.config.theme.glass = on;
                self.sync_glass();
            },
            settings::Event::Size(size) => {
                self.save_window_size();
                self.config.theme.size = size;
                self.apply_size();
            },
            settings::Event::ResetWindowSize => {
                self.config.theme.reset_window_size();
                self.apply_size();
            },
            settings::Event::Scrollbar(scrollbar) => {
                self.config.theme.scrollbar = scrollbar;
                self.apply_scrollbar();
            },
            settings::Event::HistoryLimit(limit) => {
                // Trimmed on the next add, like the startup sync.
                self.config.clipboard_history_limit = limit.max(1);
                self.history.max_items = self.config.clipboard_history_limit;
            },
            settings::Event::DesktopDoubleClick(enabled) => {
                self.config.mouse.desktop_double_click = enabled;
                self.window.set_desktop_double_click(enabled);
                self.sync_mouse_triggers();
            },
            settings::Event::LeftRightClick(enabled) => {
                self.config.mouse.left_right_click = enabled;
                self.window.set_left_right_click(enabled);
                self.sync_mouse_triggers();
            },
            settings::Event::ResetLauncher => {
                let path = get_launcher_config_path();
                self.close_editor();
                if let Err(e) = self.launcher.reset(&path) {
                    self.not_saved("launcher.json", &e);
                }
                self.rerender_launcher(None);
                if let Some(ui) = &self.settings {
                    ui.set_launcher(&self.launcher);
                }
                return;
            },
            settings::Event::Reload => {
                self.reload();
                return; // Nothing changed on disk.
            },
        }
        self.save_config(reloaded);
    }

    /// Reads the files again that were edited by hand.
    fn reload(&mut self) {
        let snippets = SnippetsStore::get_storage_path();
        self.launcher.reload_if_changed(&get_launcher_config_path());
        let files = Readable {
            config: holds::<AppConfig>(&AppConfig::get_config_path()),
            snippets: holds::<SnippetsStore>(&snippets),
            launcher: self.launcher.editable(),
        };
        let reload = files.reload();
        if reload.config {
            self.config = AppConfig::load();
            self.apply_config();
        }
        if reload.snippets {
            self.snippets = SnippetsStore::load(&snippets);
        }
        for tab in Tab::ALL {
            self.refresh(tab);
        }
        self.repopulate_settings();
        if let Some(names) = reload.broken {
            self.tell("main.failed.load", &names);
        }
    }

    /// Saves the settings; those `reloaded` from the file take effect too.
    pub fn save_config(&mut self, reloaded: bool) {
        if let Err(e) = self.config.save() {
            self.not_saved("config.json", &e);
        }
        if reloaded {
            self.apply_config();
            send(&self.tx, Msg::RepopulateSettings);
        }
    }

    /// Makes every setting take effect.
    fn apply_config(&mut self) {
        self.window.set_desktop_double_click(self.config.mouse.desktop_double_click);
        self.window.set_left_right_click(self.config.mouse.left_right_click);
        self.sync_mouse_triggers();
        self.history.max_items = self.config.clipboard_history_limit;
        self.apply_color_scheme();
        self.sync_glass();
        self.apply_size();
        self.apply_scrollbar();
        self.apply_language();
    }

    /// Re-labels the main window in the configured language.
    fn apply_language(&mut self) {
        crate::i18n::set_language(&self.config.language);
        self.desktop.language_changed();
        for tab in Tab::ALL {
            if let Some(toggle) = self.ui.tab_group.toggle_by_name(page_name(tab)) {
                toggle.set_tooltip(tab_label(tab).0);
            }
        }
        self.ui.pin.set_tooltip_text(Some(crate::i18n::t("main.pin")));
        self.ui.hints.translate();
        self.nav.close_palette();
        self.sync_palette();
        self.show_tab(self.nav.tab());
        for tab in Tab::ALL {
            self.refresh(tab);
        }
    }

    /// Hides the popup for Settings, unless it is pinned: where it holds the
    /// keyboard it would keep it.
    pub fn hide_for_settings(&mut self) -> Option<WindowCommand> {
        if self.ui.pin.is_active() {
            None
        } else {
            self.window.hide()
        }
    }
}
