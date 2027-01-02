//! The Clipboard and Snippets tabs, and the search of every tab

use adw::prelude::*;

use super::drag::{drag_rows, DropList};
use super::page_name;
use super::rows::{self, RowSpec};
use crate::app::App;
use crate::i18n::t;
use crate::snippets::SnippetsStore;
use crate::state::editor::EditTarget;
use crate::state::list::{self, Tab};
use crate::state::nav::Focus;
use crate::state::undo::Change;
use crate::state::window::WindowCommand;

/// Search placeholder for a list tab.
fn search_placeholder(tab: Tab) -> &'static str {
    match tab {
        Tab::Clipboard => t("main.search.clipboard"),
        Tab::Snippets => t("main.search.snippets"),
        Tab::Launcher => t("main.search.launcher"),
    }
}

/// Empty-state page shown as the list placeholder.
pub fn empty_page(tab: Tab, searching: bool) -> adw::StatusPage {
    let (icon, title, description) = match tab {
        _ if searching => ("uti-edit-find-symbolic", t("main.empty.noMatch"), ""),
        Tab::Clipboard => (
            "uti-edit-paste-symbolic",
            t("main.empty.clipboard"),
            t("main.empty.clipboardBody"),
        ),
        Tab::Snippets => {
            ("uti-starred-symbolic", t("main.empty.snippets"), t("main.empty.snippetsBody"))
        },
        Tab::Launcher => ("uti-view-app-grid-symbolic", t("main.empty.launcher"), ""),
    };
    adw::StatusPage::builder()
        .icon_name(icon)
        .title(title)
        .description(description)
        .css_classes(["compact"])
        .build()
}

impl App {
    /// Filters the current tab by `query`.
    pub fn search_for(&mut self, query: String) {
        let tab = self.nav.tab();
        if let Some(data) = self.tabs.get_mut(&tab) {
            if data.query != query {
                data.query = query;
                self.refresh(tab);
            }
        }
    }

    /// The entry tells of what is typed only after a moment: a key right
    /// after it is for the rows of that text.
    pub fn search_now(&mut self) {
        self.search_for(self.ui.search.text().to_string());
    }

    /// Shows or hides the search bar for `theme.size`.
    pub fn sync_search_bar(&self) {
        // The entry tells of what is typed only after a moment.
        let has_query = !self.ui.search.text().is_empty()
            || self.tabs.get(&self.nav.tab()).is_some_and(|d| !d.query.is_empty());
        let show = self.size().show_search(self.nav.focus() == Focus::Search, has_query);
        if self.ui.search_bar.is_search_mode() != show {
            self.ui.search_bar.set_search_mode(show);
        }
    }

    /// Every tab starts unfiltered when the window is shown.
    pub fn clear_searches(&mut self) {
        for tab in Tab::ALL {
            let searched = self.tabs.get_mut(&tab).map(|d| std::mem::take(&mut d.query));
            if searched.is_some_and(|q| !q.is_empty()) {
                self.refresh(tab);
            }
        }
        self.ui.search.set_text("");
        self.sync_search_bar();
    }

    /// Copies the chosen item and hides the window.
    pub fn activate(&mut self, visible_index: usize) -> Option<WindowCommand> {
        let tab = self.nav.tab();
        let source = *self.tabs.get(&tab)?.visible.get(visible_index)?;
        let text = match tab {
            Tab::Clipboard => self.history.items.get(source)?.text.clone(),
            Tab::Snippets => self.snippets.items.get(source)?.value.clone(),
            Tab::Launcher => return self.activate_entry(0, visible_index),
        };
        self.ui.root.clipboard().set_text(&text);
        self.window.hide()
    }

    /// Source index of visible row `visible_index` of `tab`.
    pub fn source(&self, tab: Tab, visible_index: usize) -> Option<usize> {
        self.tabs.get(&tab)?.visible.get(visible_index).copied()
    }

    /// Id of the history item or snippet in visible row `visible_index`.
    pub fn row_id(&self, tab: Tab, visible_index: usize) -> Option<String> {
        let source = self.source(tab, visible_index)?;
        match tab {
            Tab::Clipboard => self.history.items.get(source).map(|i| i.id.clone()),
            Tab::Snippets => self.snippets.items.get(source).map(|i| i.id.clone()),
            Tab::Launcher => None,
        }
    }

    /// The visible row of history item or snippet `id`.
    pub fn row_of(&self, tab: Tab, id: &str) -> Option<usize> {
        let rows = self.tabs.get(&tab)?.visible.len();
        (0..rows).find(|&row| self.row_id(tab, row).as_deref() == Some(id))
    }

    pub fn searching(&self, tab: Tab) -> bool {
        self.tabs.get(&tab).is_some_and(|d| !d.query.trim().is_empty())
    }

    /// Adds a visible Clipboard row to snippets; the history item stays.
    pub fn add_snippet(&mut self, visible_index: usize) {
        let Some(item) = self
            .source(Tab::Clipboard, visible_index)
            .and_then(|i| self.history.items.get(i))
        else {
            return;
        };
        let text = item.text.clone();
        let mut id = String::new();
        let saved = self.edit_snippets(|s| {
            id = s.add(text, None);
            true
        });
        if saved {
            self.offer_undo(Change::Added(id));
        }
    }

    /// Deletes a visible row of the current tab (history item or snippet).
    pub fn delete_row(&mut self, visible_index: usize) {
        let tab = self.nav.tab();
        let Some(source) = self.source(tab, visible_index) else {
            return;
        };
        match tab {
            Tab::Clipboard => {
                let Some(id) = self.history.items.get(source).map(|i| i.id.clone()) else {
                    return;
                };
                let removed = self.history.remove_by_id(&id);
                let saved = self.save_history();
                self.refresh(Tab::Clipboard);
                if let Some((at, item)) = removed.filter(|_| saved) {
                    self.offer_undo(Change::Copy(at, item));
                }
            },
            Tab::Snippets => {
                let Some(id) = self.snippets.items.get(source).map(|i| i.id.clone()) else {
                    return;
                };
                let mut removed = None;
                let saved = self.edit_snippets(|s| {
                    removed = s.remove(&id);
                    removed.is_some()
                });
                if let Some((at, item)) = removed.filter(|_| saved) {
                    self.offer_undo(Change::Snippet(at, item));
                }
            },
            Tab::Launcher => return,
        }
        self.nav.set_selected(tab, visible_index);
        self.sync_focus();
    }

    /// Opens a visible Snippets row in the editor.
    pub fn edit_snippet(&mut self, visible_index: usize) {
        let Some(id) = self
            .source(Tab::Snippets, visible_index)
            .and_then(|i| self.snippets.items.get(i))
            .map(|i| i.id.clone())
        else {
            return;
        };
        self.open_editor(EditTarget::Snippet(id));
    }

    /// Moves a visible Snippets row and keeps it selected.
    pub fn move_snippet(&mut self, visible_index: usize, delta: isize) {
        let Some(id) = self
            .source(Tab::Snippets, visible_index)
            .and_then(|i| self.snippets.items.get(i))
            .map(|i| i.id.clone())
        else {
            return;
        };
        self.edit_snippets(|s| s.move_by(&id, delta));
        self.select_snippet(&id);
    }

    /// Selects the visible Snippets row of snippet `id`.
    pub fn select_snippet(&mut self, id: &str) {
        let moved = self.snippets.items.iter().position(|i| i.id == id);
        let visible = self
            .tabs
            .get(&Tab::Snippets)
            .and_then(|d| d.visible.iter().position(|&i| Some(i) == moved));
        if let Some(v) = visible {
            self.nav.set_selected(Tab::Snippets, v);
            self.sync_focus();
        }
    }

    /// Applies `edit` to the snippets as they are in the file now, saves them
    /// and updates the tab; `false` when nothing was saved.
    pub fn edit_snippets(&mut self, edit: impl FnOnce(&mut SnippetsStore) -> bool) -> bool {
        let path = SnippetsStore::get_storage_path();
        let reloaded = self.snippets.reload_if_changed(&path);
        let mut edited = self.snippets.clone();
        let mut saved = false;
        if edit(&mut edited) {
            match edited.save(&path) {
                Ok(()) => {
                    self.snippets = edited;
                    saved = true;
                },
                Err(e) => self.not_saved("snippets.json", &e),
            }
        }
        if saved || reloaded {
            self.refresh(Tab::Snippets);
        }
        saved
    }

    /// Shows `tab`'s page, tab button state and search text.
    pub fn show_tab(&self, tab: Tab) {
        let name = page_name(tab);
        self.ui.stack.set_visible_child_name(name);
        if self.ui.tab_group.active_name().as_deref() != Some(name) {
            self.ui.tab_group.set_active_name(Some(name));
        }
        self.ui.search.set_placeholder_text(Some(search_placeholder(tab)));
        let query = self.tabs.get(&tab).map(|d| d.query.as_str()).unwrap_or_default();
        if self.ui.search.text() != query {
            self.ui.search.set_text(query);
        }
    }

    /// Recomputes the visible rows of `tab` and re-renders its list.
    pub fn refresh(&mut self, tab: Tab) {
        if tab == Tab::Launcher {
            self.refresh_launcher();
            return;
        }
        let Some(data) = self.tabs.get_mut(&tab) else {
            return;
        };
        let Some(listbox) = self.ui.lists.get(&tab) else {
            return;
        };
        let rows: Vec<(String, String)> = match tab {
            Tab::Clipboard => {
                let texts = self.history.items.iter().map(|i| i.text.as_str());
                data.visible = list::filter(texts, &data.query);
                data.visible
                    .iter()
                    .map(|&i| {
                        let item = &self.history.items[i];
                        (item.text.clone(), item.text.clone())
                    })
                    .collect()
            },
            Tab::Snippets => {
                let haystacks: Vec<String> = self
                    .snippets
                    .items
                    .iter()
                    .map(|s| format!("{}\n{}", s.label.as_deref().unwrap_or_default(), s.value))
                    .collect();
                data.visible = list::filter(haystacks.iter().map(String::as_str), &data.query);
                data.visible
                    .iter()
                    .map(|&i| {
                        let s = &self.snippets.items[i];
                        let label =
                            s.label.as_deref().filter(|l| !l.trim().is_empty()).unwrap_or(&s.value);
                        (label.to_owned(), s.value.clone())
                    })
                    .collect()
            },
            Tab::Launcher => unreachable!("handled above"),
        };
        self.nav.set_len(tab, rows.len());
        // Also removes the placeholder.
        listbox.remove_all();
        if rows.is_empty() {
            listbox.set_placeholder(Some(&empty_page(tab, !data.query.is_empty())));
        }
        for (index, (text, tooltip)) in rows.iter().enumerate() {
            let spec = RowSpec {
                hint: (index < 9).then_some(index + 1),
                icon: None,
                text,
                tooltip,
                branch: None,
            };
            let row = rows::build_row(&spec);
            if tab == Tab::Snippets {
                drag_rows(&row, DropList::Snippets, index, &self.tx, &self.ui.pin);
            }
            listbox.append(&row);
        }
        if self.nav.tab() == tab && self.ui.root.is_visible() {
            self.sync_focus();
        }
    }
}
