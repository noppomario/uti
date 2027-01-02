//! The offer to undo

use adw::prelude::*;

use crate::app::{send, App, Msg};
use crate::i18n::t;
use crate::launcher::edit;
use crate::state::list::Tab;
use crate::state::undo::Change;
use crate::ui::notice::{self, button};

/// Says `title` at the bottom of `window`, with a button that calls `on_undo`;
/// `on_gone` once that is no longer offered.
fn offer_undo(
    window: &adw::ApplicationWindow,
    title: &str,
    on_undo: impl Fn() + 'static,
    on_gone: impl Fn() + 'static,
) -> Option<adw::Toast> {
    let overlay = window.content().and_downcast::<adw::ToastOverlay>()?;
    let toast = adw::Toast::builder().title(title).button_label(t("main.undo.button")).build();
    toast.connect_button_clicked(move |_| on_undo());
    toast.connect_dismissed(move |_| on_gone());
    overlay.add_toast(toast.clone());
    Some(toast)
}

/// The button of [`offer_undo`] in `window`, while it is offered (for e2e tests).
pub fn undo_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    let overlay = window.content().and_downcast::<adw::ToastOverlay>()?;
    std::iter::successors(overlay.first_child(), gtk::Widget::next_sibling)
        .filter(|child| Some(child) != overlay.child().as_ref())
        .find_map(|toast| button(&toast, t("main.undo.button")))
}

impl App {
    /// Offers for some seconds to undo `change` ([`Offer::add`](crate::state::undo::Offer::add)).
    pub fn offer_undo(&mut self, change: Change) {
        self.undo_offer.add(change);
        notice::tell_nothing(&self.ui.root);
        self.show_undo();
    }

    /// Shows the button that undoes what is offered, after what is told now.
    fn show_undo(&mut self) {
        let title = match self.undo_offer.shows() {
            (true, 1) => t("main.undo.added").to_owned(),
            (true, n) => t("main.undo.addedMore").replace("{count}", &n.to_string()),
            (false, 1) => t("main.undo.deleted").to_owned(),
            (false, n) => t("main.undo.deletedMore").replace("{count}", &n.to_string()),
        };
        let (undo, gone, number) = (self.tx.clone(), self.tx.clone(), self.undo_offer.show());
        self.undo_toast = offer_undo(
            &self.ui.root,
            &title,
            move || send(&undo, Msg::Undo),
            move || send(&gone, Msg::UndoGone(number)),
        );
    }

    /// Undoes what is offered ([`Offer::undo`](crate::state::undo::Offer::undo)).
    pub fn undo(&mut self) {
        if let Some(toast) = self.undo_toast.take() {
            toast.dismiss();
        }
        let mut offer = std::mem::take(&mut self.undo_offer);
        let left = offer.undo(|change| self.undo_change(change));
        self.undo_offer = offer;
        if left {
            self.show_undo();
        }
        self.sync_focus();
    }

    /// Undoes `change` and selects its row; `false` if that cannot be saved.
    fn undo_change(&mut self, change: &Change) -> bool {
        let (tab, id) = match change {
            Change::Copy(at, item) => {
                self.history.restore(*at, item.clone());
                self.save_history();
                self.refresh(Tab::Clipboard);
                (Tab::Clipboard, &item.id)
            },
            Change::Snippet(at, item) => {
                self.edit_snippets(|s| s.restore(*at, item.clone()));
                if !self.snippets.items.iter().any(|i| i.id == item.id) {
                    return false;
                }
                (Tab::Snippets, &item.id)
            },
            Change::Node(place, node) => {
                self.edit_launcher(Some(node.id.clone()), |nodes| {
                    edit::restore(nodes, place, node.clone())
                });
                return edit::find(&self.launcher.nodes, &node.id).is_some();
            },
            Change::Added(id) => {
                self.edit_snippets(|s| s.remove(id).is_some());
                return !self.snippets.items.iter().any(|i| i.id == *id);
            },
        };
        if self.nav.tab() == tab {
            if let Some(row) = self.row_of(tab, id) {
                self.nav.set_selected(tab, row);
            }
        }
        true
    }
}
