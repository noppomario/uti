//! What uti shows, as its action `debug-state` tells.

use crate::Rect;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::HashMap;

/// The popup, and the other windows of uti. Places are in the popup.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub visible: bool,
    /// Has the keyboard.
    pub focused: bool,
    /// Has the pointer.
    pub hovered: bool,
    pub size: [f64; 2],
    /// Where the window starts in its surface, inside the shadow.
    pub offset: [f64; 2],
    pub pinned: bool,
    pub tab: String,
    /// The last tab still fades out, and takes the pointer.
    pub fading: bool,
    /// The icons of the apps are there, on Windows some seconds after the start.
    pub icons: bool,
    /// The icon theme that the desktop gives uti.
    pub icon_theme: String,
    /// All tab buttons together.
    pub tabs: Rect,
    pub tab_tips: Vec<String>,
    /// The part with the keyboard.
    pub focus: String,
    pub clipboard: List,
    pub snippets: List,
    /// The lists of the Launcher.
    pub levels: Vec<List>,
    /// The one with the keyboard.
    pub active: usize,
    /// What the tab says instead of rows.
    pub message: Option<String>,
    pub query: String,
    pub search_shown: bool,
    /// Whether the menu of a row is open.
    pub menu: bool,
    pub menu_items: Vec<MenuItem>,
    pub drag: bool,
    pub drop: Option<Spot>,
    pub editor: Option<Editor>,
    pub palette: Option<Palette>,
    /// What it says at the bottom for some seconds.
    pub told: Option<String>,
    /// Whether it asks something.
    pub dialog: bool,
    /// The button that puts back what was just deleted.
    pub undo: Option<Rect>,
    /// Whether that button has the keyboard.
    pub undo_focus: bool,
    pub scrollbar: Option<String>,
    /// The entry, where it is shown.
    pub search: Option<Rect>,
    /// The key hints under the list that are not cut.
    pub hints: Vec<Hint>,
    pub dark: bool,
    /// Whether the popup is see-through.
    pub glass: bool,
    /// The accent color.
    pub accent: [u8; 3],
    /// Whether the text of the popup is light, as it has to be on a dark background.
    pub light_text: bool,
    pub settings: Option<Settings>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Hint {
    pub text: String,
    pub rect: Rect,
}

#[derive(Debug, Default, Deserialize)]
pub struct List {
    pub texts: Vec<String>,
    /// What the rows show: a title, one line or a part of the text.
    pub shown: Vec<String>,
    pub rows: Vec<Rect>,
    pub selected: Option<usize>,
    /// The row that a list of the Launcher belongs to.
    pub owner: Option<usize>,
}

impl List {
    /// The place of the row `text`.
    pub fn find(&self, text: &str) -> Option<usize> {
        self.texts.iter().position(|t| t == text)
    }

    pub fn has(&self, text: &str) -> bool {
        self.find(text).is_some()
    }
}

#[derive(Debug, Deserialize)]
pub struct MenuItem {
    pub action: String,
    pub rect: Rect,
    pub sensitive: bool,
}

/// Where a dragged row would go.
#[derive(Debug, Deserialize)]
pub struct Spot {
    /// The level of the Launcher, or the name of another list.
    pub list: Value,
    pub line: Option<f64>,
    pub into: Option<usize>,
}

/// The editor of an item.
#[derive(Debug, Deserialize)]
pub struct Editor {
    pub name: String,
    pub visible: bool,
    pub fields: HashMap<String, Field>,
    pub save: Rect,
    pub browse: Option<Rect>,
    pub valid: bool,
}

#[derive(Debug, Deserialize)]
pub struct Field {
    pub text: String,
    pub rect: Rect,
    pub focus: bool,
}

/// "Add Items".
#[derive(Debug, Deserialize)]
pub struct Palette {
    pub visible: bool,
    pub category: usize,
    pub selected: Option<usize>,
    pub texts: Vec<String>,
    pub rows: Vec<Rect>,
    pub tabs: Vec<Rect>,
    pub close: Rect,
}

/// The Settings window.
#[derive(Debug, Deserialize)]
pub struct Settings {
    pub title: String,
    pub active: bool,
    pub page: String,
    /// Titles and values.
    pub rows: Map<String, Value>,
    /// Title of the row with the keyboard.
    pub focus: Option<String>,
    /// Titles of the rows that cannot be changed.
    pub disabled: Vec<String>,
    /// What it says at the bottom for some seconds.
    pub told: Option<String>,
    /// Whether it asks something.
    pub dialog: bool,
    /// Whether the list of keys is open.
    pub shortcuts: bool,
}
