//! Changing launcher items: what their context menu does, and the question before a folder is deleted

use adw::prelude::*;
use gtk::{gio, glib};

use super::menu::MENU_SETTLE;
use crate::app::{send, App, Msg};
use crate::launcher::edit;
use crate::launcher::entry::{self, Entry};
use crate::launcher::{get_launcher_config_path, LauncherNode, NodeKind};
use crate::state::editor::{EditTarget, NewNode};
use crate::state::menu::MenuItem;
use crate::state::settings::SettingsPage;
use crate::state::undo::Change;
use crate::sys::places::gfile;
use crate::ui::notice::{self, focus_cancel};

/// Response id of the delete button of [`delete_folder_dialog`].
const DELETE_RESPONSE: &str = "delete";

/// Asks before deleting a folder with its items: `title`, `body` and the
/// cancel and delete button labels. Enter cancels: deleting takes a choice.
fn delete_folder_dialog(title: &str, body: &str, cancel: &str, delete: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::new(Some(title), Some(body));
    dialog.add_responses(&[("cancel", cancel), (DELETE_RESPONSE, delete)]);
    dialog.set_response_appearance(DELETE_RESPONSE, adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    focus_cancel(&dialog, cancel);
    dialog
}

impl App {
    /// The question whether to delete folder `id` was answered: `None` for no.
    pub fn delete_confirmed(&mut self, id: Option<String>) {
        if let Some(id) = id {
            self.delete_node(&id);
        }
        self.nav.menu_closed();
        self.sync_focus();
        let t = self.tx.clone();
        glib::timeout_add_local_once(MENU_SETTLE, move || send(&t, Msg::MenuSettled));
    }

    /// F2 / Delete on a Launcher row: the first of `items` its menu has.
    pub fn launcher_key(&mut self, items: &[MenuItem], depth: usize, index: usize) {
        let sections = self.menu_sections(depth, index);
        let has = |item: &MenuItem| sections.iter().flatten().any(|e| e == item);
        if let Some(item) = items.iter().find(|i| has(i)) {
            self.launcher_action(*item, depth, index);
        }
    }

    /// The rows the open levels belong to, from the root to level `depth`.
    pub fn owners(&self, depth: usize) -> Vec<&Entry> {
        let tree = self.nav.tree();
        (1..=depth)
            .filter_map(|d| self.level_entries(d - 1)?.get(tree.owner(d)?))
            .collect()
    }

    /// Runs a Launcher menu entry on row `index` of level `depth`.
    pub fn launcher_action(&mut self, item: MenuItem, depth: usize, index: usize) {
        let Some(level) = self.level_entries(depth) else {
            return;
        };
        let entry = level.get(index).cloned();
        let node_id = match &entry {
            Some(Entry::Node(path)) => {
                entry::node_at(&self.launcher.nodes, path).map(|n| n.id.clone())
            },
            _ => None,
        };
        let new_place = || self.sources().new_place(&self.owners(depth), entry.as_ref());
        match item {
            MenuItem::Edit => {
                if let Some(id) = node_id {
                    self.open_editor(EditTarget::Node(id));
                }
            },
            MenuItem::AddFolder
            | MenuItem::AddCommand
            | MenuItem::AddFile
            | MenuItem::AddDirectory
            | MenuItem::AddUrl => {
                let kind = match item {
                    MenuItem::AddFolder => NewNode::Folder,
                    MenuItem::AddFile => NewNode::File,
                    MenuItem::AddDirectory => NewNode::Directory,
                    MenuItem::AddUrl => NewNode::Url,
                    _ => NewNode::Command,
                };
                if let Some(place) = new_place() {
                    let anchor = edit::anchor_of(&self.launcher.nodes, &place);
                    self.open_editor(EditTarget::NewNode(kind, anchor));
                }
            },
            MenuItem::AddSeparator => {
                if let Some(place) = new_place() {
                    let node = LauncherNode::new(NodeKind::Separator);
                    let id = node.id.clone();
                    self.edit_launcher(Some(id), |nodes| edit::insert(nodes, &place, node));
                }
            },
            MenuItem::MoveUp | MenuItem::MoveDown => {
                let Some(id) = node_id else {
                    return;
                };
                let delta = if item == MenuItem::MoveUp { -1 } else { 1 };
                let apps = self.app_meta.clone();
                let shown = move |n: &LauncherNode| entry::node_shown(&apps, n);
                self.edit_launcher(Some(id.clone()), |nodes| {
                    edit::move_by(nodes, &id, delta, shown)
                });
            },
            MenuItem::Delete => {
                let Some(id) = node_id else {
                    return;
                };
                if edit::descendants(&self.launcher.nodes, &id) > 0 {
                    self.confirm_delete(&id, depth, index);
                } else {
                    self.delete_node(&id);
                }
            },
            MenuItem::AddToLauncher => {
                let Some(kind) = entry.as_ref().and_then(|e| self.sources().node_for(e)) else {
                    return;
                };
                let place = self.sources().add_place(&self.owners(depth));
                let node = LauncherNode::new(kind);
                self.edit_launcher(None, |nodes| edit::insert(nodes, &place, node));
            },
            MenuItem::OpenFolder | MenuItem::CopyPath | MenuItem::RemoveFromHistory => {
                match entry {
                    Some(Entry::Recent { file, .. }) => self.recent_action(item, &file.path),
                    Some(Entry::Listed { path, .. }) => self.recent_action(item, &path),
                    _ => {},
                }
            },
            MenuItem::AllItems => {
                if let Some(place) = new_place() {
                    let anchor = edit::anchor_of(&self.launcher.nodes, &place);
                    self.open_palette(anchor);
                }
            },
            MenuItem::FixConfig => self.open_settings(SettingsPage::Launcher),
            _ => {},
        }
    }

    /// Open Folder, Copy Path or Remove from History for a recent file.
    fn recent_action(&mut self, item: MenuItem, path: &str) {
        let file = gfile(path);
        match item {
            MenuItem::OpenFolder => {
                self.desktop.leaving();
                if crate::sys::dry_open(&format!("folder of {path}")) {
                    return;
                }
                let (root, name) = (self.ui.root.clone(), path.to_owned());
                gtk::FileLauncher::new(Some(&file)).open_containing_folder(
                    Some(&self.ui.root),
                    None::<&gio::Cancellable>,
                    move |r| {
                        if let Err(e) = r {
                            notice::not_opened(&root, &name, &e);
                        }
                    },
                );
            },
            MenuItem::CopyPath => self.ui.root.clipboard().set_text(path),
            MenuItem::RemoveFromHistory => {
                let t = self.tx.clone();
                let done = move || send(&t, Msg::LauncherRefresh);
                if let Err(e) = crate::sys::recent::remove(path, done) {
                    eprintln!("Failed to remove a recent file: {e}");
                }
            },
            _ => {},
        }
    }

    /// Asks before deleting folder `id` (row `index` of level `depth`) with
    /// its items.
    fn confirm_delete(&mut self, id: &str, depth: usize, index: usize) {
        let Some(node) = edit::find(&self.launcher.nodes, id) else {
            return;
        };
        let name = match &node.kind {
            NodeKind::Folder { name, .. } => name.clone(),
            _ => return,
        };
        let count = edit::descendants(&self.launcher.nodes, id);
        let t = crate::i18n::t;
        let dialog = delete_folder_dialog(
            &t("launcher.editor.deleteFolder").replace("{name}", &name),
            &t("launcher.editor.deleteFolderBody").replace("{count}", &count.to_string()),
            t("launcher.editor.cancel"),
            t("launcher.editor.delete"),
        );
        let (t, id) = (self.tx.clone(), id.to_owned());
        dialog.connect_response(None, move |_, response| {
            let confirmed = (response == DELETE_RESPONSE).then(|| id.clone());
            send(&t, Msg::DeleteConfirmed(confirmed));
        });
        self.nav.tree_mut().select(depth, index);
        self.nav.menu_opened();
        self.window.popover_opened();
        crate::desktop::present_dialog(&dialog, self.ui.root.upcast_ref());
        self.question = dialog.downgrade();
    }

    /// Applies `edit` to the launcher tree and saves it, then re-renders
    /// the Launcher keeping the open levels and selecting node `select`;
    /// `false` when nothing was saved.
    pub fn edit_launcher(
        &mut self,
        select: Option<String>,
        edit: impl FnOnce(&mut Vec<LauncherNode>) -> bool,
    ) -> bool {
        let open = self.open_path();
        let tree = self.nav.tree();
        let at = (tree.active(), tree.selected(tree.active()).unwrap_or(0));
        let path = get_launcher_config_path();
        // The rows shown are of the file as it was, also if the edit fails.
        let reloaded = self.launcher.reload_if_changed(&path);
        let saved = match self.launcher.edit(&path, edit) {
            Ok(false) if !reloaded => return false,
            Ok(saved) => saved,
            Err(e) => {
                self.not_saved("launcher.json", &e);
                false
            },
        };
        self.refresh_launcher();
        self.reopen(&open, select.as_deref(), at);
        if let Some(settings) = &self.settings {
            settings.set_launcher(&self.launcher);
        }
        saved
    }

    /// Deletes launcher node `id`, with the items of a folder.
    fn delete_node(&mut self, id: &str) {
        let mut removed = None;
        let saved = self.edit_launcher(None, |nodes| {
            removed = edit::place_of(nodes, id).zip(edit::remove(nodes, id));
            removed.is_some()
        });
        if let Some((place, node)) = removed.filter(|_| saved) {
            self.offer_undo(Change::Node(place, node));
        }
    }
}
