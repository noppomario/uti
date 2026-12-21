//! Popup state: tabs, search query, focus and the visible items

use crate::shared::list::{filter, Action, Key, ListState, Tab, TabTraits};

/// Where keyboard input goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Search,
    List,
}

/// What the UI layer has to do after a key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// State changed; re-render (and scroll the selection into view).
    Render,
    /// Hide the popup.
    Hide,
    /// The user chose this item; hide the popup.
    Activate(String),
    /// Handled, but not implemented in the prototype.
    Unsupported,
}

/// Items, query and selection of the popup.
#[derive(Debug)]
pub struct Popup {
    items: [Vec<String>; 3],
    tab: Tab,
    query: String,
    focus: Focus,
    visible: Vec<usize>,
    list: ListState,
}

impl Popup {
    /// Creates the popup on the first tab with `items` per tab (in
    /// [`Tab::ALL`] order).
    pub fn new(items: [Vec<String>; 3]) -> Self {
        let mut p = Self {
            items,
            tab: Tab::Clipboard,
            query: String::new(),
            focus: Focus::Search,
            visible: Vec::new(),
            list: ListState::default(),
        };
        p.refilter();
        p
    }

    /// Current tab.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Current search query.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Where keyboard input goes.
    pub fn focus(&self) -> Focus {
        self.focus
    }

    /// Selected position among the visible items.
    pub fn selected(&self) -> usize {
        self.list.selected()
    }

    /// Items of the current tab that match the query.
    pub fn visible_items(&self) -> Vec<&str> {
        let items = self.current_items();
        self.visible.iter().map(|&i| items[i].as_str()).collect()
    }

    /// The search text was edited.
    pub fn set_query(&mut self, query: &str) {
        self.query = query.to_owned();
        self.focus = Focus::Search;
        self.refilter();
    }

    /// The popup was shown again: back to an empty search.
    pub fn reset(&mut self) {
        self.set_query("");
    }

    /// A tab was clicked.
    pub fn select_tab(&mut self, tab: Tab) {
        self.switch_tab(tab);
    }

    /// A visible item was clicked.
    pub fn click(&mut self, index: usize) -> Option<Effect> {
        self.activate(index)
    }

    /// A list key was pressed; `None` leaves it to the search entry (typing).
    pub fn on_key(&mut self, key: Key) -> Option<Effect> {
        let typing = matches!(
            key,
            Key::Digit(_) | Key::AddSnippet | Key::Up | Key::Delete | Key::Menu | Key::Rename
        );
        let action = match self.focus {
            Focus::Search if typing => return None,
            Focus::Search => self.list.on_search_key(key),
            Focus::List if key == Key::Escape => return Some(Effect::Hide),
            Focus::List => self.list.on_list_key(key, traits(self.tab)),
        }?;
        match action {
            Action::Select(_) => Some(Effect::Render),
            Action::Activate(i) => self.activate(i),
            Action::FocusSearch => {
                self.focus = Focus::Search;
                Some(Effect::Render)
            },
            Action::FocusList => {
                self.focus = Focus::List;
                Some(Effect::Render)
            },
            Action::ClearQuery if self.query.is_empty() => Some(Effect::Hide),
            Action::ClearQuery => {
                self.set_query("");
                Some(Effect::Render)
            },
            Action::PrevTab => self.switch_tab(self.tab.prev()?),
            Action::NextTab => self.switch_tab(self.tab.next()?),
            Action::AddSnippet(_) | Action::OpenMenu(_) | Action::Delete(_) | Action::Edit(_) => {
                Some(Effect::Unsupported)
            },
        }
    }

    fn current_items(&self) -> &[String] {
        let i = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
        &self.items[i]
    }

    fn refilter(&mut self) {
        self.visible = filter(self.current_items().iter().map(String::as_str), &self.query);
        self.list.set_len(self.visible.len());
    }

    fn switch_tab(&mut self, tab: Tab) -> Option<Effect> {
        self.tab = tab;
        self.refilter();
        Some(Effect::Render)
    }

    fn activate(&self, index: usize) -> Option<Effect> {
        let text = self.visible_items().get(index)?.to_string();
        Some(Effect::Activate(text))
    }
}

/// Item keys each tab will support (all [`Effect::Unsupported`] for now).
fn traits(tab: Tab) -> TabTraits {
    TabTraits {
        can_add_snippet: tab == Tab::Clipboard,
        can_delete: tab != Tab::Launcher,
        can_edit: tab == Tab::Snippets,
        has_menu: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn popup() -> Popup {
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect();
        Popup::new([v(&["alpha", "beta", "gamma"]), v(&["snippet"]), v(&["Firefox", "Files"])])
    }

    #[test]
    fn starts_on_clipboard_with_search_focused() {
        let p = popup();
        assert_eq!(p.tab(), Tab::Clipboard);
        assert_eq!(p.focus(), Focus::Search);
        assert_eq!(p.visible_items(), ["alpha", "beta", "gamma"]);
    }

    #[test]
    fn query_filters_case_insensitively() {
        let mut p = popup();
        p.set_query("A");
        assert_eq!(p.visible_items(), ["alpha", "beta", "gamma"]);
        p.set_query("mm");
        assert_eq!(p.visible_items(), ["gamma"]);
    }

    #[test]
    fn down_moves_from_search_into_the_list_and_through_it() {
        let mut p = popup();
        assert_eq!(p.on_key(Key::Down), Some(Effect::Render));
        assert_eq!(p.focus(), Focus::List);
        assert_eq!(p.selected(), 0);
        assert_eq!(p.on_key(Key::Down), Some(Effect::Render));
        assert_eq!(p.selected(), 1);
        assert_eq!(p.on_key(Key::Up), Some(Effect::Render));
        assert_eq!(p.on_key(Key::Up), Some(Effect::Render));
        assert_eq!(p.focus(), Focus::Search);
    }

    #[test]
    fn typing_keys_in_search_go_to_the_entry() {
        let mut p = popup();
        assert_eq!(p.on_key(Key::Digit(1)), None);
        assert_eq!(p.on_key(Key::AddSnippet), None);
        assert_eq!(p.on_key(Key::Up), None);
    }

    #[test]
    fn editing_the_query_returns_focus_to_search() {
        let mut p = popup();
        p.on_key(Key::Down);
        p.set_query("b");
        assert_eq!(p.focus(), Focus::Search);
        assert_eq!(p.selected(), 0);
    }

    #[test]
    fn enter_activates_the_selected_visible_item() {
        let mut p = popup();
        p.set_query("a");
        assert_eq!(p.on_key(Key::Enter), Some(Effect::Activate("alpha".into())));
        p.on_key(Key::Down);
        p.on_key(Key::Down);
        assert_eq!(p.on_key(Key::Enter), Some(Effect::Activate("beta".into())));
    }

    #[test]
    fn digit_activates_by_position_in_the_list() {
        let mut p = popup();
        p.on_key(Key::Down);
        assert_eq!(p.on_key(Key::Digit(3)), Some(Effect::Activate("gamma".into())));
        assert_eq!(p.on_key(Key::Digit(4)), None);
    }

    #[test]
    fn click_activates() {
        let mut p = popup();
        assert_eq!(p.click(1), Some(Effect::Activate("beta".into())));
        assert_eq!(p.click(5), None);
    }

    #[test]
    fn left_and_right_in_search_switch_tabs() {
        let mut p = popup();
        assert_eq!(p.on_key(Key::Left), None);
        assert_eq!(p.on_key(Key::Right), Some(Effect::Render));
        assert_eq!(p.tab(), Tab::Snippets);
        assert_eq!(p.visible_items(), ["snippet"]);
        p.on_key(Key::Right);
        assert_eq!(p.tab(), Tab::Launcher);
        assert_eq!(p.on_key(Key::Right), None);
    }

    #[test]
    fn select_tab_switches_and_refilters() {
        let mut p = popup();
        p.on_key(Key::Down);
        p.on_key(Key::Down);
        p.select_tab(Tab::Launcher);
        assert_eq!(p.tab(), Tab::Launcher);
        assert_eq!(p.visible_items(), ["Firefox", "Files"]);
        assert_eq!(p.selected(), 0);
    }

    #[test]
    fn switching_tabs_keeps_the_query() {
        let mut p = popup();
        p.set_query("fi");
        p.on_key(Key::Right);
        p.on_key(Key::Right);
        assert_eq!(p.visible_items(), ["Firefox", "Files"]);
    }

    #[test]
    fn escape_clears_the_query_then_hides() {
        let mut p = popup();
        p.set_query("b");
        assert_eq!(p.on_key(Key::Escape), Some(Effect::Render));
        assert_eq!(p.query(), "");
        assert_eq!(p.visible_items().len(), 3);
        assert_eq!(p.on_key(Key::Escape), Some(Effect::Hide));
    }

    #[test]
    fn escape_in_the_list_hides() {
        let mut p = popup();
        p.on_key(Key::Down);
        assert_eq!(p.on_key(Key::Escape), Some(Effect::Hide));
    }

    #[test]
    fn item_actions_are_unsupported_in_the_prototype() {
        let mut p = popup();
        p.on_key(Key::Down);
        assert_eq!(p.on_key(Key::Delete), Some(Effect::Unsupported));
    }

    #[test]
    fn reset_clears_query_selection_and_focus() {
        let mut p = popup();
        p.set_query("a");
        p.on_key(Key::Down);
        p.on_key(Key::Down);
        p.reset();
        assert_eq!(p.query(), "");
        assert_eq!(p.focus(), Focus::Search);
        assert_eq!(p.selected(), 0);
        assert_eq!(p.visible_items().len(), 3);
    }
}
