//! The item palette beside the popup (ADR-040)

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::drag::{self, DropList};
use super::launcher::CASCADE_OVERLAP;
use super::rows::{self, RowSpec};
use crate::app::{send, App, Msg};
use crate::i18n::t;
use crate::launcher::edit::{self, Anchor};
use crate::launcher::palette::{self as catalog, PaletteCategory, PaletteItem};
use crate::launcher::LauncherNode;
use crate::state::list::Tab;
use crate::state::nav::Focus;
use crate::sys::places::load_panels;

/// The open item palette (ADR-040).
pub struct OpenPalette {
    pub ui: PaletteUi,
    /// Items of each category shown ([`PaletteCategory::shown`]).
    pub items: Vec<Vec<PaletteItem>>,
    /// Where Enter adds items.
    anchor: Anchor,
    /// The popup was pinned for the palette: unpin when it closes.
    pub restore_pin: bool,
    /// Category whose rows the list shows.
    shown: Option<usize>,
}

/// Widgets of the item palette.
pub struct PaletteUi {
    pub popover: gtk::Popover,
    /// One per category, in order.
    pub tabs: Vec<gtk::ToggleButton>,
    /// Name of the shown category.
    pub title: gtk::Label,
    pub list: gtk::ListBox,
    pub close: gtk::Button,
}

/// The item palette "Add Items" (ADR-040, ADR-043): a title and a close
/// button, category tabs (`(icon, label)`), the category's name, its items
/// and a hint, `width` wide whatever the category, in a popover left of
/// `parent` that does not grab (like the Launcher levels). The caller
/// fills `list` and sets `pointing_to`.
fn palette_popover(
    parent: &impl IsA<gtk::Widget>,
    categories: &[(&str, &str)],
    width: i32,
) -> PaletteUi {
    let close = gtk::Button::builder()
        .icon_name("uti-window-close-symbolic")
        .tooltip_text(t("main.palette.close"))
        .focusable(false)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular", "uti-row-button"])
        .build();
    let heading = gtk::Box::builder().spacing(6).css_classes(["uti-palette-heading"]).build();
    heading.append(
        &gtk::Label::builder()
            .label(t("main.palette.title"))
            .hexpand(true)
            .xalign(0.0)
            .css_classes(["heading"])
            .build(),
    );
    heading.append(&close);
    let tabs_box = gtk::Box::builder().spacing(2).css_classes(["uti-palette-tabs"]).build();
    let mut tabs: Vec<gtk::ToggleButton> = Vec::new();
    for (icon, label) in categories {
        let tab = gtk::ToggleButton::builder()
            .icon_name(*icon)
            .tooltip_text(*label)
            .focusable(false)
            .css_classes(["flat"])
            .build();
        if let Some(first) = tabs.first() {
            tab.set_group(Some(first));
        }
        tabs_box.append(&tab);
        tabs.push(tab);
    }
    let title = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label", "caption", "uti-palette-category"])
        .build();
    // Clicks only select (the window's press handler): items are added by
    // dragging or Enter.
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .activate_on_single_click(false)
        .focusable(false)
        .css_classes(["navigation-sidebar", "uti-tree"])
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(420)
        .vexpand(true)
        .child(&list)
        .build();
    let footer = gtk::Label::builder()
        .label(t("main.palette.hint"))
        .xalign(0.0)
        .wrap(true)
        .css_classes(["dim-label", "caption", "uti-palette-footer"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .width_request(width)
        .build();
    content.append(&heading);
    content.append(&tabs_box);
    content.append(&title);
    content.append(&scrolled);
    content.append(&footer);
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .position(gtk::PositionType::Left)
        .valign(gtk::Align::Start)
        // No grab: the main window keeps keyboard focus and its clicks.
        .autohide(false)
        .css_classes(["uti-cascade", "uti-palette"])
        .child(&content)
        .build();
    popover.set_offset(-CASCADE_OVERLAP, 0);
    popover.set_parent(parent);
    crate::desktop::keep_popover_above(&popover);
    PaletteUi {
        popover,
        tabs,
        title,
        list,
        close,
    }
}

impl App {
    /// Opens the palette if Settings asked for it while the popup was hidden.
    pub fn present_palette(&mut self) {
        if std::mem::take(&mut self.palette_pending) {
            let effect = self.nav.select_tab(Tab::Launcher);
            self.navigate(effect);
            self.open_palette(Anchor::End(None));
        }
    }

    /// A category tab of the palette was chosen.
    pub fn palette_tab(&mut self, category: usize) {
        if let Some(p) = self.nav.palette_mut() {
            if p.category() != category {
                p.set_category(category);
                self.palette_category = category;
            }
        }
        self.nav.focus_palette();
        self.sync_palette();
        self.sync_tree();
        self.sync_focus();
    }

    /// A row of the palette was pressed.
    pub fn palette_press(&mut self, index: usize) {
        if let Some(p) = self.nav.palette_mut() {
            p.select(index);
        }
        self.nav.focus_palette();
        self.sync_palette();
        self.sync_tree();
        self.sync_focus();
    }

    /// The palette is to close.
    pub fn palette_close(&mut self) {
        self.nav.close_palette();
        self.sync_palette();
        self.sync_tree();
        self.sync_focus();
    }

    /// Opens the item palette (or moves its anchor) on the Launcher tab,
    /// pinning the popup while it is open (ADR-040); closes the editor.
    pub fn open_palette(&mut self, anchor: Anchor) {
        if self.nav.tab() != Tab::Launcher || !self.launcher.editable() {
            return;
        }
        self.close_editor();
        if let Some(p) = &mut self.palette {
            p.anchor = anchor;
            self.nav.focus_palette();
            self.sync_palette();
            self.sync_tree();
            self.sync_focus();
            return;
        }
        let panels = load_panels();
        let categories = PaletteCategory::shown(&panels);
        let items: Vec<Vec<PaletteItem>> = categories
            .iter()
            .map(|c| catalog::items(*c, &self.app_meta, &panels, &self.places))
            .collect();
        let tabs: Vec<(&str, &str)> = categories.iter().map(|c| (c.icon(), c.label())).collect();
        let pui = palette_popover(&self.ui.toolbar, &tabs, self.size().panel_width());
        for (i, tab) in pui.tabs.iter().enumerate() {
            let t = self.tx.clone();
            tab.connect_toggled(move |b| {
                if b.is_active() {
                    send(&t, Msg::PaletteTab(i));
                }
            });
        }
        let t = self.tx.clone();
        pui.close.connect_clicked(move |_| send(&t, Msg::PaletteClose));
        let press = gtk::GestureClick::new();
        let (t, lb) = (self.tx.clone(), pui.list.clone());
        press.connect_pressed(move |_, _, _, y| {
            if let Some(row) = lb.row_at_y(y as i32) {
                send(&t, Msg::PalettePress(row.index() as usize));
            }
        });
        pui.list.add_controller(press);
        let height = self.ui.toolbar.height();
        pui.popover.set_pointing_to(Some(&gdk::Rectangle::new(0, 0, 1, height.max(1))));
        let restore_pin = !self.ui.pin.is_active();
        self.nav
            .open_palette(items.iter().map(Vec::len).collect(), self.palette_category);
        self.palette = Some(OpenPalette {
            ui: pui,
            items,
            anchor,
            restore_pin,
            shown: None,
        });
        if restore_pin {
            // Through the toggle, as a click on the pin (SetPinned).
            self.ui.pin.set_active(true);
        }
        self.sync_palette();
        self.sync_tree();
        self.sync_focus();
        if let Some(p) = &self.palette {
            p.ui.popover.popup();
        }
    }

    /// The palette item of row `index` of the shown category.
    pub fn palette_item(&self, index: usize) -> Option<&PaletteItem> {
        let category = self.nav.palette()?.category();
        self.palette.as_ref()?.items.get(category)?.get(index)
    }

    /// Adds the palette item of row `index` at the palette's anchor.
    pub fn palette_add(&mut self, index: usize) {
        let (Some(item), Some(p)) = (self.palette_item(index), &self.palette) else {
            return;
        };
        let node = LauncherNode::new(item.kind.clone());
        let id = node.id.clone();
        let anchor = p.anchor.clone();
        if let Some(p) = self.nav.palette_mut() {
            p.select(index);
        }
        self.edit_launcher(Some(id), |nodes| {
            let place = edit::resolve(nodes, &anchor);
            edit::insert(nodes, &place, node)
        });
    }

    /// Mirrors [`Nav::palette`]: closes the popover when it is gone
    /// (restoring the pin), else shows its category and selection.
    pub fn sync_palette(&mut self) {
        let Some(state) = self.nav.palette().cloned() else {
            if let Some(p) = self.palette.take() {
                p.ui.popover.popdown();
                if self.drag.is_some() {
                    self.parked.push(p.ui.popover);
                } else {
                    p.ui.popover.unparent();
                }
                if p.restore_pin && self.ui.pin.is_active() {
                    self.ui.pin.set_active(false);
                }
            }
            return;
        };
        let focused = self.nav.focus() == Focus::Palette;
        let Some(p) = &mut self.palette else {
            return;
        };
        let category = state.category();
        if p.shown != Some(category) {
            p.shown = Some(category);
            let list = p.ui.list.clone();
            list.remove_all();
            for (index, item) in p.items[category].iter().enumerate() {
                let icon = gio::ThemedIcon::from_names(
                    &item.icons.iter().map(String::as_str).collect::<Vec<_>>(),
                );
                let spec = RowSpec {
                    hint: None,
                    icon: Some(icon.upcast()),
                    text: &item.name,
                    tooltip: &item.name,
                    branch: None,
                };
                let row = rows::build_row(&spec);
                // Keys stay with the window's handler (see sync_focus).
                row.set_focusable(false);
                let (t, e) = (self.tx.clone(), self.tx.clone());
                drag::drag_source(
                    &row,
                    || true,
                    move || send(&t, Msg::DragBegin(DropList::Palette, index)),
                    move || send(&e, Msg::DragEnd),
                );
                list.append(&row);
            }
            if p.items[category].is_empty() {
                list.append(&rows::empty_row(crate::i18n::t("main.rows.empty")));
            }
            // A shown popup keeps its size: grow it to the new rows.
            if p.ui.popover.is_visible() {
                let popover = p.ui.popover.clone();
                glib::idle_add_local_once(move || {
                    popover.queue_resize();
                    popover.present();
                });
            }
        }
        for (i, tab) in p.ui.tabs.iter().enumerate() {
            if tab.is_active() != (i == category) {
                tab.set_active(i == category);
            }
        }
        p.ui.title.set_label(PaletteCategory::ALL[category].label());
        match state.selected().and_then(|i| p.ui.list.row_at_index(i as i32)) {
            Some(row) => p.ui.list.select_row(Some(&row)),
            None => p.ui.list.unselect_all(),
        }
        if focused {
            p.ui.list.remove_css_class("uti-tree-inactive");
        } else {
            p.ui.list.add_css_class("uti-tree-inactive");
        }
    }
}
