//! The popup: a window with a tab for each list, and what it shows and has the focus of
//!
//! Each file adds the methods of [`App`] for one subject, next to the widgets for it.

pub mod build;
pub mod drag;
pub mod inspect;
pub mod item_editor;
pub mod item_form;
pub mod keys;
pub mod launcher;
pub mod launcher_edit;
pub mod lists;
pub mod look;
pub mod menu;
pub mod palette;
pub mod rows;
pub mod undo;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use inspect::debug_snapshot;
use keys::KeyHints;
use look::fit_to_rows;

use crate::app::{send, App, Msg};
use crate::i18n::t;
use crate::state::list::Tab;
use crate::state::menu::MenuItem;
use crate::state::nav::{Effect, Focus};
use crate::state::palette::PaletteEffect;
use crate::state::window::WindowCommand;
use crate::ui::notice;

/// Title the GNOME extension uses to find the main window.
pub const MAIN_WINDOW_TITLE: &str = "uti";

/// Search query and visible rows of one tab.
#[derive(Default)]
pub struct TabData {
    pub query: String,
    /// Indices into the backing store for the visible rows.
    pub visible: Vec<usize>,
}

/// Widgets the model updates directly.
pub struct Ui {
    pub root: adw::ApplicationWindow,
    pub stack: gtk::Stack,
    pub tab_group: adw::ToggleGroup,
    pub search: gtk::SearchEntry,
    pub search_bar: gtk::SearchBar,
    pub toolbar: adw::ToolbarView,
    pub lists: HashMap<Tab, gtk::ListBox>,
    pub pin: gtk::ToggleButton,
    pub hints: KeyHints,
    /// Row context menu, parented to `stack`.
    pub menu: gtk::PopoverMenu,
    /// Whether the drop position under the pointer takes the dragged row
    /// (read by drop targets, which must answer at once).
    pub drop_ok: Rc<Cell<bool>>,
}

/// View stack page names.
pub fn page_name(tab: Tab) -> &'static str {
    match tab {
        Tab::Clipboard => "clipboard",
        Tab::Snippets => "snippets",
        Tab::Launcher => "launcher",
    }
}

/// Tab title and icon.
pub fn tab_label(tab: Tab) -> (&'static str, &'static str) {
    match tab {
        Tab::Clipboard => (t("main.tabs.clipboard"), "uti-edit-paste-symbolic"),
        Tab::Snippets => (t("main.tabs.snippets"), "uti-starred-symbolic"),
        Tab::Launcher => (t("main.tabs.launcher"), "uti-view-app-grid-symbolic"),
    }
}

impl App {
    /// Another window has the focus now.
    pub fn focus_lost(&mut self) -> Option<WindowCommand> {
        // Pinned: a click on another window closes the open levels
        // (not a menu or dialog opened over them: ADR-036).
        // Not while dragging either (the drag takes focus).
        if self.ui.pin.is_active() && self.nav.focus() != Focus::Menu && self.drag.is_none() {
            self.close_cascade();
        }
        self.window.focus_lost()
    }

    /// The extension or the daemon is there (again).
    pub fn services_appeared(&self) {
        self.sync_mouse_triggers();
        // Lost with the extension, which GNOME turns off while the
        // screen is locked.
        if self.ui.pin.is_active() {
            self.desktop.set_above(self.ui.root.upcast_ref(), true);
        }
    }

    /// Pins the popup, which can then be resized, or unpins it.
    pub fn set_pinned(&mut self, pinned: bool) -> Option<WindowCommand> {
        if !pinned {
            if let Some(p) = &mut self.palette {
                p.restore_pin = false;
            }
            self.nav.close_palette();
            self.sync_palette();
        }
        self.save_window_size();
        let root = &self.ui.root;
        if pinned {
            self.pinned_size = (root.width(), root.height());
        } else if root.default_size() != self.applied_size.get() {
            // As before: it fits where it is shown next.
            let (width, height) = self.applied_size.get();
            crate::desktop::set_size(root.upcast_ref(), width, height);
        }
        root.set_resizable(pinned);
        self.window.set_pinned(pinned)
    }

    /// Shows the window, where the desktop was asked to put it.
    pub fn present(&mut self) {
        self.sync_glass();
        self.desktop.present(self.ui.root.upcast_ref());
        self.sync_focus();
        if !self.rows_fitted.get() && !self.config.theme.resized() {
            let fitted = self.rows_fitted.clone();
            let (root, lists, tab) = (self.ui.root.clone(), self.ui.lists.clone(), self.nav.tab());
            // After the first layout, so rows have their real size.
            let applied = self.applied_size.clone();
            // One left over from a show that ended early may come later.
            let fit = move |root: &adw::ApplicationWindow| {
                if fitted.get() {
                    return;
                }
                if let Some(height) = fit_to_rows(root, &lists, tab) {
                    fitted.set(true);
                    // Not the width it has: that can be the one before.
                    let size = (applied.get().0, height);
                    applied.set(size);
                    crate::desktop::set_size(root.upcast_ref(), size.0, size.1);
                }
            };
            glib::idle_add_local_once(move || {
                if root.height() > 0 {
                    return fit(&root);
                }
                // Hidden again: the next show does it.
                if !root.is_visible() {
                    return;
                }
                // Shown, but the compositor has not told its size yet.
                root.add_tick_callback(move |root, _| {
                    if root.height() == 0 {
                        return glib::ControlFlow::Continue;
                    }
                    fit(root);
                    glib::ControlFlow::Break
                });
            });
        }
        debug_snapshot(&self.ui.root, &[]);
        // A popover of a window the compositor has not mapped yet
        // closes at once.
        let t = self.tx.clone();
        match self.ui.root.surface() {
            Some(surface) if self.palette_pending && !surface.is_mapped() => {
                let handler = Rc::new(Cell::new(None::<glib::SignalHandlerId>));
                let h = handler.clone();
                handler.set(Some(surface.connect_mapped_notify(move |s| {
                    if let Some(id) = h.take() {
                        s.disconnect(id);
                        send(&t, Msg::PresentPalette);
                    }
                })));
            },
            _ => send(&t, Msg::PresentPalette),
        }
    }

    /// GTK moved the focus.
    pub fn focus_moved(&mut self, focus: Focus) {
        self.nav.focus_moved(focus);
        self.sync_search_bar();
        // To a row that was made anew behind the question.
        if let Some(question) = self.question.upgrade() {
            notice::keep_focus(&question, crate::i18n::t("launcher.editor.cancel"));
        }
    }

    /// Applies a navigation effect, then moves GTK focus to [`Nav::focus`].
    pub fn navigate(&mut self, effect: Option<Effect>) -> Option<WindowCommand> {
        let command = match effect {
            Some(Effect::ShowTab(tab)) => {
                // The editor belongs to the tab it was opened on.
                self.close_editor();
                self.show_tab(tab);
                None
            },
            Some(Effect::Activate(i)) => self.activate(i),
            Some(Effect::AddSnippet(i)) => {
                self.add_snippet(i);
                None
            },
            Some(Effect::OpenMenu(i)) => {
                self.open_menu(0, i, None);
                None
            },
            Some(Effect::Delete(i)) => {
                self.delete_row(i);
                None
            },
            Some(Effect::Edit(i)) => {
                self.edit_snippet(i);
                None
            },
            Some(Effect::TreeMenu { depth, index }) => {
                self.open_menu(depth, index, None);
                None
            },
            Some(Effect::TreeEdit { depth, index }) => {
                self.launcher_key(&[MenuItem::Edit], depth, index);
                None
            },
            Some(Effect::TreeDelete { depth, index }) => {
                self.launcher_key(&[MenuItem::Delete, MenuItem::RemoveFromHistory], depth, index);
                None
            },
            Some(Effect::ClearQuery) => {
                self.ui.search.set_text("");
                None
            },
            Some(Effect::TogglePin) => self.window.set_pinned(!self.ui.pin.is_active()),
            Some(Effect::TreeOpen {
                depth,
                index,
                enter,
            }) => {
                self.open_level(depth, index, enter);
                None
            },
            Some(Effect::TreeActivate { depth, index }) => self.activate_entry(depth, index),
            Some(Effect::Palette(effect)) => {
                match effect {
                    PaletteEffect::ShowCategory(c) => self.palette_category = c,
                    PaletteEffect::Add(i) => self.palette_add(i),
                    PaletteEffect::Close => self.nav.close_palette(),
                    PaletteEffect::Select(_) => {},
                }
                None
            },
            // Selections are applied by sync_tree / sync_focus.
            Some(Effect::SelectRow(_) | Effect::TreeChanged) | None => None,
        };
        self.sync_palette();
        self.sync_tree();
        self.sync_focus();
        command
    }

    /// Puts GTK focus where [`Nav`] says it is.
    pub fn sync_focus(&self) {
        // The editor's fields keep the focus while it is open.
        if self.editor.is_some() {
            return;
        }
        // Focus is moved by our own key handling, and GTK only draws focus
        // rings after its own keyboard navigation; keep them on (the popup
        // is keyboard-driven).
        self.ui.root.set_focus_visible(true);
        // Before focusing: a hidden search entry cannot take focus.
        self.sync_search_bar();
        match self.nav.focus() {
            // The popover holds focus while it is open.
            Focus::Menu => {},
            // The palette never takes GTK focus: it stays on the Launcher
            // list, where the window's key handler sees the keys (not in a
            // closed menu, whose keys never reach the window).
            Focus::Palette => {
                let Some(list) = self.ui.lists.get(&Tab::Launcher) else {
                    return;
                };
                let in_list = gtk::prelude::GtkWindowExt::focus(&self.ui.root)
                    .is_some_and(|w| w.is_ancestor(list));
                if !in_list {
                    match list.selected_row() {
                        Some(row) => row.grab_focus(),
                        None => list.grab_focus(),
                    };
                }
            },
            Focus::Search => {
                self.ui.search.grab_focus();
            },
            Focus::Pin => {
                self.ui.pin.grab_focus();
            },
            Focus::List => {
                let Some(listbox) = self.ui.lists.get(&self.nav.tab()) else {
                    return;
                };
                match listbox.row_at_index(self.nav.selected() as i32) {
                    Some(row) => {
                        listbox.select_row(Some(&row));
                        row.grab_focus();
                    },
                    // Empty list: focus the list itself. Keys still reach the
                    // window-level handler even if nothing takes focus.
                    None => {
                        if !listbox.grab_focus() {
                            gtk::prelude::GtkWindowExt::set_focus(
                                &self.ui.root,
                                None::<&gtk::Widget>,
                            );
                        }
                    },
                }
            },
        }
    }

    fn position_and_present(&mut self) {
        let tx = self.tx.clone();
        self.desktop.position_at_pointer(Box::new(move || send(&tx, Msg::Present)));
    }

    pub fn apply(&mut self, command: WindowCommand) {
        match command {
            WindowCommand::PositionAndPresent(tab) => {
                self.look_for_gone_files();
                self.clear_searches();
                let effect = self.nav.select_tab(tab);
                self.navigate(effect);
                self.position_and_present();
            },
            WindowCommand::QueryPointerOnDesktop => {
                let tx = self.tx.clone();
                self.desktop
                    .pointer_on_desktop(Box::new(move |on| send(&tx, Msg::PointerOnDesktop(on))));
            },
            WindowCommand::Hide => {
                self.ui.menu.popdown();
                // Its answer is no: shown again, the popup takes the keys.
                if let Some(question) = self.question.upgrade() {
                    question.force_close();
                }
                self.close_editor();
                self.nav.close_palette();
                self.palette_pending = false;
                self.sync_palette();
                self.close_cascade();
                self.ui.root.set_visible(false);
                self.desktop.hidden(self.ui.root.upcast_ref());
                #[cfg(windows)]
                self.hidden_at.replace(std::time::Instant::now());
            },
            WindowCommand::SetAbove(above) => {
                if self.ui.pin.is_active() != above {
                    self.ui.pin.set_active(above);
                }
                self.desktop.set_above(self.ui.root.upcast_ref(), above);
            },
        }
    }

    /// Says in the window in use that something failed: text `key`, about
    /// `name`.
    pub fn tell(&self, key: &'static str, name: &str) {
        let settings = self.settings.as_ref().map(|s| &s.window);
        let window = settings
            .filter(|w| w.is_active() || !self.ui.root.is_visible())
            .unwrap_or(&self.ui.root);
        notice::tell_failed(window, key, name);
    }

    /// Prints why file `name` was not saved and says that it was not.
    pub fn not_saved(&self, name: &str, error: &dyn std::fmt::Display) {
        eprintln!("Failed to save {name}: {error}");
        self.tell("main.failed.save", name);
    }
}
