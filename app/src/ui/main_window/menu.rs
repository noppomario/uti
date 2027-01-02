//! The context menu of rows

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::inspect::popover_origin;
use crate::app::{send, App, Msg, Sender};
use crate::i18n::t;
use crate::launcher::get_launcher_config_path;
use crate::state::editor::EditTarget;
use crate::state::list::Tab;
use crate::state::menu::{launcher_menu, row_meant, row_menu, MenuItem, Sections};
use crate::state::window::WindowCommand;

/// How long after a menu closed focus is back in the window (ADR-036).
pub const MENU_SETTLE: std::time::Duration = std::time::Duration::from_millis(150);

/// Whether the rows of `list` have their places, which new ones get with the next frame.
fn has_places(list: &gtk::ListBox) -> bool {
    list.row_at_index(0).is_none_or(|row| row.height() > 0)
}

/// Context menu actions (see [`menu_model`]); each takes the row's
/// `(depth, index)`.
pub fn row_actions(tx: &Sender) -> gio::SimpleActionGroup {
    let group = gio::SimpleActionGroup::new();
    // Both deletes share one action, which runs the tab's delete.
    for item in MenuItem::ALL.into_iter().filter(|i| *i != MenuItem::DeleteFromHistory) {
        let (name, _) = menu_action(item);
        let action = gio::SimpleAction::new(name, Some(&<(i32, i32)>::static_variant_type()));
        let t = tx.clone();
        action.connect_activate(move |_, v| {
            if let Some((depth, index)) = v.and_then(|v| v.get::<(i32, i32)>()) {
                send(&t, Msg::RowAction(item, depth.max(0) as usize, index.max(0) as usize));
            }
        });
        group.add_action(&action);
    }
    group
}

/// Opens the context menu of the row under a right click, or a finger that
/// stays, on `list` (Launcher level `depth`); below the rows, of the space after
/// them.
pub fn open_menu_on_press(list: &gtk::ListBox, depth: usize, tx: &Sender) {
    let t = tx.clone();
    let lb = list.clone();
    let open_at = Rc::new(move |x: f64, y: f64| {
        let t = t.clone();
        let open = move |lb: &gtk::ListBox| {
            let index = lb.row_at_y(y as i32).map_or_else(
                || (0..).take_while(|&i| lb.row_at_index(i).is_some()).count(),
                |r| r.index() as usize,
            );
            send(&t, Msg::OpenMenu(depth, index, Some(MenuAnchor { x, y })));
        };
        if has_places(&lb) {
            return open(&lb);
        }
        // A list that was just filled again: every place would be below its rows.
        lb.add_tick_callback(move |lb, _| {
            let lb = lb.downcast_ref::<gtk::ListBox>().expect("the list");
            if !has_places(lb) {
                return glib::ControlFlow::Continue;
            }
            open(lb);
            glib::ControlFlow::Break
        });
    });
    let right_click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
    let open = open_at.clone();
    right_click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        open(x, y);
    });
    list.add_controller(right_click);
    let long_press = gtk::GestureLongPress::builder().touch_only(true).build();
    long_press.connect_pressed(move |gesture, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        open_at(x, y);
    });
    list.add_controller(long_press);
}

/// Where a row's context menu opens, in list coordinates.
#[derive(Debug, Clone, Copy)]
pub struct MenuAnchor {
    pub x: f64,
    pub y: f64,
}

/// Action group name of the row context menu actions.
pub const ROW_ACTIONS: &str = "row";

/// Action name (in [`ROW_ACTIONS`]) and shown shortcut.
pub fn menu_action(item: MenuItem) -> (&'static str, Option<&'static str>) {
    use MenuItem::*;
    match item {
        AddToSnippets => ("add-snippet", Some("<Control>d")),
        DeleteFromHistory => ("delete", Some("Delete")),
        Edit => ("edit", Some("F2")),
        NewSnippet => ("new", None),
        MoveUp => ("move-up", None),
        MoveDown => ("move-down", None),
        Delete => ("delete", Some("Delete")),
        AddFolder => ("add-folder", None),
        AddSeparator => ("add-separator", None),
        AddCommand => ("add-command", None),
        AddFile => ("add-file", None),
        AddDirectory => ("add-directory", None),
        AddUrl => ("add-url", None),
        AllItems => ("all-items", None),
        AddToLauncher => ("add-to-launcher", None),
        OpenFolder => ("open-folder", None),
        CopyPath => ("copy-path", None),
        RemoveFromHistory => ("remove-recent", None),
        FixConfig => ("fix-config", None),
    }
}

fn menu_item(item: MenuItem, target: &glib::Variant) -> gio::MenuItem {
    let (action, accel) = menu_action(item);
    let entry = gio::MenuItem::new(Some(t(item.key())), None);
    entry.set_action_and_target_value(Some(&format!("{ROW_ACTIONS}.{action}")), Some(target));
    if let Some(accel) = accel {
        entry.set_attribute_value("accel", Some(&accel.to_variant()));
    }
    entry
}

/// Context menu model for row `index` of Launcher level `depth` (0 for
/// the other tabs); entries are grouped in sections.
fn menu_model(sections: &[Vec<MenuItem>], depth: usize, index: usize) -> gio::Menu {
    let target = (depth as i32, index as i32).to_variant();
    let menu = gio::Menu::new();
    for section in sections {
        let part = gio::Menu::new();
        for item in section {
            part.append_item(&menu_item(*item, &target));
        }
        menu.append_section(None, &part);
    }
    menu
}

impl App {
    /// The context menu closed; the focus settles a moment later.
    pub fn menu_closed(&mut self) {
        self.nav.menu_closed();
        self.sync_focus();
        // Focus comes back to the window only after the popup is gone.
        let t = self.tx.clone();
        glib::timeout_add_local_once(MENU_SETTLE, move || send(&t, Msg::MenuSettled));
    }

    /// The focus is where it stays after the context menu closed.
    pub fn menu_settled(&mut self) -> Option<WindowCommand> {
        // Closing the menu can leave GTK focus on its hidden items,
        // whose keys never reach the window's handler.
        self.sync_focus();
        self.window.popover_closed(self.ui.root.is_active())
    }

    /// Menu sections of row `index` of level `depth` of the current tab.
    pub fn menu_sections(&self, depth: usize, index: usize) -> Sections {
        let tab = self.nav.tab();
        if tab != Tab::Launcher {
            let len = self.tabs.get(&tab).map_or(0, |d| d.visible.len());
            return row_menu(tab, index, len, self.searching(tab));
        }
        let Some(level) = self.level_entries(depth) else {
            return Vec::new();
        };
        let row =
            self.sources()
                .menu_row(level, index, depth == 0 && self.searching(Tab::Launcher));
        launcher_menu(row, self.launcher.editable())
    }

    /// Shows the context menu of row `index` of level `depth` of the
    /// current tab, at `anchor` in that level's list.
    pub fn open_menu(&mut self, depth: usize, index: usize, anchor: Option<MenuAnchor>) {
        let tab = self.nav.tab();
        // Edited by hand (or broken) since: show and offer what is there now.
        if tab == Tab::Launcher && self.launcher.reload_if_changed(&get_launcher_config_path()) {
            self.rerender_launcher(None);
            if let Some(settings) = &self.settings {
                settings.set_launcher(&self.launcher);
            }
        }
        let sections = self.menu_sections(depth, index);
        let list = if tab == Tab::Launcher {
            self.level_list(depth).cloned()
        } else {
            self.ui.lists.get(&tab).cloned()
        };
        let Some(listbox) = list else {
            return;
        };
        if sections.is_empty() {
            return;
        }
        if tab == Tab::Launcher {
            // A level beside the row can lie in front of the menu and get the
            // click meant for it: on Hyprland always, elsewhere if it appears later.
            self.nav.tree_mut().close_below(depth);
            self.nav.tree_mut().select(depth, index);
            self.sync_tree();
        } else {
            self.nav.set_selected(tab, index);
        }
        self.menu_id = self.row_id(tab, index);
        self.sync_focus();
        let row = listbox.row_at_index(index as i32);
        // The given anchor, or below the start of the row (keyboard).
        let anchor = anchor.unwrap_or_else(|| {
            let (x, y) = row
                .as_ref()
                .and_then(|r| r.compute_bounds(&listbox))
                .map_or((0.0, 0.0), |b| (f64::from(b.x() + 24.0), f64::from(b.y() + b.height())));
            MenuAnchor { x, y }
        });
        // The menu stays a child of the main window even for a Launcher
        // level: a grabbing popup on a non-grabbing one (the level) is
        // dismissed at once (ADR-038). Only its position is the level's.
        let Some(at) = self.menu_point(depth, &listbox, anchor.x, anchor.y) else {
            return;
        };
        let menu = &self.ui.menu;
        menu.set_menu_model(Some(&menu_model(&sections, depth, index)));
        menu.set_pointing_to(Some(&gdk::Rectangle::new(at.0 as i32, at.1 as i32, 1, 1)));
        self.nav.menu_opened();
        self.window.popover_opened();
        menu.popup();
        // GtkMenuSectionBox shows its separators from an idle callback, after
        // the popup size is fixed; without a second layout the menu scrolls.
        let menu = menu.clone();
        glib::idle_add_local_once(move || {
            menu.queue_resize();
            menu.present();
        });
    }

    /// Point (x, y) of `list` (level `depth`) in the coordinates of the
    /// menu's parent, the main window's stack.
    fn menu_point(&self, depth: usize, list: &gtk::ListBox, x: f64, y: f64) -> Option<(f64, f64)> {
        let point = gtk::graphene::Point::new(x as f32, y as f32);
        let Some(level) = depth.checked_sub(1).and_then(|d| self.cascade.get(d)) else {
            let p = list.compute_point(&self.ui.stack, &point)?;
            return Some((f64::from(p.x()), f64::from(p.y())));
        };
        let in_popover = list.compute_point(&level.popover, &point)?;
        let (ox, oy) = popover_origin(&self.ui.root, &level.popover);
        let window = gtk::graphene::Point::new(
            (f64::from(in_popover.x()) + ox) as f32,
            (f64::from(in_popover.y()) + oy) as f32,
        );
        let p = self.ui.root.compute_point(&self.ui.stack, &window)?;
        // A popover cannot point outside its parent: the menu opens from
        // the window's edge, at the row's height.
        let stack = &self.ui.stack;
        Some((
            f64::from(p.x()).clamp(0.0, f64::from(stack.width() - 1)),
            f64::from(p.y()).clamp(0.0, f64::from(stack.height() - 1)),
        ))
    }

    /// A menu entry chosen for row `index` of level `depth`.
    pub fn row_action(&mut self, item: MenuItem, depth: usize, index: usize) {
        if self.nav.tab() == Tab::Launcher {
            self.launcher_action(item, depth, index);
            return;
        }
        let (tab, id) = (self.nav.tab(), self.menu_id.take());
        let Some(index) = row_meant(id.as_deref(), index, |id| self.row_of(tab, id)) else {
            return;
        };
        match item {
            MenuItem::AddToSnippets => self.add_snippet(index),
            MenuItem::Delete | MenuItem::DeleteFromHistory => self.delete_row(index),
            MenuItem::Edit => self.edit_snippet(index),
            MenuItem::NewSnippet => {
                let before =
                    self.source(Tab::Snippets, index).and_then(|i| self.snippets.items.get(i));
                let before = before.map(|i| i.id.clone());
                self.open_editor(EditTarget::NewSnippet(before));
            },
            MenuItem::MoveUp => self.move_snippet(index, -1),
            MenuItem::MoveDown => self.move_snippet(index, 1),
            _ => {},
        }
    }
}
