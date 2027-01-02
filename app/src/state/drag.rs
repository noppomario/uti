//! Which drag a late signal is about (no GTK types)
//!
//! The end of a drag can come late or not at all, so some signals are sent
//! after a while. By then another drag may have begun.

use std::cell::Cell;
use std::rc::Rc;

/// Counts the drags of uti's rows; clones count together.
#[derive(Debug, Clone, Default)]
pub struct Drags {
    begun: Rc<Cell<u64>>,
    /// Each leave and return of the pointer in a drag from another app.
    moves: Rc<Cell<u64>>,
}

/// The drag that went on when this was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DragId(u64);

impl Drags {
    /// A drag of one of uti's rows begins.
    pub fn begin(&self) {
        self.begun.set(self.begun.get() + 1);
        self.over();
    }

    /// The drag begun last.
    pub fn current(&self) -> DragId {
        DragId(self.begun.get())
    }

    /// Whether no other drag began since `drag` was taken: only then a signal
    /// that it has ended may be used.
    pub fn is_current(&self, drag: DragId) -> bool {
        self.current() == drag
    }

    /// The drag is over a list (again).
    pub fn over(&self) {
        self.moves.set(self.moves.get() + 1);
    }

    /// The drag left a list: a token for [`Drags::stayed_away`].
    pub fn left(&self) -> u64 {
        self.over();
        self.moves.get()
    }

    /// Whether the drag has not come back since it left with `token`.
    pub fn stayed_away(&self, token: u64) -> bool {
        self.moves.get() == token
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_an_old_drag_does_not_end_the_next() {
        let drags = Drags::default();
        drags.begin();
        let first = drags.current();
        let later = drags.clone();
        assert!(later.is_current(first));
        drags.begin();
        assert!(!later.is_current(first));
        assert!(later.is_current(drags.current()));
    }

    #[test]
    fn a_drag_that_left_and_came_back_goes_on() {
        let drags = Drags::default();
        drags.begin();
        let left = drags.left();
        assert!(drags.stayed_away(left));
        drags.over();
        assert!(!drags.stayed_away(left));
    }

    #[test]
    fn only_the_last_leave_counts() {
        let drags = Drags::default();
        let first = drags.left();
        let second = drags.left();
        assert!(!drags.stayed_away(first));
        assert!(drags.stayed_away(second));
    }

    #[test]
    fn a_leave_of_an_old_drag_does_not_end_the_next() {
        let drags = Drags::default();
        drags.begin();
        let left = drags.left();
        drags.begin();
        assert!(!drags.stayed_away(left));
    }
}
