//! Widget construction for the main window (no state logic)

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::i18n::t;
use crate::state::list::{Key, Tab};
use crate::state::menu::MenuItem;

/// View stack page names.
pub fn page_name(tab: Tab) -> &'static str {
    match tab {
        Tab::Clipboard => "clipboard",
        Tab::Snippets => "snippets",
        Tab::Launcher => "launcher",
    }
}

/// Tab title and icon.
pub fn tab_label(tab: Tab) -> (&'static str, &'static str) {
    match tab {
        Tab::Clipboard => (t("main.tabs.clipboard"), "edit-paste-symbolic"),
        Tab::Snippets => (t("main.tabs.snippets"), "starred-symbolic"),
        Tab::Launcher => (t("main.tabs.launcher"), "view-app-grid-symbolic"),
    }
}

/// A provider of `css`, which knows whether uti is light or dark.
pub fn stylesheet(css: &str) -> gtk::CssProvider {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(css);
    if let Some(settings) = gtk::Settings::default() {
        // GTK tells only its own stylesheets: without this, `@media (prefers-color-scheme)`
        // in ours is always light.
        settings
            .bind_property("gtk-interface-color-scheme", &provider, "prefers-color-scheme")
            .sync_create()
            .build();
    }
    provider
}

/// Search placeholder for a list tab.
pub fn search_placeholder(tab: Tab) -> &'static str {
    match tab {
        Tab::Clipboard => t("main.search.clipboard"),
        Tab::Snippets => t("main.search.snippets"),
        Tab::Launcher => t("main.search.launcher"),
    }
}

/// Footer key hints for a tab (Pango markup).
pub fn key_hints(tab: Tab) -> &'static str {
    match tab {
        Tab::Clipboard => t("main.hints.clipboard"),
        Tab::Snippets => t("main.hints.snippets"),
        Tab::Launcher => t("main.hints.launcher"),
    }
}

/// Footer key hints while a Launcher level is open.
pub fn cascade_hints() -> &'static str {
    t("main.hints.cascade")
}

/// Empty-state page shown as the list placeholder.
pub fn empty_page(tab: Tab, searching: bool) -> adw::StatusPage {
    let (icon, title, description) = match tab {
        _ if searching => ("edit-find-symbolic", t("main.empty.noMatch"), ""),
        Tab::Clipboard => {
            ("edit-paste-symbolic", t("main.empty.clipboard"), t("main.empty.clipboardBody"))
        },
        Tab::Snippets => {
            ("starred-symbolic", t("main.empty.snippets"), t("main.empty.snippetsBody"))
        },
        Tab::Launcher => ("view-app-grid-symbolic", t("main.empty.launcher"), ""),
    };
    adw::StatusPage::builder()
        .icon_name(icon)
        .title(title)
        .description(description)
        .css_classes(["compact"])
        .build()
}

/// Without Ctrl, Alt or Super.
fn is_plain(state: gdk::ModifierType) -> bool {
    !state.intersects(
        gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK,
    )
}

/// With Ctrl, and neither Shift, Alt nor Super.
pub fn is_ctrl(state: gdk::ModifierType) -> bool {
    state.contains(gdk::ModifierType::CONTROL_MASK)
        && is_plain(state - gdk::ModifierType::CONTROL_MASK)
        && !state.contains(gdk::ModifierType::SHIFT_MASK)
}

/// Whether a key press types something to search for: a character, or an
/// accent for the next one (also with Compose). A space presses the button with the focus.
pub fn starts_search(key: gdk::Key, state: gdk::ModifierType) -> bool {
    let types = key.to_unicode().is_some_and(|c| !c.is_control() && c != ' ')
        || key == gdk::Key::Multi_key
        || key.name().is_some_and(|name| name.starts_with("dead_"));
    types && is_plain(state)
}

/// Maps a key press to a list key; `None` for keys the lists ignore.
pub fn map_key(key: gdk::Key, state: gdk::ModifierType) -> Option<Key> {
    if is_ctrl(state) && matches!(key, gdk::Key::d | gdk::Key::D) {
        return Some(Key::AddSnippet);
    }
    if !is_plain(state) {
        return None;
    }
    if key == gdk::Key::F10 {
        return state.contains(gdk::ModifierType::SHIFT_MASK).then_some(Key::Menu);
    }
    Some(match key {
        gdk::Key::Up | gdk::Key::KP_Up => Key::Up,
        gdk::Key::Down | gdk::Key::KP_Down => Key::Down,
        gdk::Key::Left | gdk::Key::KP_Left => Key::Left,
        gdk::Key::Right | gdk::Key::KP_Right => Key::Right,
        gdk::Key::Return | gdk::Key::KP_Enter => Key::Enter,
        gdk::Key::Escape => Key::Escape,
        gdk::Key::Menu => Key::Menu,
        gdk::Key::Delete | gdk::Key::KP_Delete => Key::Delete,
        gdk::Key::F2 => Key::Rename,
        k => {
            let digit = k.to_unicode()?.to_digit(10)?;
            if digit == 0 {
                return None;
            }
            Key::Digit(digit as u8)
        },
    })
}

/// Space, with which GTK's list activates a row.
pub fn is_space(key: gdk::Key, state: gdk::ModifierType) -> bool {
    matches!(key, gdk::Key::space | gdk::Key::KP_Space) && is_plain(state)
}

/// Says `text` at the bottom of `window`, whose content is a toast overlay,
/// for some seconds.
pub fn tell(window: &adw::ApplicationWindow, text: &str) {
    let Some(overlay) = window.content().and_downcast::<adw::ToastOverlay>() else {
        return;
    };
    // One at a time: the last failure is the one to read.
    overlay.dismiss_all();
    overlay.add_toast(adw::Toast::builder().title(text).use_markup(false).build());
}

/// As [`tell`], that something with `name` failed: text `key`.
pub fn tell_failed(window: &adw::ApplicationWindow, key: &'static str, name: &str) {
    tell(window, &crate::i18n::t(key).replace("{name}", name));
}

/// Says that `name` was not opened, unless the user closed the question which
/// app to use.
pub fn not_opened(window: &adw::ApplicationWindow, name: &str, error: &glib::Error) {
    let closed = error.matches(gtk::DialogError::Dismissed)
        || error.matches(gtk::DialogError::Cancelled)
        || error.matches(gio::IOErrorEnum::Cancelled);
    if !closed {
        eprintln!("Failed to open {name}: {error}");
        tell_failed(window, "main.failed.open", name);
    }
}

/// Says `title` at the bottom of `window`, with a button that calls `on_undo`;
/// `on_gone` once that is no longer offered.
pub fn offer_undo(
    window: &adw::ApplicationWindow,
    title: &str,
    on_undo: impl Fn() + 'static,
    on_gone: impl Fn() + 'static,
) -> Option<adw::Toast> {
    let overlay = window.content().and_downcast::<adw::ToastOverlay>()?;
    overlay.dismiss_all();
    let toast = adw::Toast::builder().title(title).button_label(t("main.undo.button")).build();
    toast.connect_button_clicked(move |_| on_undo());
    toast.connect_dismissed(move |_| on_gone());
    overlay.add_toast(toast.clone());
    Some(toast)
}

/// The content of a window that [`tell`] is for.
pub fn toast_overlay(child: &impl IsA<gtk::Widget>) -> adw::ToastOverlay {
    let overlay = adw::ToastOverlay::new();
    overlay.set_child(Some(child));
    overlay
}

/// Whether `color` is nearer to white than to black, for e2e tests.
pub fn is_light(color: &gtk::gdk::RGBA) -> bool {
    color.red() + color.green() + color.blue() > 1.5
}

/// The button in `widget` that says `label`.
fn button(widget: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        if button.label().as_deref() == Some(label) {
            return Some(button.clone());
        }
    }
    std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
        .find_map(|child| button(&child, label))
}

/// The button of [`offer_undo`] in `window`, while it is offered (for e2e tests).
pub fn undo_button(window: &adw::ApplicationWindow) -> Option<gtk::Button> {
    let overlay = window.content().and_downcast::<adw::ToastOverlay>()?;
    std::iter::successors(overlay.first_child(), gtk::Widget::next_sibling)
        .filter(|child| Some(child) != overlay.child().as_ref())
        .find_map(|toast| button(&toast, t("main.undo.button")))
}

/// What [`tell`] shows in `window` (for e2e tests).
pub fn told(window: &adw::ApplicationWindow) -> Option<String> {
    fn label(widget: &gtk::Widget) -> Option<String> {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            return Some(label.text().to_string());
        }
        std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
            .find_map(|child| label(&child))
    }
    let overlay = window.content().and_downcast::<adw::ToastOverlay>()?;
    // Its other child is the page.
    std::iter::successors(overlay.first_child(), gtk::Widget::next_sibling)
        .filter(|child| Some(child) != overlay.child().as_ref())
        .find_map(|toast| label(&toast))
}

/// Keys with which GTK's list would select a row that [`map_key`] does not
/// tell of.
pub fn moves_selection(key: gdk::Key) -> bool {
    use gdk::Key as K;
    [
        K::Page_Up,
        K::Page_Down,
        K::Home,
        K::End,
        K::KP_Page_Up,
        K::KP_Page_Down,
        K::KP_Home,
        K::KP_End,
    ]
    .contains(&key)
}

/// The start of `text`, enough to show: GTK lays out all it is given, also
/// what does not fit.
fn start_of(text: &str, chars: usize) -> &str {
    text.char_indices().nth(chars).map_or(text, |(end, _)| &text[..end])
}

/// What opens beside a row.
#[derive(Debug, Clone, Copy)]
pub enum Branch {
    Folder,
    /// A command's recent files.
    RecentFiles,
}

/// One row of a list.
pub struct RowSpec<'a> {
    /// Visible index, passed to `on_more`.
    pub index: usize,
    /// Number shortcut shown (1-9).
    pub hint: Option<usize>,
    /// Shown in place of the number (Launcher rows).
    pub icon: Option<gio::Icon>,
    pub text: &'a str,
    pub tooltip: &'a str,
    /// Marker for children that open beside the row.
    pub branch: Option<Branch>,
    /// The row has a context menu, also opened by its "more" button.
    pub more: bool,
}

/// Where a row's context menu opens, in list coordinates.
#[derive(Debug, Clone, Copy)]
pub struct MenuAnchor {
    pub x: f64,
    pub y: f64,
    /// The menu opens to the left of `x` (under a button at the right edge)
    /// instead of to the right, as at the pointer.
    pub end: bool,
}

/// Builds a list row; `on_more` is called with the row's index and the
/// anchor below its "more" button.
pub fn build_row(
    spec: &RowSpec<'_>,
    on_more: impl Fn(usize, Option<MenuAnchor>) + 'static,
) -> gtk::ListBoxRow {
    let first_line = spec.text.lines().find(|l| !l.trim().is_empty());

    // Number shortcut hint for 1-9; kept as an empty slot after that so the
    // text stays aligned.
    let hint = gtk::Label::builder()
        .label(spec.hint.map(|n| n.to_string()).unwrap_or_default())
        .xalign(0.5)
        .width_chars(2)
        .valign(gtk::Align::Center)
        .css_classes(["dim-label", "numeric", "uti-index"])
        .build();
    let title = gtk::Label::builder()
        .label(start_of(first_line.unwrap_or_default().trim(), 300))
        .xalign(0.0)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .lines(1)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        // Bounds the natural width of Launcher levels, which size to fit.
        .max_width_chars(40)
        .build();

    let content = gtk::Box::builder().spacing(12).css_classes(["uti-row-box"]).build();
    match &spec.icon {
        Some(icon) => content.append(
            &gtk::Image::builder()
                .gicon(icon)
                .pixel_size(16)
                .valign(gtk::Align::Center)
                .css_classes(["uti-row-icon"])
                .build(),
        ),
        None => content.append(&hint),
    }
    content.append(&title);

    if let Some(branch) = spec.branch {
        if matches!(branch, Branch::RecentFiles) {
            // Split look (as Windows 7 jump lists): the name launches, the
            // part after the line lists recent files.
            content.append(
                &gtk::Separator::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .css_classes(["uti-row-split"])
                    .build(),
            );
        }
        // A marker, not a button: hovering or clicking the row opens it.
        content.append(
            &gtk::Image::builder()
                .icon_name("go-next-symbolic")
                .valign(gtk::Align::Center)
                .css_classes(["dim-label", "uti-row-button"])
                .build(),
        );
    }
    if spec.more {
        let more = gtk::Button::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text(t("main.more"))
            .valign(gtk::Align::Center)
            .css_classes(["flat", "uti-row-button", "uti-more"])
            .focusable(false)
            .build();
        let index = spec.index;
        more.connect_clicked(move |b| {
            let point = b.ancestor(gtk::ListBox::static_type()).and_then(|list| {
                b.compute_bounds(&list).map(|r| MenuAnchor {
                    x: f64::from(r.x() + r.width()),
                    y: f64::from(r.y() + r.height()),
                    end: true,
                })
            });
            on_more(index, point);
        });
        content.append(&more);
    }

    gtk::ListBoxRow::builder()
        .child(&content)
        .tooltip_text(start_of(spec.tooltip, 2000))
        .css_classes(["uti-row"])
        .build()
}

/// A Launcher level beside a row of `parent` (ADR-037): a list styled like
/// the main one, in a popover that does not grab the pointer or keyboard.
/// The caller sets `pointing_to`.
pub fn cascade_popover(parent: &gtk::ListBox) -> (gtk::Popover, gtk::ListBox) {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .activate_on_single_click(true)
        .focusable(false)
        .css_classes(["navigation-sidebar", "uti-tree"])
        .build();
    let max_height = parent
        .native()
        .and_then(|n| n.surface())
        .and_then(|surface| parent.display().monitor_at_surface(&surface))
        .map_or(600, |m| m.geometry().height() - 64);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .max_content_height(max_height)
        .child(&with_drop_line(&list))
        .build();
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .position(gtk::PositionType::Right)
        // Top edge at the row's top, growing down like classic menus.
        .valign(gtk::Align::Start)
        // No grab: the main window keeps keyboard focus and its clicks.
        .autohide(false)
        .css_classes(["uti-cascade"])
        .child(&scrolled)
        .build();
    popover.set_offset(CASCADE_OVERLAP, -CASCADE_PADDING);
    popover.set_parent(parent);
    crate::desktop::keep_popover_above(&popover);
    (popover, list)
}

/// Footer key hints while the item palette has the keys.
pub fn palette_hints() -> &'static str {
    t("main.hints.palette")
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
pub fn palette_popover(
    parent: &impl IsA<gtk::Widget>,
    categories: &[(&str, &str)],
    width: i32,
) -> PaletteUi {
    let close = gtk::Button::builder()
        .icon_name("window-close-symbolic")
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

/// Pixels a Launcher level overlaps the level it opens from.
pub const CASCADE_OVERLAP: i32 = -2;
/// Padding above a level's first row (style.css, the same in every size), so
/// the row lines up with the row it opened from.
const CASCADE_PADDING: i32 = 6;

/// The text that `row` shows, for checks: of its label, not of its data.
pub fn shown_text(row: &gtk::ListBoxRow) -> Option<String> {
    fn find(widget: &gtk::Widget) -> Option<String> {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            return (!label.has_css_class("uti-index")).then(|| label.text().to_string());
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            if let Some(text) = find(&c) {
                return Some(text);
            }
            child = c.next_sibling();
        }
        None
    }
    find(row.upcast_ref())
}

/// A dim row saying a level has nothing to show (a list placeholder is not
/// shown in a list that never had rows).
pub fn empty_row(text: &str) -> gtk::ListBoxRow {
    gtk::ListBoxRow::builder()
        .child(
            &gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .css_classes(["dim-label", "uti-row-box"])
                .build(),
        )
        .selectable(false)
        .activatable(false)
        .focusable(false)
        .build()
}

/// A separator row between list rows (not selectable or activatable).
pub fn separator_row() -> gtk::ListBoxRow {
    gtk::ListBoxRow::builder()
        .child(&gtk::Separator::new(gtk::Orientation::Horizontal))
        .selectable(false)
        .activatable(false)
        .focusable(false)
        .css_classes(["uti-separator"])
        .build()
}

/// Shows or hides the "more" buttons of `list`'s rows.
pub fn show_more_buttons(list: &gtk::ListBox, visible: bool) {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        let mut child = row.child().and_then(|c| c.first_child());
        while let Some(widget) = child {
            if widget.has_css_class("uti-more") {
                widget.set_visible(visible);
            }
            child = widget.next_sibling();
        }
        i += 1;
    }
}

/// Number of shown "more" buttons in `list` (debug state).
pub fn visible_more_buttons(list: &gtk::ListBox) -> usize {
    let mut n = 0;
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        let mut child = row.child().and_then(|c| c.first_child());
        while let Some(widget) = child {
            n += usize::from(widget.has_css_class("uti-more") && widget.is_visible());
            child = widget.next_sibling();
        }
        i += 1;
    }
    n
}

/// Response id of the delete button of [`delete_folder_dialog`].
pub const DELETE_RESPONSE: &str = "delete";

/// Gives the button `cancel` of `dialog` the focus when it opens, so that Enter
/// alone loses nothing. GTK 4.24 focuses the last button instead of the first.
pub fn focus_cancel(dialog: &adw::AlertDialog, cancel: &str) {
    let label = cancel.to_owned();
    dialog.connect_map(move |dialog| {
        if let Some(cancel) = button(dialog.upcast_ref(), &label) {
            cancel.grab_focus();
        }
    });
}

/// Gives the focus back to the button `cancel` of the open `dialog`, if what is
/// behind it got the focus.
pub fn keep_focus(dialog: &adw::AlertDialog, cancel: &str) {
    let inside = |root: gtk::Root| root.focus().is_some_and(|w| w.is_ancestor(dialog));
    if dialog.is_mapped() && !dialog.root().is_some_and(inside) {
        if let Some(cancel) = button(dialog.upcast_ref(), cancel) {
            cancel.grab_focus();
        }
    }
}

/// Asks before deleting a folder with its items: `title`, `body` and the
/// cancel and delete button labels. Enter cancels: deleting takes a choice.
pub fn delete_folder_dialog(
    title: &str,
    body: &str,
    cancel: &str,
    delete: &str,
) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::new(Some(title), Some(body));
    dialog.add_responses(&[("cancel", cancel), (DELETE_RESPONSE, delete)]);
    dialog.set_response_appearance(DELETE_RESPONSE, adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    focus_cancel(&dialog, cancel);
    dialog
}

/// Action group name of the row context menu actions.
pub const ROW_ACTIONS: &str = "row";

/// Action name (in [`ROW_ACTIONS`]) and shown shortcut.
pub fn menu_action(item: MenuItem) -> (&'static str, Option<&'static str>) {
    use MenuItem::*;
    match item {
        AddToSnippets => ("add-snippet", Some("<Control>d")),
        DeleteFromHistory => ("delete", Some("Delete")),
        Edit => ("edit", Some("F2")),
        NewSnippet => ("new", None),
        MoveUp => ("move-up", None),
        MoveDown => ("move-down", None),
        Delete => ("delete", Some("Delete")),
        AddFolder => ("add-folder", None),
        AddSeparator => ("add-separator", None),
        AddCommand => ("add-command", None),
        AddFile => ("add-file", None),
        AddDirectory => ("add-directory", None),
        AddUrl => ("add-url", None),
        AllItems => ("all-items", None),
        AddToLauncher => ("add-to-launcher", None),
        OpenFolder => ("open-folder", None),
        CopyPath => ("copy-path", None),
        RemoveFromHistory => ("remove-recent", None),
        FixConfig => ("fix-config", None),
    }
}

fn menu_item(item: MenuItem, target: &glib::Variant) -> gio::MenuItem {
    let (action, accel) = menu_action(item);
    let entry = gio::MenuItem::new(Some(t(item.key())), None);
    entry.set_action_and_target_value(Some(&format!("{ROW_ACTIONS}.{action}")), Some(target));
    if let Some(accel) = accel {
        entry.set_attribute_value("accel", Some(&accel.to_variant()));
    }
    entry
}

/// Context menu model for row `index` of Launcher level `depth` (0 for
/// the other tabs); entries are grouped in sections.
pub fn menu_model(sections: &[Vec<MenuItem>], depth: usize, index: usize) -> gio::Menu {
    let target = (depth as i32, index as i32).to_variant();
    let menu = gio::Menu::new();
    for section in sections {
        let part = gio::Menu::new();
        for item in section {
            part.append_item(&menu_item(*item, &target));
        }
        menu.append_section(None, &part);
    }
    menu
}

/// Content of a row drag inside the popup (drops from other apps carry
/// other values).
const DRAG_MARKER: &str = "uti-row";

/// `list` with an insertion line over it, shown while dragging.
pub fn with_drop_line(list: &gtk::ListBox) -> gtk::Overlay {
    let line = gtk::Box::builder()
        .valign(gtk::Align::Start)
        .can_target(false)
        .visible(false)
        .css_classes(["uti-drop-line"])
        .build();
    line.append(
        &gtk::Box::builder()
            .valign(gtk::Align::Center)
            .css_classes(["uti-drop-dot"])
            .build(),
    );
    line.append(
        &gtk::Box::builder()
            .hexpand(true)
            .valign(gtk::Align::Center)
            .css_classes(["uti-drop-bar"])
            .build(),
    );
    let overlay = gtk::Overlay::builder().child(list).build();
    overlay.add_overlay(&line);
    overlay
}

/// Height of the insertion line widget (dot included), for centering it.
const DROP_LINE_HEIGHT: f64 = 6.0;

fn drop_line(list: &gtk::ListBox) -> Option<gtk::Widget> {
    let overlay = list.parent().and_downcast::<gtk::Overlay>()?;
    let mut child = overlay.first_child();
    while let Some(w) = child {
        if w.has_css_class("uti-drop-line") {
            return Some(w);
        }
        child = w.next_sibling();
    }
    None
}

/// Shows the insertion line of `list` at `y` (list coordinates), or hides it.
pub fn show_drop_line(list: &gtk::ListBox, y: Option<f64>) {
    let Some(line) = drop_line(list) else {
        return;
    };
    if let Some(y) = y {
        line.set_margin_top((y - DROP_LINE_HEIGHT / 2.0).max(0.0) as i32);
    }
    line.set_visible(y.is_some());
}

/// The insertion line's top in `list` coordinates, when shown (debug state).
pub fn drop_line_y(list: &gtk::ListBox) -> Option<f64> {
    drop_line(list).filter(|l| l.is_visible()).map(|l| f64::from(l.margin_top()))
}

/// Highlights row `index` of `list` as the folder a drop goes into.
pub fn mark_drop_into(list: &gtk::ListBox, index: Option<usize>) {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if index == Some(i as usize) {
            row.add_css_class("uti-drop-into");
        } else {
            row.remove_css_class("uti-drop-into");
        }
        i += 1;
    }
}

/// The row of `list` highlighted by [`mark_drop_into`] (debug state).
pub fn drop_into(list: &gtk::ListBox) -> Option<usize> {
    (0..)
        .map_while(|i| list.row_at_index(i))
        .position(|r| r.has_css_class("uti-drop-into"))
}

/// Top of row `index` of `list` (its bottom for `below`), in list
/// coordinates.
pub fn row_edge(list: &gtk::ListBox, index: usize, below: bool) -> Option<f64> {
    let b = list.row_at_index(index as i32)?.compute_bounds(list)?;
    Some(f64::from(b.y() + if below { b.height() } else { 0.0 }))
}

/// Lets `row` be dragged while `enabled()` holds; the row is dimmed and
/// shown under the pointer while dragged.
pub fn drag_source(
    row: &gtk::ListBoxRow,
    enabled: impl Fn() -> bool + 'static,
    on_begin: impl Fn() + 'static,
    on_end: impl Fn() + 'static,
) {
    let (r, dragged) = (row.clone(), row.clone());
    crate::desktop::drag_source(
        row.upcast_ref(),
        move || enabled().then(|| gdk::ContentProvider::for_value(&DRAG_MARKER.to_value())),
        move |drag, (x, y)| {
            let image = gtk::WidgetPaintable::new(Some(&r)).current_image();
            gtk::DragIcon::set_from_paintable(drag, &image, x, y);
            r.add_css_class("uti-dragging");
            on_begin();
        },
        move || {
            dragged.remove_css_class("uti-dragging");
            on_end();
        },
    );
}

/// The row of `list` at `y` (list coordinates) and `y` within it.
fn hit_at(list: &gtk::ListBox, y: f64) -> Option<crate::state::drop::Hit> {
    let row = list.row_at_y(y as i32)?;
    let b = row.compute_bounds(list)?;
    Some(crate::state::drop::Hit {
        index: row.index() as usize,
        y: y - f64::from(b.y()),
        height: f64::from(b.height()),
    })
}

/// A drag from another app (no drag of this process behind the drop).
fn external(target: &gtk::DropTarget) -> bool {
    target.current_drop().is_some_and(|d| d.drag().is_none())
}

/// URIs dropped from another app: files, or text holding URIs (links).
fn dropped_uris(value: &glib::Value) -> Option<Vec<String>> {
    if let Ok(files) = value.get::<gdk::FileList>() {
        return Some(files.files().iter().map(|f| f.uri().to_string()).collect());
    }
    if let Ok(file) = value.get::<gio::File>() {
        return Some(vec![file.uri().to_string()]);
    }
    crate::launcher::external::uri_list(&value.get::<String>().ok()?)
}

/// Takes row drags over `list`, and files and links dragged from other
/// apps (always copied, so the other app never deletes them): reports the
/// row under the pointer while moving (and whether the drag is from
/// another app) and at the drop (with the URIs from another app), and
/// scrolls near the edges of its scrolled window. `accept` says whether
/// the current spot takes the drop.
pub fn drop_target(
    list: &gtk::ListBox,
    accept: std::rc::Rc<std::cell::Cell<bool>>,
    on_motion: impl Fn(Option<crate::state::drop::Hit>, bool) + 'static,
    on_leave: impl Fn() + 'static,
    on_drop: impl Fn(Option<crate::state::drop::Hit>, Option<Vec<String>>) + 'static,
) {
    use std::cell::Cell;
    use std::rc::Rc;

    let target =
        gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::MOVE | gdk::DragAction::COPY);
    // A single file: what some apps offer on Windows.
    let types = [gdk::FileList::static_type(), gio::File::static_type(), glib::Type::STRING];
    target.set_types(&types);
    // Pixels to scroll per tick; a ticker runs while it is not zero.
    let scroll = Rc::new(Cell::new(0.0));
    let ticking = Rc::new(Cell::new(false));
    let (lb, a, s, t) = (list.clone(), accept.clone(), scroll.clone(), ticking);
    target.connect_motion(move |target, _, y| {
        let external = external(target);
        on_motion(hit_at(&lb, y), external);
        if let Some(pane) = lb
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        {
            let vy = lb.compute_point(&pane, &gtk::graphene::Point::new(0.0, y as f32));
            let vy = vy.map_or(0.0, |p| f64::from(p.y()));
            s.set(crate::state::drop::autoscroll(vy, f64::from(pane.height())));
            if s.get() != 0.0 && !t.get() {
                t.set(true);
                let (s, t) = (s.clone(), t.clone());
                glib::timeout_add_local(std::time::Duration::from_millis(30), move || {
                    let adj = pane.vadjustment();
                    if s.get() == 0.0 {
                        t.set(false);
                        return glib::ControlFlow::Break;
                    }
                    adj.set_value(adj.value() + s.get());
                    glib::ControlFlow::Continue
                });
            }
        }
        match (a.get(), external) {
            (false, _) => gdk::DragAction::empty(),
            (true, false) => gdk::DragAction::MOVE,
            (true, true) => gdk::DragAction::COPY,
        }
    });
    let s = scroll.clone();
    target.connect_leave(move |_| {
        s.set(0.0);
        on_leave();
    });
    let lb = list.clone();
    target.connect_drop(move |target, value, _, y| {
        scroll.set(0.0);
        if !external(target) {
            if value.get::<String>().ok().as_deref() != Some(DRAG_MARKER) {
                return false;
            }
            on_drop(hit_at(&lb, y), None);
        } else {
            let Some(uris) = dropped_uris(value) else {
                return false;
            };
            on_drop(hit_at(&lb, y), Some(uris));
        }
        accept.get()
    });
    list.add_controller(target);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_types_starts_a_search() {
        let none = gdk::ModifierType::empty();
        for key in [gdk::Key::g, gdk::Key::G, gdk::Key::dead_acute, gdk::Key::Multi_key] {
            assert!(starts_search(key, none), "{key:?}");
            assert!(!starts_search(key, gdk::ModifierType::CONTROL_MASK), "{key:?}");
        }
        for key in [gdk::Key::Home, gdk::Key::BackSpace, gdk::Key::Tab, gdk::Key::space] {
            assert!(!starts_search(key, none), "{key:?}");
        }
        assert!(!starts_search(gdk::Key::Shift_L, gdk::ModifierType::SHIFT_MASK));
    }

    #[test]
    fn letters_search_and_ctrl_d_adds_to_the_snippets() {
        use gdk::ModifierType as M;
        for key in [gdk::Key::s, gdk::Key::S, gdk::Key::d, gdk::Key::D] {
            assert_eq!(map_key(key, M::empty()), None, "{key:?}");
            assert!(starts_search(key, M::empty()), "{key:?}");
        }
        assert_eq!(map_key(gdk::Key::d, M::CONTROL_MASK), Some(Key::AddSnippet));
        // With Caps Lock.
        assert_eq!(map_key(gdk::Key::D, M::CONTROL_MASK | M::LOCK_MASK), Some(Key::AddSnippet));
        for more in [M::SHIFT_MASK, M::ALT_MASK, M::SUPER_MASK] {
            assert_eq!(map_key(gdk::Key::d, M::CONTROL_MASK | more), None, "{more:?}");
        }
    }
}
