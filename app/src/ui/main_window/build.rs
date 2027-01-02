//! Builds the popup and connects its widgets to messages

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::drag::{self, take_rows, DropList};
use super::inspect::register_debug_actions;
use super::keys::{self, KeyHints};
use super::launcher::track_pointer;
use super::menu::{open_menu_on_press, row_actions, ROW_ACTIONS};
use super::{page_name, tab_label, Ui, MAIN_WINDOW_TITLE};
use crate::app::{send, Msg, Sender};
use crate::config::ThemeConfig;
use crate::state::list::{Key, Tab};
use crate::state::nav::Focus;
use crate::state::size::Size;
use crate::ui::notice;

/// Popup widths up to which the key hints leave something out, for text at 100%.
const NARROW: f64 = 300.0;

const NARROWEST: f64 = 240.0;

/// Writes the config at most this often while the window is resized.
const RESIZE_SAVE_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

pub fn build_ui(app: &adw::Application, tx: &Sender, theme: &ThemeConfig) -> Ui {
    let size = Size::parse(&theme.size);
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(100)
        .build();
    let tab_group = adw::ToggleGroup::builder().homogeneous(true).css_classes(["uti-tabs"]).build();
    let mut lists = HashMap::new();

    // Every tab has the same structure (a list with an empty placeholder), so
    // there is always a focus target.
    let drop_ok = Rc::new(Cell::new(false));
    for tab in Tab::ALL {
        let listbox = build_list(tab, tx, &drop_ok);
        lists.insert(tab, listbox.clone());
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .hexpand(true)
            .child(&drag::with_drop_line(&listbox))
            .build();
        stack.add_named(&scrolled, Some(page_name(tab)));

        let (title, icon) = tab_label(tab);
        tab_group.add(
            adw::Toggle::builder()
                .name(page_name(tab))
                .icon_name(icon)
                .tooltip(title)
                .build(),
        );
    }
    let t = tx.clone();
    tab_group.connect_active_name_notify(move |g| {
        let name = g.active_name();
        if let Some(tab) = Tab::ALL.into_iter().find(|t| Some(page_name(*t)) == name.as_deref()) {
            send(&t, Msg::SelectTab(tab));
        }
    });

    let pin = gtk::ToggleButton::builder()
        .icon_name("uti-view-pin-symbolic")
        .tooltip_text(crate::i18n::t("main.pin"))
        .build();
    let t = tx.clone();
    pin.connect_toggled(move |b| send(&t, Msg::SetPinned(b.is_active())));

    let header = adw::HeaderBar::builder()
        .title_widget(&gtk::Box::new(gtk::Orientation::Horizontal, 0))
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    header.pack_start(&tab_group);
    header.pack_end(&pin);

    let search = gtk::SearchEntry::builder().hexpand(true).build();
    let t = tx.clone();
    search.connect_search_changed(move |e| send(&t, Msg::SearchChanged(e.text().to_string())));
    // Hidden in minimal until searching; typing anywhere reveals it.
    let search_bar = gtk::SearchBar::builder()
        .child(&search)
        .search_mode_enabled(size.show_search(false, false))
        .build();
    search_bar.connect_entry(&search);
    let t = tx.clone();
    search_bar.connect_search_mode_enabled_notify(move |b| {
        if b.is_search_mode() {
            send(&t, Msg::SearchRevealed);
        }
    });

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&search_bar);
    toolbar.set_content(Some(&stack));
    let hints = KeyHints::new();
    toolbar.add_bottom_bar(&hints.bar);
    toolbar.set_reveal_bottom_bars(size.show_footer());

    let (width, height) = theme.window_size();
    let root = adw::ApplicationWindow::builder()
        .application(app)
        .title(MAIN_WINDOW_TITLE)
        .resizable(false)
        .default_width(width)
        .default_height(height)
        // Below AdwWindow's implicit 360x294 minimum, which minimal needs.
        .width_request(200)
        .height_request(200)
        .content(&notice::toast_overlay(&toolbar))
        .build();
    // add_css_class keeps GTK's own classes (background, csd): replacing them
    // made the window transparent and square.
    root.add_css_class("uti-popup");
    root.add_css_class(size.css_class());

    // The last one that matches applies.
    for (width, hidden) in
        [(NARROW, &[&hints.number][..]), (NARROWEST, &[&hints.number, &hints.list])]
    {
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            width,
            adw::LengthUnit::Sp,
        ));
        for hint in hidden {
            narrow.add_setter(*hint, "visible", Some(&false.to_value()));
        }
        root.add_breakpoint(narrow);
    }

    // Resizable while pinned, but still a popup: a double click on the header
    // or a drag to the top edge would maximize it.
    root.connect_maximized_notify(|w| {
        if w.is_maximized() {
            w.unmaximize();
        }
    });
    // Nor half the screen for a drag to its side. GTK has no property for it.
    root.connect_realize(|w| {
        let Some(toplevel) = w.surface().and_downcast::<gtk::gdk::Toplevel>() else {
            return;
        };
        let w = w.downgrade();
        toplevel.connect_state_notify(move |toplevel| {
            if toplevel.state().contains(gtk::gdk::ToplevelState::TILED) {
                if let Some(w) = w.upgrade() {
                    w.unmaximize();
                }
            }
        });
    });
    let pending = Rc::new(Cell::new(false));
    for property in ["default-width", "default-height"] {
        let (t, pending) = (tx.clone(), pending.clone());
        root.connect_notify_local(Some(property), move |_, _| {
            if !pending.replace(true) {
                let (t, pending) = (t.clone(), pending.clone());
                glib::timeout_add_local_once(RESIZE_SAVE_DELAY, move || {
                    pending.set(false);
                    send(&t, Msg::Resized);
                });
            }
        });
    }

    let t = tx.clone();
    root.connect_is_active_notify(move |w| send(&t, Msg::FocusChanged(w.is_active())));
    let t = tx.clone();
    root.connect_close_request(move |_| {
        send(&t, Msg::Hide);
        glib::Propagation::Stop
    });

    // The menu lives in the window's widget tree (parented to the stack), so
    // its focus and keys reach the handlers below; both leave it alone.
    let menu = gtk::PopoverMenu::builder()
        .has_arrow(false)
        .position(gtk::PositionType::Bottom)
        // Starts at `pointing_to` instead of being centered on it.
        .halign(gtk::Align::Start)
        .build();
    menu.set_parent(&stack);
    crate::desktop::keep_popover_above(menu.upcast_ref());
    let t = tx.clone();
    menu.connect_closed(move |_| send(&t, Msg::MenuClosed));
    // The popup keeps the size of the page it opened with; a larger
    // submenu ("New") would scroll inside it. Resized once the page's slide
    // (and size interpolation) is over.
    menu.connect_notify_local(Some("visible-submenu"), |menu, _| {
        let menu = menu.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            menu.queue_resize();
            menu.present();
        });
    });
    root.insert_action_group(ROW_ACTIONS, Some(&row_actions(tx)));

    // Keep Nav in step when focus moves by mouse or the Tab key.
    let t = tx.clone();
    let menu_f = menu.clone();
    let (search_f, pin_f, stack_f) = (search.clone(), pin.clone(), stack.clone());
    root.connect_focus_widget_notify(move |w| {
        let Some(widget) = gtk::prelude::GtkWindowExt::focus(w) else {
            return;
        };
        if menu_f.is_visible() {
            return;
        }
        let focus = if widget.is_ancestor(&search_f) || widget == search_f {
            Focus::Search
        } else if widget == pin_f {
            Focus::Pin
        } else if widget.is_ancestor(&stack_f) {
            Focus::List
        } else {
            return;
        };
        send(&t, Msg::FocusMoved(focus));
    });

    // One window-level key handler (capture phase): every navigation key goes
    // to Nav, wherever GTK focus is. Typing in the search entry is left alone.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let t = tx.clone();
    let (search_k, root_k, menu_k) = (search.clone(), root.clone(), menu.clone());
    let (search_bar_k, stack_k, toolbar_k) = (search_bar.clone(), stack.clone(), toolbar.clone());
    keys.connect_key_pressed(move |controller, key, _, state| {
        if menu_k.is_visible() {
            return glib::Propagation::Proceed;
        }
        if state.contains(gdk::ModifierType::CONTROL_MASK) && matches!(key, gdk::Key::f) {
            send(&t, Msg::FocusSearch);
            return glib::Propagation::Stop;
        }
        let focus = gtk::prelude::GtkWindowExt::focus(&root_k);
        let on_list = focus.as_ref().is_some_and(|w| w.is_ancestor(&stack_k));
        // Not in a dialog.
        let in_popup = focus.as_ref().is_none_or(|w| w.is_ancestor(&toolbar_k));
        // The button of `undo::offer_undo`.
        let on_undo = !in_popup
            && root_k
                .content()
                .zip(focus.as_ref())
                .is_some_and(|(content, w)| w.is_ancestor(&content));
        if on_undo && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
            return glib::Propagation::Proceed;
        }
        let in_search = focus.is_some_and(|w| w.is_ancestor(&search_k) || w == search_k);
        // In the search entry it undoes typing.
        if in_popup
            && !in_search
            && keys::is_ctrl(state)
            && matches!(key, gdk::Key::z | gdk::Key::Z)
        {
            send(&t, Msg::Undo);
            return glib::Propagation::Stop;
        }
        // Not left to GtkSearchBar: GTK drops keys for an entry that has the
        // focus but is not laid out yet, the second letter of a fast typist.
        let type_there = || {
            let text = search_k.delegate().and_downcast::<gtk::Text>();
            let Some(text) = text.filter(|text| controller.forward(text)) else {
                return glib::Propagation::Proceed;
            };
            search_bar_k.set_search_mode(true);
            text.grab_focus_without_selecting();
            glib::Propagation::Stop
        };
        let appearing = in_search && !search_k.is_mapped();
        let on_clipboard =
            stack_k.visible_child_name().as_deref() == Some(page_name(Tab::Clipboard));
        let mapped = if on_list && keys::is_space(key, state) {
            // GTK would start the row of the tab, also with the palette or a
            // deeper level open.
            Some(Key::Enter)
        } else {
            keys::map_key(key, state).filter(|k| *k != Key::AddSnippet || on_clipboard)
        };
        let Some(k) = mapped else {
            let starts = in_popup && !in_search && keys::starts_search(key, state);
            // Also Home or Ctrl+V, for the entry that is seen.
            let edits = on_list && search_bar_k.is_search_mode();
            return if appearing || starts || edits {
                type_there()
            } else if on_list && keys::moves_selection(key) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            };
        };
        let typing = in_search
            && matches!(
                k,
                Key::Digit(_) | Key::AddSnippet | Key::Up | Key::Delete | Key::Menu | Key::Rename
            );
        if typing && appearing {
            return type_there();
        }
        if typing {
            return glib::Propagation::Proceed;
        }
        send(&t, Msg::Key(k));
        glib::Propagation::Stop
    });
    root.add_controller(keys);

    Ui {
        root,
        stack,
        tab_group,
        search,
        search_bar,
        toolbar,
        lists,
        pin,
        hints,
        menu,
        drop_ok,
    }
}

fn build_list(tab: Tab, tx: &Sender, drop_ok: &Rc<Cell<bool>>) -> gtk::ListBox {
    let listbox = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .activate_on_single_click(true)
        .focusable(true)
        .css_classes(["navigation-sidebar"])
        .build();
    let t = tx.clone();
    if tab == Tab::Launcher {
        listbox.add_css_class("uti-tree");
        listbox
            .connect_row_activated(move |_, row| send(&t, Msg::TreeClick(0, row.index() as usize)));
        track_pointer(&listbox, 0, tx);
        take_rows(&listbox, DropList::Launcher(0), tx, drop_ok);
    } else {
        listbox.connect_row_activated(move |_, row| send(&t, Msg::Activate(row.index() as usize)));
        if tab == Tab::Snippets {
            take_rows(&listbox, DropList::Snippets, tx, drop_ok);
        }
    }
    open_menu_on_press(&listbox, 0, tx);
    listbox
}

/// An action name and the message it sends.
type ActionSpec = (&'static str, fn() -> Msg);

/// Registers the GActions the extension's panel menu invokes via
/// `org.freedesktop.Application.ActivateAction`.
pub fn register_actions(app: &adw::Application, tx: &Sender) {
    let actions: [ActionSpec; 7] = [
        ("toggle", || Msg::Toggle),
        ("show", || Msg::Show),
        ("hide", || Msg::Hide),
        ("settings", || Msg::OpenSettings(None)),
        ("shortcuts", || Msg::OpenShortcuts),
        ("check-updates", || Msg::CheckUpdates),
        ("quit", || Msg::Quit),
    ];
    // The popup hides, Settings closes.
    app.set_accels_for_action("window.close", &["<Control>w"]);
    app.set_accels_for_action("app.settings", &["<Control>comma"]);
    app.set_accels_for_action("app.shortcuts", &["<Control>question"]);
    register_debug_actions(app, tx);
    for (name, make) in actions {
        let action = gio::SimpleAction::new(name, None);
        let t = tx.clone();
        action.connect_activate(move |_, _| send(&t, make()));
        app.add_action(&action);
    }
}
