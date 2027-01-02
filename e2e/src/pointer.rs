//! Pointing at what uti shows: rows, tabs, menus and drags

use crate::{os, poll, wait_for, Desktop, Key, List, Point, Rect, Spot, Uti, STAYS};

impl Uti {
    /// Whether the popup opens at the pointer here, or centered.
    pub fn at_pointer(&self) -> bool {
        self.desktop != Desktop::Sway
    }

    /// Where the popup should open for `pointer`: all of it on its monitor.
    pub fn expected_origin(&self, pointer: Point) -> Point {
        let popup = self.state().size;
        let left = (pointer[0] / self.monitor[0]).floor() * self.monitor[0];
        let free = [self.monitor[0] - popup[0], self.monitor[1] - popup[1]];
        if self.at_pointer() {
            [left + (pointer[0] - left).min(free[0]), pointer[1].min(free[1])]
        } else {
            [left + (free[0] / 2.0).round(), (free[1] / 2.0).round()]
        }
    }

    /// Finds the shown popup: asked where the desktop tells, else where it
    /// should be. Clicks then tell whether it is there.
    pub(crate) fn locate(&self, pointer: Point) {
        let mut origin = None;
        if matches!(self.desktop, Desktop::Gnome | Desktop::Windows) {
            wait_for(|| {
                origin = os::window_origin(self);
                origin.is_some()
            });
        }
        self.origin.set(origin.unwrap_or_else(|| self.expected_origin(pointer)));
    }

    /// Whether the popup is really there, by where it has the pointer: just
    /// inside its corners and not outside. For desktops that do not tell.
    pub fn is_there(&self) -> bool {
        let ([left, top], [width, height]) = (self.origin(), self.state().size);
        let (right, bottom) = (left + width, top + height);
        let on_screen =
            |[x, y]: Point| x > 0.0 && y > 0.0 && x < 2.0 * self.monitor[0] && y < self.monitor[1];
        // Past its shadow and the edges to resize it.
        let (inside, outside) = (12.0, 40.0);
        [
            ([left + inside, top + inside], true),
            ([right - inside, bottom - inside], true),
            ([left - outside, top + inside], false),
            ([right + outside, bottom - inside], false),
            ([left + inside, top - outside], false),
            ([right - inside, bottom + outside], false),
        ]
        .into_iter()
        .filter(|(at, _)| on_screen(*at))
        .all(|(at, hovered)| {
            self.input.glide(at);
            wait_for(|| self.state().hovered == hovered)
        })
    }

    /// What a paste gives now: into the search entry of the popup, which is
    /// opened at `pointer` for it.
    pub fn copied(&self, pointer: Point) -> String {
        self.show(pointer);
        self.input.ctrl('f');
        wait_for(|| self.state().focus == "Search" && self.state().search_shown);
        self.settle();
        self.input.ctrl('v');
        wait_for(|| !self.state().query.is_empty());
        let text = self.state().query;
        self.hide();
        text
    }

    /// Top-left of the popup, as it was opened.
    pub fn origin(&self) -> Point {
        self.origin.get()
    }

    /// The place on the screen in the middle of `rect`, `down` of its height down.
    pub fn place(&self, rect: Rect, down: f64) -> Point {
        let ([left, top], [x, y, width, height]) = (self.origin(), rect);
        [left + x + width / 2.0, top + y + height * down]
    }

    /// Moves the pointer to the middle of `rect`.
    pub fn hover(&self, rect: Rect) {
        self.input.glide_around(self.place(rect, 0.5));
    }

    /// Points at row `text` of level `level`, and waits until it is selected.
    pub fn select(&self, level: usize, text: &str) {
        self.hover(self.entry(level, text));
        let index = self.texts(level).iter().position(|t| t == text);
        wait_for(|| self.state().levels[level].selected == index);
    }

    /// Clicks in the middle of `rect`.
    pub fn click(&self, rect: Rect) {
        self.hover(rect);
        self.input.click();
    }

    /// Clicks the button of tab `index`.
    pub fn click_tab(&self, index: u8) {
        let [x, y, width, height] = self.state().tabs;
        let button = width / 3.0;
        self.click([x + button * f64::from(index), y, button, height]);
    }

    /// Right-clicks in the middle of `rect`; the actions of the menu there.
    pub fn menu(&self, rect: Rect) -> Vec<String> {
        self.hover(rect);
        self.input.right_click();
        self.menu_actions()
    }

    /// The actions of the menu, once it is open.
    pub fn menu_actions(&self) -> Vec<String> {
        wait_for(|| self.state().menu);
        self.settle();
        self.state().menu_items.into_iter().map(|i| i.action).collect()
    }

    /// Clicks the entry of the open menu with `action`, a name that does not
    /// depend on the language.
    pub fn pick(&self, action: &str) {
        let items = self.state().menu_items;
        let item = items.iter().find(|i| i.action == action);
        self.click(item.unwrap_or_else(|| panic!("no {action} in {items:?}")).rect);
        // The click closes the menu and acts at once, but can arrive late.
        wait_for(|| !self.state().menu);
        self.settle();
    }

    /// Waits for `tab`, and until its page has slid in.
    pub fn on_tab(&self, tab: &str) -> bool {
        let there = wait_for(|| self.state().tab == tab);
        self.settle();
        there
    }

    /// Texts in list `level` of the Launcher, none when it is not open.
    pub fn texts(&self, level: usize) -> Vec<String> {
        self.state().levels.into_iter().nth(level).unwrap_or_default().texts
    }

    /// Row `index` of list `level`, once it is where it stays.
    pub fn row(&self, level: usize, index: usize) -> Rect {
        self.row_of(level, |_| Some(index))
            .unwrap_or_else(|| panic!("no row {index} in {:?}", self.state().levels.get(level)))
    }

    /// Row `text` of list `level`, once it is where it stays.
    pub fn entry(&self, level: usize, text: &str) -> Rect {
        self.row_of(level, |list| list.find(text))
            .unwrap_or_else(|| panic!("no {text} in {:?}", self.texts(level)))
    }

    pub(crate) fn row_of(
        &self,
        level: usize,
        index: impl Fn(&List) -> Option<usize>,
    ) -> Option<Rect> {
        let row = || {
            let state = self.state();
            let list = state.levels.get(level)?;
            // A rebuilt list first has rows without a place.
            list.rows.get(index(list)?).copied().filter(|row| row[2] > 0.0)
        };
        wait_for(|| row().is_some());
        self.settle();
        row()
    }

    /// Goes to the pin with the keyboard, turns it on or off, and comes back.
    pub fn toggle_pin(&self) {
        let pinned = self.state().pinned;
        wait_for(|| {
            self.input.key(Key::Up);
            self.state().focus == "Search"
        });
        for key in [Key::Right, Key::Enter, Key::Left] {
            self.input.key(key);
        }
        wait_for(|| self.state().pinned != pinned);
        self.settle();
    }

    /// Drags from one place to another, looks with `during` before it lets go,
    /// and waits for the end of the drag.
    pub fn drag(&self, from: Point, to: Point, during: impl FnOnce()) {
        self.begin_drag(from);
        self.input.glide_around(to);
        during();
        self.end_drag();
    }

    /// Presses at `from` and moves past the distance where a drag begins.
    pub fn begin_drag(&self, from: Point) {
        self.input.glide_around(from);
        self.input.button(true);
        self.input.glide([from[0] + 20.0, from[1] + 12.0]);
        // Not for long: some rows cannot be dragged.
        poll(STAYS, || {
            self.input.nudge();
            self.state().drag
        });
    }

    pub fn end_drag(&self) {
        self.release();
        self.dropped();
    }

    /// Waits until uti is done with a drop.
    pub(crate) fn dropped(&self) {
        wait_for(|| !self.state().drag);
        self.settle();
    }

    /// Lets go of what is dragged. Windows drops it only if uti took it at the
    /// motion before, and uti answers a motion too late for that very one.
    pub(crate) fn release(&self) {
        let motions = || self.log().matches("msg=DragMotion").count();
        let before = motions();
        poll(STAYS, || {
            self.input.nudge();
            motions() > before + 1
        });
        self.input.button(false);
    }

    /// Whether the dragged row would go to such a spot now. The pointer moves a
    /// little, as Windows tells of a drag that began late only then.
    pub fn over(&self, spot: impl Fn(&Spot) -> bool) -> bool {
        self.input.nudge();
        self.state().drop.as_ref().is_some_and(spot)
    }
}
