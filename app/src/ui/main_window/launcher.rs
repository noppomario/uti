//! The Launcher tab: its levels, their rows, and starting what was chosen

use std::time::Instant;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::drag::{drag_rows, take_rows, with_drop_line, DropList};
use super::lists;
use super::menu::{open_menu_on_press, MENU_SETTLE};
use super::rows::{self, Branch, RowSpec};
use crate::app::{send, App, Msg, Sender};
use crate::launcher::apps::Category;
use crate::launcher::entry::{self, Entry, Opener, Sources};
use crate::launcher::places;
use crate::launcher::power::PowerAction;
use crate::launcher::{recent_files, NodeKind};
use crate::state::launcher::{match_command, rank, SearchText};
use crate::state::list::Tab;
use crate::state::nav::Focus;
use crate::state::tree::{Row, TreeAction, HOVER_DELAY};
use crate::state::window::WindowCommand;
use crate::sys::apps::{app_argv, app_meta};
use crate::sys::debug_keys;
use crate::sys::open::{dev_sandbox, spawn, SANDBOX_VARS};
use crate::sys::places::{gfile, read_dir};
use crate::ui::notice;

/// A row an open Launcher level belongs to, found again after re-rendering.
pub enum OpenStep {
    Node(String),
    Index(usize),
}

/// An open Launcher level below the tab's list.
pub struct CascadeLevel {
    pub popover: gtk::Popover,
    pub list: gtk::ListBox,
    pub entries: Vec<Entry>,
}

/// Installed apps that should appear in launchers.
pub fn load_apps(tx: &Sender) -> Vec<gio::AppInfo> {
    let tx = tx.clone();
    let apps = crate::sys::apps::load(move || send(&tx, Msg::IconsLoaded));
    if debug_keys() {
        eprintln!("DEBUG apps={}", apps.len());
    }
    apps
}

/// Has `popover` open beside `row` of `list`; `false` before the row has a place.
fn point_to_row(popover: &gtk::Popover, list: &gtk::ListBox, row: &gtk::ListBoxRow) -> bool {
    let Some(b) = row.compute_bounds(list).filter(|b| b.height() > 0.0) else {
        return false;
    };
    let (y, height) = (b.y() as i32, b.height() as i32);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(0, y, list.width(), height)));
    true
}

/// Icon of a file's content type, guessed from its name.
fn file_icon(path: &str) -> gio::Icon {
    let (content_type, _) = gio::content_type_guess(Some(path), None);
    gio::content_type_get_icon(&content_type)
}

/// An icon by theme name, or from a file for a path.
fn named_icon(icon: &str, home: &std::path::Path) -> gio::Icon {
    match places::icon_file(icon, home) {
        Some(path) => gio::FileIcon::new(&gio::File::for_path(path)).upcast(),
        None => gio::ThemedIcon::new(icon).upcast(),
    }
}

/// Sends hover and leave messages for the rows of Launcher level `depth`.
pub fn track_pointer(list: &gtk::ListBox, depth: usize, tx: &Sender) {
    let motion = gtk::EventControllerMotion::new();
    let last = std::rc::Rc::new(std::cell::Cell::new(-1));
    let (t, l, lb) = (tx.clone(), last.clone(), list.clone());
    let on_move = move |y: f64| {
        let index = lb.row_at_y(y as i32).map_or(-1, |r| r.index());
        if index >= 0 && index != l.get() {
            send(&t, Msg::TreeHover(depth, index as usize));
        }
        l.set(index);
    };
    let enter = on_move.clone();
    motion.connect_enter(move |_, _, y| enter(y));
    motion.connect_motion(move |_, _, y| on_move(y));
    let t = tx.clone();
    motion.connect_leave(move |_| {
        last.set(-1);
        send(&t, Msg::TreeLeave(depth));
    });
    list.add_controller(motion);
}

/// A Launcher level beside a row of `parent` (ADR-037): a list styled like
/// the main one, in a popover that does not grab the pointer or keyboard.
/// The caller sets `pointing_to`.
fn cascade_popover(parent: &gtk::ListBox) -> (gtk::Popover, gtk::ListBox) {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .activate_on_single_click(true)
        .focusable(false)
        .css_classes(["navigation-sidebar", "uti-tree"])
        .build();
    let max_height = parent
        .native()
        .and_then(|n| n.surface())
        .and_then(|surface| parent.display().monitor_at_surface(&surface))
        .map_or(600, |m| m.geometry().height() - 64);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .max_content_height(max_height)
        .child(&with_drop_line(&list))
        .build();
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .position(gtk::PositionType::Right)
        // Top edge at the row's top, growing down like classic menus.
        .valign(gtk::Align::Start)
        // No grab: the main window keeps keyboard focus and its clicks.
        .autohide(false)
        .css_classes(["uti-cascade"])
        .child(&scrolled)
        .build();
    popover.set_offset(CASCADE_OVERLAP, -CASCADE_PADDING);
    popover.set_parent(parent);
    crate::desktop::keep_popover_above(&popover);
    (popover, list)
}

/// Pixels a Launcher level overlaps the level it opens from.
pub const CASCADE_OVERLAP: i32 = -2;

/// Padding above a level's first row (style.css, the same in every size), so
/// the row lines up with the row it opened from.
const CASCADE_PADDING: i32 = 6;

impl App {
    /// Says that the system refused `action`.
    pub fn power_failed(&mut self, action: PowerAction) {
        if let Some(command) = self.window.show(Instant::now()) {
            self.apply(command);
        }
        // Not in Settings, which may be open behind.
        notice::tell_failed(&self.ui.root, "main.failed.power", action.label());
    }

    /// Apps were installed or removed.
    pub fn apps_changed(&mut self) {
        self.apps = load_apps(&self.tx);
        self.app_argv = app_argv(&self.apps);
        self.app_meta = app_meta(&self.apps, &self.app_argv);
        self.rerender_launcher(None);
    }

    /// Row `index` of level `depth` was clicked.
    pub fn tree_click(&mut self, depth: usize, index: usize) -> Option<WindowCommand> {
        if depth == 0 {
            self.nav.focus_moved(Focus::List);
        }
        self.nav.list_clicked();
        let action = self.nav.tree_mut().click(depth, index);
        self.tree_action(action)
    }

    /// The pointer is on row `index` of level `depth`.
    pub fn tree_hover(&mut self, depth: usize, index: usize) {
        let Some(tree) = self.nav.pointer_tree() else {
            return;
        };
        if let Some(token) = tree.hover(depth, index) {
            let t = self.tx.clone();
            glib::timeout_add_local_once(HOVER_DELAY, move || {
                send(&t, Msg::TreeHoverElapsed(token))
            });
        }
        self.sync_tree();
    }

    /// Applies a tree action from pointer input, then mirrors the tree.
    pub fn tree_action(&mut self, action: Option<TreeAction>) -> Option<WindowCommand> {
        let command = match action {
            Some(TreeAction::Open {
                depth,
                index,
                enter,
            }) => {
                self.open_level(depth, index, enter);
                None
            },
            Some(TreeAction::Activate { depth, index }) => self.activate_entry(depth, index),
            // Keys only; pointer input does not produce these.
            Some(TreeAction::Menu { .. } | TreeAction::Edit { .. } | TreeAction::Delete { .. }) => {
                None
            },
            Some(TreeAction::Unhandled) | None => None,
        };
        self.sync_tree();
        command
    }

    /// Rows of Launcher level `depth` (0: the tab's list).
    pub fn level_entries(&self, depth: usize) -> Option<&[Entry]> {
        match depth {
            0 => Some(&self.launcher_rows),
            d => self.cascade.get(d - 1).map(|l| l.entries.as_slice()),
        }
    }

    pub fn level_list(&self, depth: usize) -> Option<&gtk::ListBox> {
        match depth {
            0 => self.ui.lists.get(&Tab::Launcher),
            d => self.cascade.get(d - 1).map(|l| &l.list),
        }
    }

    /// Opens the children of row `index` at `depth` beside it.
    pub fn open_level(&mut self, depth: usize, index: usize, enter: bool) {
        let Some(entry) = self.level_entries(depth).and_then(|e| e.get(index)).cloned() else {
            return;
        };
        let Some(parent) = self.level_list(depth).cloned() else {
            return;
        };
        let Some(row) = parent.row_at_index(index as i32) else {
            return;
        };
        self.truncate_cascade(depth);
        self.read_recent_apps();
        // For the next time, if the popup is pinned.
        self.look_for_gone_files();
        let entries = self.sources().children(&entry);
        let empty = if self.sources().menu_children(&entry).is_some() {
            crate::i18n::t("main.rows.empty")
        } else {
            crate::i18n::t("main.rows.noRecent")
        };
        let (popover, list) = cascade_popover(&parent);
        self.fill_level(&list, depth + 1, &entries, false);
        if entries.is_empty() {
            list.append(&rows::empty_row(empty));
        }
        self.style_scrolled(&list);
        let t = self.tx.clone();
        let d = depth + 1;
        list.connect_row_activated(move |_, r| send(&t, Msg::TreeClick(d, r.index() as usize)));
        track_pointer(&list, d, &self.tx);
        take_rows(&list, DropList::Launcher(d), &self.tx, &self.ui.drop_ok);
        open_menu_on_press(&list, d, &self.tx);
        if point_to_row(&popover, &parent, &row) {
            crate::desktop::open_level(&popover);
        } else {
            // A list that was just filled again has no places for its rows yet.
            // Opened before, the level would move under a resting pointer, and a
            // click would go to the row that was there first.
            let (popover, row) = (popover.downgrade(), row.downgrade());
            parent.add_tick_callback(move |parent, _| match (popover.upgrade(), row.upgrade()) {
                (Some(popover), Some(row))
                    if row.parent().is_some() && popover.parent().is_some() =>
                {
                    if !point_to_row(&popover, parent, &row) {
                        return glib::ControlFlow::Continue;
                    }
                    crate::desktop::open_level(&popover);
                    glib::ControlFlow::Break
                },
                _ => glib::ControlFlow::Break,
            });
        }
        let rows = entries.iter().map(|e| self.sources().row(e)).collect();
        self.nav.tree_mut().push(depth, index, rows, enter);
        self.cascade.push(CascadeLevel {
            popover,
            list,
            entries,
        });
    }

    /// Closes the popovers of levels deeper than `depth`.
    fn truncate_cascade(&mut self, depth: usize) {
        while self.cascade.len() > depth {
            if let Some(level) = self.cascade.pop() {
                level.popover.popdown();
                if self.drag.is_some() {
                    self.parked.push(level.popover);
                } else {
                    level.popover.unparent();
                }
            }
        }
    }

    pub fn close_cascade(&mut self) {
        self.nav.tree_mut().close_all();
        self.sync_tree();
    }

    /// Mirrors the Launcher tree: open popovers, selections, open path.
    pub fn sync_tree(&mut self) {
        let tree = self.nav.tree();
        let depth = tree.depth();
        let active = tree.active();
        let selected: Vec<Option<usize>> = (0..=depth).map(|d| tree.selected(d)).collect();
        let owners: Vec<Option<usize>> = (1..=depth + 1).map(|d| tree.owner(d)).collect();
        self.truncate_cascade(depth);
        for d in 0..=depth {
            let Some(list) = self.level_list(d) else {
                continue;
            };
            if d == active && self.nav.focus() != Focus::Palette {
                list.remove_css_class("uti-tree-inactive");
            } else {
                list.add_css_class("uti-tree-inactive");
            }
            match selected[d].and_then(|i| list.row_at_index(i as i32)) {
                Some(row) => list.select_row(Some(&row)),
                None => list.unselect_all(),
            }
            let mut i = 0;
            while let Some(row) = list.row_at_index(i) {
                if owners[d] == Some(i as usize) {
                    row.add_css_class("uti-path");
                } else {
                    row.remove_css_class("uti-path");
                }
                i += 1;
            }
        }
    }

    /// Re-renders the Launcher, keeping its open levels and selection (or
    /// selecting node `select`).
    pub fn rerender_launcher(&mut self, select: Option<&str>) {
        let open = self.open_path();
        let tree = self.nav.tree();
        let at = (tree.active(), tree.selected(tree.active()).unwrap_or(0));
        self.refresh_launcher();
        self.reopen(&open, select, at);
    }

    /// The open levels as the rows they belong to: a tree node by id, a
    /// generated row by index.
    pub fn open_path(&self) -> Vec<OpenStep> {
        let tree = self.nav.tree();
        (1..=tree.depth())
            .filter_map(|d| {
                let index = tree.owner(d)?;
                Some(match self.level_entries(d - 1)?.get(index)? {
                    Entry::Node(path) => {
                        OpenStep::Node(entry::node_at(&self.launcher.nodes, path)?.id.clone())
                    },
                    _ => OpenStep::Index(index),
                })
            })
            .collect()
    }

    /// Row of `level` that `step` names.
    fn find_step(&self, level: &[Entry], step: &OpenStep) -> Option<usize> {
        match step {
            OpenStep::Index(i) => (*i < level.len()).then_some(*i),
            OpenStep::Node(id) => level.iter().position(|e| match e {
                Entry::Node(path) => {
                    entry::node_at(&self.launcher.nodes, path).is_some_and(|n| n.id == *id)
                },
                _ => false,
            }),
        }
    }

    /// Opens the levels of `open` again (after re-rendering) and selects
    /// node `select` where it is shown, else the row at `at` (depth, index).
    pub fn reopen(&mut self, open: &[OpenStep], select: Option<&str>, at: (usize, usize)) {
        let mut depth = 0;
        for step in open {
            let Some(index) = self.level_entries(depth).and_then(|l| self.find_step(l, step))
            else {
                break;
            };
            self.nav.tree_mut().select(depth, index);
            self.open_level(depth, index, false);
            depth += 1;
        }
        let active = select
            .and_then(|id| {
                (0..=depth).rev().find_map(|d| {
                    let i =
                        self.find_step(self.level_entries(d)?, &OpenStep::Node(id.to_owned()))?;
                    Some((d, i))
                })
            })
            .unwrap_or_else(|| {
                let d = at.0.min(depth);
                let len = self.level_entries(d).map_or(0, <[Entry]>::len);
                (d, at.1.min(len.saturating_sub(1)))
            });
        self.nav.tree_mut().select_near(active.0, active.1);
        self.sync_tree();
    }

    /// Launches Launcher row `index` at `depth` and hides the window.
    pub fn activate_entry(&mut self, depth: usize, index: usize) -> Option<WindowCommand> {
        let entry = self.level_entries(depth)?.get(index)?.clone();
        let started = match &entry {
            Entry::Node(path) => {
                let src = self.sources();
                if let Some(a) = src.app_at(path) {
                    self.launch_app(a, None)
                } else if let Some(action) = src.power_at(path) {
                    self.power(action);
                    true
                } else {
                    match &entry::node_at(&self.launcher.nodes, path)?.kind {
                        NodeKind::File { path, .. } => {
                            self.open_uri(&gfile(&places::expand(path, &self.home)).uri())
                        },
                        NodeKind::Url { url, .. } => self.open_uri(url),
                        _ => {
                            let item = entry::command_at(&self.launcher.nodes, path)?;
                            spawn(&item.command, &item.args, None)
                        },
                    }
                }
            },
            Entry::Recent {
                opener: Opener::Default,
                file,
            } => self.open_uri(&gio::File::for_path(&file.path).uri()),
            Entry::Listed { path, .. } | Entry::OpenDir(path) | Entry::More { dir: path, .. } => {
                self.open_uri(&gfile(path).uri())
            },
            Entry::Gap | Entry::Category(_) => return None,
            Entry::Recent {
                opener: Opener::Command(command),
                file,
            } => {
                let item = entry::command_at(&self.launcher.nodes, command)?;
                spawn(&item.command, &item.args, Some(&file.path))
            },
            Entry::Recent {
                opener: Opener::App(a),
                file,
            } => self.launch_app(*a, Some(&file.path)),
            Entry::App(a) => self.launch_app(*a, None),
            Entry::Power(action) => {
                self.power(*action);
                true
            },
        };
        if !started {
            // It stays open, to say so.
            self.tell("main.failed.start", &self.entry_text(&entry, false).0);
            return None;
        }
        self.close_cascade();
        self.window.hide()
    }

    /// Opens `uri` with its default app; only logs it with `UTI_DRY_OPEN`
    /// (e2e checks). `false` if no app could start.
    fn open_uri(&self, uri: &str) -> bool {
        if crate::sys::dry_open(uri) {
            return true;
        }
        let context = gtk::prelude::WidgetExt::display(&self.ui.root).app_launch_context();
        if dev_sandbox() {
            for var in SANDBOX_VARS {
                context.unsetenv(var);
            }
        }
        if let Err(e) = gio::AppInfo::launch_default_for_uri(uri, Some(&context)) {
            eprintln!("Failed to open a file or link: {e}");
            return false;
        }
        true
    }

    /// Launches installed app `index`, with `file` when given; `false` if it
    /// could not start.
    fn launch_app(&self, index: usize, file: Option<&str>) -> bool {
        let Some(app) = self.apps.get(index) else {
            return false;
        };
        let context = gtk::prelude::WidgetExt::display(&self.ui.root).app_launch_context();
        if dev_sandbox() {
            for var in SANDBOX_VARS {
                context.unsetenv(var);
            }
        }
        let files: Vec<gio::File> = file.into_iter().map(gio::File::for_path).collect();
        if debug_keys() {
            eprintln!("DEBUG launch {:?} {file:?}", Some(crate::sys::apps::id(app)));
        }
        if let Err(e) = crate::sys::apps::launch(app, &files, context.upcast_ref()) {
            eprintln!("Failed to launch {}: {e}", app.name());
            return false;
        }
        true
    }

    /// Performs `action`; only logs it with `UTI_DRY_POWER` (e2e checks).
    pub fn power(&self, action: PowerAction) {
        let t = self.tx.clone();
        // Once the popup is hidden, which would hide it again.
        let failed = move || {
            glib::timeout_add_local_once(MENU_SETTLE, move || send(&t, Msg::PowerFailed(action)));
        };
        if crate::sys::has_to_fail("power") {
            return failed();
        }
        crate::sys::power::run(action, std::env::var_os("UTI_DRY_POWER").is_some(), failed);
    }

    /// Rows come from the tree, installed apps and their recent files.
    pub fn sources(&self) -> Sources<'_> {
        Sources {
            nodes: &self.launcher.nodes,
            apps: &self.app_meta,
            recent_apps: &self.recent_apps,
            list_dir: &read_dir,
            home: &self.home,
        }
    }

    /// Has recent files looked at in the background, for the lists opened next.
    pub fn look_for_gone_files(&self) {
        recent_files::look_for_gone(crate::launcher::history_sources(&self.launcher.nodes));
    }

    /// Reads which apps have recent files (once per level built).
    fn read_recent_apps(&mut self) {
        self.recent_apps = recent_files::get_available_apps().into_iter().collect();
    }

    /// Recomputes the Launcher tab's rows: the tree's root, or while
    /// searching, matching commands of the whole tree and installed apps.
    /// Closes the open levels.
    pub fn refresh_launcher(&mut self) {
        // Levels are popovers parented to the rows' lists, which
        // `remove_all` would try (and fail) to remove.
        self.truncate_cascade(0);
        self.unpark();
        let query = self.tabs.get(&Tab::Launcher).map(|d| d.query.clone()).unwrap_or_default();
        let searching = !query.trim().is_empty();
        self.read_recent_apps();
        self.launcher_rows = if searching {
            let sources = self.sources();
            let candidates = sources.searchable();
            let texts: Vec<SearchText<'_>> = candidates
                .iter()
                .map(|c| SearchText {
                    name: &c.name,
                    description: c.description,
                    installed: matches!(c.entry, Entry::App(_)),
                })
                .collect();
            rank(&texts, &query).into_iter().map(|i| candidates[i].entry.clone()).collect()
        } else {
            self.sources().root_entries()
        };
        if let Some(data) = self.tabs.get_mut(&Tab::Launcher) {
            data.visible = (0..self.launcher_rows.len()).collect();
        }
        let rows = self.launcher_rows.iter().map(|e| self.sources().row(e)).collect();
        self.nav.set_launcher_rows(rows);
        if let Some(list) = self.ui.lists.get(&Tab::Launcher) {
            self.fill_level(list, 0, &self.launcher_rows, searching);
            if self.launcher_rows.is_empty() {
                list.set_placeholder(Some(&lists::empty_page(Tab::Launcher, searching)));
            }
        }
        self.sync_tree();
        if self.nav.tab() == Tab::Launcher && self.ui.root.is_visible() {
            self.sync_focus();
        }
    }

    /// Renders Launcher rows into `list`; `searching` shows each command's
    /// folders as its tooltip.
    fn fill_level(&self, list: &gtk::ListBox, depth: usize, entries: &[Entry], searching: bool) {
        list.remove_all();
        let rows: Vec<Row> = entries.iter().map(|e| self.sources().row(e)).collect();
        for (index, (entry, row)) in entries.iter().zip(&rows).enumerate() {
            if !row.selectable {
                let r = rows::separator_row();
                if !searching && self.sources().drag(entry).is_some() {
                    drag_rows(&r, DropList::Launcher(depth), index, &self.tx, &self.ui.pin);
                }
                list.append(&r);
                continue;
            }
            let (text, tooltip) = self.entry_text(entry, searching);
            let spec = RowSpec {
                hint: None,
                icon: Some(self.entry_icon(entry)),
                text: &text,
                tooltip: &tooltip,
                // Folders open their items; launchable rows their recent files.
                branch: row.branch.then_some(if row.activates {
                    Branch::RecentFiles
                } else {
                    Branch::Folder
                }),
            };
            let r = rows::build_row(&spec);
            if !searching && self.sources().drag(entry).is_some() {
                drag_rows(&r, DropList::Launcher(depth), index, &self.tx, &self.ui.pin);
            }
            list.append(&r);
        }
    }

    /// Icon of a Launcher row: folders and file types by theme name, apps
    /// their own, categories and power actions their symbolic icons; a
    /// command its `icon`, else the icon of the installed app it starts,
    /// else a generic one.
    fn entry_icon(&self, entry: &Entry) -> gio::Icon {
        let themed = |names: &[&str]| gio::ThemedIcon::from_names(names).upcast::<gio::Icon>();
        let generic = || themed(&["application-x-executable"]);
        let app_icon =
            |a: usize| self.apps.get(a).and_then(crate::sys::apps::icon).unwrap_or_else(generic);
        match entry {
            Entry::Node(path) => {
                match entry::node_at(&self.launcher.nodes, path).map(|n| &n.kind) {
                    Some(NodeKind::Folder { .. }) => themed(&["folder"]),
                    Some(NodeKind::Apps { category, .. }) => {
                        themed(&[category.map_or("uti-view-app-grid-symbolic", Category::icon)])
                    },
                    Some(NodeKind::Power { action, .. }) => {
                        themed(&[action.map_or("uti-system-shutdown-symbolic", PowerAction::icon)])
                    },
                    Some(NodeKind::App {
                        icon: Some(icon), ..
                    }) => named_icon(icon, &self.home),
                    Some(NodeKind::App { .. }) => {
                        self.sources().app_at(path).map_or_else(generic, app_icon)
                    },
                    Some(
                        NodeKind::File {
                            icon: Some(icon), ..
                        }
                        | NodeKind::Directory {
                            icon: Some(icon), ..
                        }
                        | NodeKind::Url {
                            icon: Some(icon), ..
                        },
                    ) => named_icon(icon, &self.home),
                    Some(NodeKind::File { path, .. }) => file_icon(path),
                    Some(NodeKind::Directory { path, .. }) => {
                        themed(places::dir_icons(path, &self.home, &self.places.user))
                    },
                    Some(NodeKind::Url { url, .. }) => {
                        let scheme = url.split(':').next().unwrap_or("https");
                        gio::AppInfo::default_for_uri_scheme(scheme)
                            .and_then(|a| a.icon())
                            .unwrap_or_else(|| themed(&["uti-web-browser-symbolic"]))
                    },
                    Some(NodeKind::Recent { .. }) => themed(&["uti-document-open-recent-symbolic"]),
                    Some(NodeKind::Command(c)) => {
                        if let Some(icon) = &c.icon {
                            return named_icon(icon, &self.home);
                        }
                        match_command(&c.command, &c.args, &self.app_argv)
                            .and_then(|i| crate::sys::apps::icon(self.apps.get(i)?))
                            .unwrap_or_else(generic)
                    },
                    _ => generic(),
                }
            },
            Entry::Category(c) => themed(&[c.icon()]),
            Entry::Power(p) => themed(&[p.icon()]),
            Entry::Recent { file, .. } => file_icon(&file.path),
            Entry::App(a) => app_icon(*a),
            Entry::Listed { path, dir: true } => {
                themed(places::dir_icons(path, &self.home, &self.places.user))
            },
            Entry::Listed { path, .. } => file_icon(path),
            Entry::OpenDir(_) => themed(&["folder-open"]),
            Entry::More { .. } => themed(&["uti-view-more-horizontal-symbolic"]),
            Entry::Gap => generic(),
        }
    }

    /// Label and tooltip of a Launcher row.
    pub fn entry_text(&self, entry: &Entry, searching: bool) -> (String, String) {
        let src = self.sources();
        let app_text = |a: usize| {
            self.app_meta
                .get(a)
                .map_or_else(Default::default, |app| (app.name.clone(), app.description.clone()))
        };
        match entry {
            Entry::Node(path) => {
                let name = src.node_name(path).unwrap_or_default().to_string();
                let tip = match entry::node_at(&self.launcher.nodes, path).map(|n| &n.kind) {
                    _ if searching => src.breadcrumb(path),
                    Some(NodeKind::Command(c)) => c.command.clone(),
                    Some(NodeKind::File { path, .. } | NodeKind::Directory { path, .. }) => {
                        path.clone()
                    },
                    Some(NodeKind::Url { url, .. }) => url.clone(),
                    Some(NodeKind::App { .. }) => {
                        src.app_at(path).map(|a| app_text(a).1).unwrap_or_default()
                    },
                    _ => name.clone(),
                };
                (name, tip)
            },
            Entry::Category(c) => (c.label().to_string(), c.label().to_string()),
            Entry::Power(p) => (p.label().to_string(), p.label().to_string()),
            Entry::Recent { file, .. } => (file.name.clone(), file.path.clone()),
            Entry::App(a) => app_text(*a),
            Entry::Listed { path, .. } => (places::base_name(path), path.clone()),
            Entry::OpenDir(path) => {
                (crate::i18n::t("main.rows.openThisFolder").to_string(), path.clone())
            },
            Entry::More { dir, hidden } => (
                crate::i18n::t("main.rows.more").replace("{n}", &hidden.to_string()),
                dir.clone(),
            ),
            Entry::Gap => Default::default(),
        }
    }
}
