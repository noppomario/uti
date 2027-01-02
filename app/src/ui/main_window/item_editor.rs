//! Opens the item editor beside the popup (ADR-043) and saves what its form (`item_form.rs`) returns

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::item_form;
use super::menu::MENU_SETTLE;
use crate::app::{send, App, Msg};
use crate::launcher::edit;
use crate::launcher::{LauncherNode, NodeKind};
use crate::state::editor::EditTarget;
use crate::state::window::WindowCommand;
use crate::ui::main_window::item_form::{EditorEvent, EditorUi, Saved};

/// How long the focus may take to come back once a file chooser closed.
const DIALOG_SETTLE: std::time::Duration = std::time::Duration::from_millis(1500);

/// The open item editor (ADR-043).
pub struct OpenEditor {
    pub ui: EditorUi,
    target: EditTarget,
    /// [`EditTarget::debug_name`].
    pub name: String,
}

impl App {
    /// Opens the item editor for `target` beside the popup (ADR-043),
    /// closing the palette or another editor.
    pub fn open_editor(&mut self, target: EditTarget) {
        self.close_editor();
        self.nav.close_palette();
        self.sync_palette();
        let t = self.tx.clone();
        let on_event: item_form::OnEvent = Rc::new(move |e| send(&t, Msg::Editor(e)));
        let width = self.size().panel_width();
        let parent = &self.ui.toolbar;
        let (ui, kind) = match &target {
            EditTarget::Snippet(_) | EditTarget::NewSnippet(_) => {
                let item = match &target {
                    EditTarget::Snippet(id) => {
                        match self.snippets.items.iter().find(|i| i.id == *id) {
                            Some(item) => Some(item),
                            None => return,
                        }
                    },
                    _ => None,
                };
                let title = crate::i18n::t(target.title_key(&NodeKind::Separator));
                let ui = item_form::snippet_editor(parent, title, item, width, on_event);
                (ui, NodeKind::Separator)
            },
            EditTarget::Node(_) | EditTarget::NewNode(..) => {
                if !self.launcher.editable() {
                    return;
                }
                let kind = match &target {
                    EditTarget::Node(id) => match edit::find(&self.launcher.nodes, id) {
                        Some(node) => node.kind.clone(),
                        None => return,
                    },
                    EditTarget::NewNode(new, _) => new.template(),
                    _ => unreachable!("snippets above"),
                };
                let app = match &kind {
                    NodeKind::App { desktop_id, .. } => {
                        self.app_meta.iter().find(|a| a.id == *desktop_id)
                    },
                    _ => None,
                };
                let title = crate::i18n::t(target.title_key(&kind));
                let root = self.ui.root.clone();
                let Some(ui) = item_form::node_editor(
                    parent,
                    &root,
                    title,
                    kind.clone(),
                    app,
                    width,
                    on_event,
                ) else {
                    return;
                };
                (ui, kind)
            },
        };
        ui.show(self.ui.toolbar.height());
        let name = target.debug_name(&kind);
        self.editor = Some(OpenEditor { ui, target, name });
    }

    /// Closes the item editor without saving; keys go back to the popup.
    pub fn close_editor(&mut self) {
        if let Some(e) = self.editor.take() {
            // While its field still has a window: on Windows the input
            // method otherwise keeps using the field after it is gone.
            gtk::prelude::GtkWindowExt::set_focus(&self.ui.root, None::<&gtk::Widget>);
            e.ui.popover.popdown();
            e.ui.popover.unparent();
            self.sync_focus();
        }
    }

    pub fn editor_event(&mut self, event: EditorEvent) -> Option<WindowCommand> {
        match event {
            EditorEvent::Cancel => self.close_editor(),
            EditorEvent::Save(saved) => {
                let target = self.editor.as_ref().map(|e| e.target.clone())?;
                if self.save_edit(target, saved) {
                    self.close_editor();
                } else if let Some(editor) = &self.editor {
                    editor.ui.show_not_saved();
                }
            },
            // The chooser takes focus from the popup, like a menu (ADR-036).
            EditorEvent::Dialog(true) => self.window.popover_opened(),
            EditorEvent::Dialog(false) => {
                let t = self.tx.clone();
                let root = self.ui.root.clone();
                let mut waited = MENU_SETTLE;
                // The desktop gives the focus back, a slow one later.
                glib::timeout_add_local(MENU_SETTLE, move || {
                    if !root.is_active() && waited < DIALOG_SETTLE {
                        waited += MENU_SETTLE;
                        return glib::ControlFlow::Continue;
                    }
                    send(&t, Msg::DialogSettled);
                    glib::ControlFlow::Break
                });
            },
        }
        None
    }

    /// Saves what the editor of `target` returned; `false` if it cannot.
    fn save_edit(&mut self, target: EditTarget, saved: Saved) -> bool {
        match (target, saved) {
            (EditTarget::Node(id), Saved::Node(kind)) => {
                self.edit_launcher(Some(id.clone()), |nodes| {
                    // Also when nothing was changed in it.
                    let there = edit::find(nodes, &id).is_some();
                    edit::update(nodes, &id, kind);
                    there
                })
            },
            (EditTarget::NewNode(_, anchor), Saved::Node(kind)) => {
                let node = LauncherNode::new(kind);
                let id = node.id.clone();
                self.edit_launcher(Some(id), |nodes| {
                    let place = edit::resolve(nodes, &anchor);
                    edit::insert(nodes, &place, node)
                })
            },
            (EditTarget::Snippet(id), Saved::Snippet { label, value }) => {
                let saved = self.edit_snippets(|s| s.update(&id, label, value));
                self.select_snippet(&id);
                saved
            },
            (EditTarget::NewSnippet(before), Saved::Snippet { label, value }) => {
                let mut id = String::new();
                let saved = self.edit_snippets(|s| {
                    id = s.add(value, label);
                    s.move_before(&id, before.as_deref());
                    true
                });
                self.select_snippet(&id);
                saved
            },
            _ => false,
        }
    }
}
