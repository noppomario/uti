//! Whether the rows of the Launcher may be made anew now (no GTK types)

/// What goes on in the popup that new rows would end.
#[derive(Debug, Clone, Copy, Default)]
pub struct Busy {
    /// A row or something from another app is dragged.
    pub dragging: bool,
    /// The context menu is open.
    pub menu: bool,
    /// The pointer rests on a row that will soon open or close a level.
    pub waiting: bool,
    /// A level is open in the shown popup.
    pub level: bool,
}

impl Busy {
    /// Whether new rows have to wait: they would end a drag, a menu or a hover
    /// that opens a folder, and an open level would be another window: a click on
    /// it would go to what is behind. Until then the rows are of the old apps. A
    /// recent file that was removed (`removed`) has to go from its open level.
    pub fn rows_wait(self, removed: bool) -> bool {
        self.dragging || self.menu || self.waiting || (self.level && !removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: Busy = Busy {
        dragging: false,
        menu: false,
        waiting: false,
        level: false,
    };

    #[test]
    fn rows_are_made_anew_at_once_when_nothing_goes_on() {
        assert!(!IDLE.rows_wait(false));
        assert!(!IDLE.rows_wait(true));
    }

    #[test]
    fn they_wait_for_a_drag_a_menu_and_a_hover() {
        let busy = [
            Busy {
                dragging: true,
                ..IDLE
            },
            Busy { menu: true, ..IDLE },
            Busy {
                waiting: true,
                ..IDLE
            },
        ];
        for busy in busy {
            assert!(busy.rows_wait(false), "{busy:?}");
            assert!(busy.rows_wait(true), "{busy:?}");
        }
    }

    #[test]
    fn an_open_level_keeps_its_rows_but_not_a_removed_file() {
        let busy = Busy {
            level: true,
            ..IDLE
        };
        assert!(busy.rows_wait(false));
        assert!(!busy.rows_wait(true));
    }
}
