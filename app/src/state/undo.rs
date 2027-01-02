//! What is offered to be undone (no GTK types)

use crate::clipboard::ClipboardItem;
use crate::launcher::edit::Place;
use crate::launcher::LauncherNode;
use crate::snippets::SnippetItem;

/// What can be undone: something deleted with where it was, or the id of a
/// snippet added from the history.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Copy(usize, ClipboardItem),
    Snippet(usize, SnippetItem),
    Node(Place, LauncherNode),
    Added(String),
}

impl Change {
    fn added(&self) -> bool {
        matches!(self, Change::Added(_))
    }
}

/// The changes that one button undoes: all deleted, or all added.
#[derive(Debug, Default)]
pub struct Offer {
    /// The first first.
    changes: Vec<Change>,
    /// Number of the button shown last.
    shown: u64,
}

impl Offer {
    /// Offers `change` too, together with what is still offered of its kind.
    pub fn add(&mut self, change: Change) {
        self.changes.retain(|c| c.added() == change.added());
        self.changes.push(change);
    }

    /// Whether they were added, not deleted, and how many they are.
    pub fn shows(&self) -> (bool, usize) {
        (self.changes.last().is_some_and(Change::added), self.changes.len())
    }

    /// A new button offers them: its number, for [`Offer::gone`].
    pub fn show(&mut self) -> u64 {
        self.shown += 1;
        self.shown
    }

    /// The button `number` went away, and with it what it offered. One that
    /// went because another took its place ends nothing.
    pub fn gone(&mut self, number: u64) {
        if number == self.shown {
            self.changes.clear();
        }
    }

    /// Undoes them with `undo`, the last first: each item then has the place it
    /// had. Those for which it answers `false`, as they cannot be saved now, stay
    /// offered.
    ///
    /// # Returns
    ///
    /// `true` if something is still offered, and needs a new button.
    pub fn undo(&mut self, mut undo: impl FnMut(&Change) -> bool) -> bool {
        let mut failed: Vec<Change> = std::mem::take(&mut self.changes)
            .into_iter()
            .rev()
            .filter(|c| !undo(c))
            .collect();
        failed.reverse();
        self.changes = failed;
        !self.changes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deleted(at: usize) -> Change {
        let item = SnippetItem {
            id: at.to_string(),
            label: None,
            value: String::new(),
            extra: Default::default(),
        };
        Change::Snippet(at, item)
    }

    fn added(id: &str) -> Change {
        Change::Added(id.to_owned())
    }

    #[test]
    fn what_is_deleted_one_after_another_is_undone_together() {
        let mut offer = Offer::default();
        offer.add(deleted(1));
        offer.add(deleted(2));
        assert_eq!(offer.shows(), (false, 2));
    }

    #[test]
    fn deleted_and_added_are_not_mixed() {
        let mut offer = Offer::default();
        offer.add(deleted(1));
        offer.add(added("a"));
        assert_eq!(offer.shows(), (true, 1));
        offer.add(added("b"));
        assert_eq!(offer.shows(), (true, 2));
        offer.add(deleted(3));
        assert_eq!(offer.shows(), (false, 1));
    }

    #[test]
    fn the_last_is_undone_first() {
        let mut offer = Offer::default();
        offer.add(deleted(1));
        offer.add(deleted(2));
        let mut order = Vec::new();
        let left = offer.undo(|c| {
            order.push(c.clone());
            true
        });
        assert_eq!(order, [deleted(2), deleted(1)]);
        assert!(!left);
        assert_eq!(offer.shows(), (false, 0));
    }

    #[test]
    fn what_cannot_be_saved_stays_offered_in_its_order() {
        let mut offer = Offer::default();
        for at in 1..=3 {
            offer.add(deleted(at));
        }
        assert!(offer.undo(|c| *c == deleted(2)));
        assert_eq!(offer.changes, [deleted(1), deleted(3)]);
    }

    #[test]
    fn an_offer_ends_with_its_button() {
        let mut offer = Offer::default();
        offer.add(deleted(1));
        let button = offer.show();
        offer.gone(button);
        assert_eq!(offer.shows(), (false, 0));
    }

    #[test]
    fn a_button_replaced_by_another_ends_nothing() {
        let mut offer = Offer::default();
        offer.add(deleted(1));
        let old = offer.show();
        assert!(offer.undo(|_| false), "the click takes the button away");
        let new = offer.show();
        offer.gone(old);
        assert_eq!(offer.shows(), (false, 1));
        offer.gone(new);
        assert_eq!(offer.shows(), (false, 0));
    }
}
