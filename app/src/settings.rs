//! Settings window: a sidebar of pages, applied instantly
//!
//! Changes that affect the main window are reported as [`Event`]s; the rest
//! (autostart, opening files and links) is handled here. Launcher items and
//! snippets are edited in the popup (ADR-043).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::config::AppConfig;
use crate::i18n::{tr, LANGUAGES};
use crate::launcher::{default_file, get_launcher_config_path, LauncherFile};
use crate::snippets::SnippetsStore;
use crate::state::appearance::ColorScheme;
use crate::state::menu::MenuItem;
use crate::state::scrollbar::Scrollbar;
use crate::state::settings::SettingsPage;
use crate::sys::{autostart, update};
use crate::ui;

/// `theme.size` values, in the order the settings window lists them.
pub const SIZES: [&str; 3] = ["minimal", "normal", "wide"];
/// Clipboard history limit range and step.
pub const HISTORY_LIMIT: (f64, f64, f64) = (10.0, 500.0, 10.0);

const GITHUB_URL: &str = "https://github.com/noppomario/uti";

/// A settings change the main window applies.
#[derive(Debug)]
pub enum Event {
    Language(String),
    ColorScheme(String),
    Glass(bool),
    Size(String),
    /// Back to the default window size of the current `theme.size`.
    ResetWindowSize,
    Scrollbar(String),
    HistoryLimit(usize),
    DesktopDoubleClick(bool),
    LeftRightClick(bool),
    /// Re-read config.json, launcher.json and snippets.json.
    Reload,
    /// Show the popup with the item palette open.
    OpenPalette,
    /// Show the list of keys.
    Shortcuts,
    /// Replace launcher.json with the default items (confirmed).
    ResetLauncher,
}

type OnEvent = Rc<dyn Fn(Event)>;

/// Position of `value` in `options`, or 0 when absent.
pub fn index_of(options: &[&str], value: &str) -> u32 {
    options.iter().position(|o| *o == value).unwrap_or(0) as u32
}

/// Creates the settings window (not yet shown).
pub fn new_window(app: &adw::Application) -> adw::ApplicationWindow {
    adw::ApplicationWindow::builder()
        .application(app)
        .default_width(780)
        .default_height(620)
        .build()
}

/// Widgets of a populated settings window.
pub struct SettingsUi {
    pub window: adw::ApplicationWindow,
    sidebar: gtk::ListBox,
    stack: gtk::Stack,
    /// Says why launcher.json cannot be edited.
    launcher_invalid: adw::ActionRow,
    reset_size: gtk::Button,
    glass: adw::SwitchRow,
    /// Reports a change of `glass`.
    glass_changed: glib::SignalHandlerId,
    /// Subtitles of `glass` where it can be used and where not.
    glass_says: [String; 2],
}

impl SettingsUi {
    /// Shows the list of keys, unless something is open already.
    pub fn show_shortcuts(&self, lang: &str) {
        if self.window.visible_dialog().is_none() {
            shortcuts(lang).present(Some(&self.window));
        }
    }

    /// Enables the reset button if the popup was `resized`.
    pub fn set_resized(&self, resized: bool) {
        self.reset_size.set_sensitive(resized);
    }

    /// Shows whether the glass is `on`, or that it is not `available`. Not
    /// reported as a change.
    pub fn set_glass(&self, available: bool, on: bool) {
        self.glass.block_signal(&self.glass_changed);
        self.glass.set_active(available && on);
        self.glass.unblock_signal(&self.glass_changed);
        self.glass.set_subtitle(&self.glass_says[usize::from(!available)]);
        self.glass.set_sensitive(available);
    }

    /// Page shown now.
    pub fn page(&self) -> SettingsPage {
        self.stack
            .visible_child_name()
            .and_then(|n| SettingsPage::from_id(&n))
            .unwrap_or_default()
    }

    /// Shows `page`.
    pub fn open(&self, page: SettingsPage) {
        let index = SettingsPage::ALL.iter().position(|p| *p == page).unwrap_or(0);
        if let Some(row) = self.sidebar.row_at_index(index as i32) {
            self.sidebar.select_row(Some(&row));
        }
    }

    /// Shows whether launcher.json can be edited.
    pub fn set_launcher(&self, launcher: &LauncherFile) {
        self.launcher_invalid.set_visible(!launcher.editable());
        self.launcher_invalid
            .set_subtitle(launcher.error.as_deref().unwrap_or_default());
    }
}

/// Development aid (`debug-state`, `debug-setting`): the rows as a person
/// would read and change them.
impl SettingsUi {
    /// Calls `f` for each row of every page until it returns `Some`.
    fn find_row<T>(&self, f: &mut dyn FnMut(&adw::PreferencesRow) -> Option<T>) -> Option<T> {
        fn walk<T>(
            widget: &gtk::Widget,
            f: &mut dyn FnMut(&adw::PreferencesRow) -> Option<T>,
        ) -> Option<T> {
            if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
                return f(row);
            }
            let mut child = widget.first_child();
            while let Some(c) = child {
                if let Some(found) = walk(&c, f) {
                    return Some(found);
                }
                child = c.next_sibling();
            }
            None
        }
        walk(self.stack.upcast_ref(), f)
    }

    /// The open page and the rows of all pages by title, with their value.
    pub fn debug_state(&self) -> serde_json::Value {
        let mut rows = serde_json::Map::new();
        let mut disabled = Vec::new();
        let mut focus = None;
        self.find_row(&mut |row| {
            let value = if let Some(r) = row.downcast_ref::<adw::SwitchRow>() {
                serde_json::json!(r.is_active())
            } else if let Some(r) = row.downcast_ref::<adw::ComboRow>() {
                let item = r.selected_item().and_downcast::<gtk::StringObject>();
                serde_json::json!(item.map(|s| s.string().to_string()))
            } else if let Some(r) = row.downcast_ref::<adw::SpinRow>() {
                serde_json::json!(r.value())
            } else {
                serde_json::Value::Null
            };
            if row.is_visible() {
                rows.insert(row.title().to_string(), value);
                if row.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN) {
                    focus = Some(row.title().to_string());
                }
                if !row.get_sensitive() {
                    disabled.push(row.title().to_string());
                }
            }
            None::<()>
        });
        serde_json::json!({
            "title": self.window.title().map(|t| t.to_string()),
            "active": self.window.is_active(),
            "page": self.page().id(),
            "rows": rows,
            "focus": focus,
            "disabled": disabled,
            "told": ui::told(&self.window),
            "dialog": self.window.visible_dialog().is_some(),
            "shortcuts": self.window.visible_dialog().is_some_and(|d| d.is::<adw::ShortcutsDialog>()),
        })
    }

    /// Gives the row titled `title` the keyboard, as Tab does; `false` without it.
    pub fn debug_focus(&self, title: &str) -> bool {
        self.find_row(&mut |row| (row.title() == title).then(|| row.grab_focus()))
            .unwrap_or(false)
    }

    /// Changes the row titled `title` to `value` (the shown option, `true`
    /// or `false`, a number) through its widget, or presses it.
    ///
    /// # Returns
    ///
    /// Whether there is such a row and value.
    pub fn debug_set(&self, title: &str, value: &str) -> bool {
        self.find_row(&mut |row| {
            if row.title() != title {
                return None;
            }
            if let Some(r) = row.downcast_ref::<adw::SwitchRow>() {
                r.set_active(value == "true");
            } else if let Some(r) = row.downcast_ref::<adw::ComboRow>() {
                let model = r.model()?;
                let index = (0..model.n_items()).find(|&i| {
                    let item = model.item(i).and_downcast::<gtk::StringObject>();
                    item.is_some_and(|s| s.string() == value)
                })?;
                r.set_selected(index);
            } else if let Some(r) = row.downcast_ref::<adw::SpinRow>() {
                r.set_value(value.parse().ok()?);
            } else if let Some(button) = button_in(row.upcast_ref()) {
                button.is_sensitive().then(|| button.emit_clicked())?;
            } else {
                row.downcast_ref::<adw::ActionRow>()?.emit_by_name::<()>("activated", &[]);
            }
            Some(())
        })
        .is_some()
    }
}

/// The button at the end of a row, if it has one.
fn button_in(widget: &gtk::Widget) -> Option<gtk::Button> {
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(button) = c.downcast_ref::<gtk::Button>().cloned().or_else(|| button_in(&c)) {
            return Some(button);
        }
        child = c.next_sibling();
    }
    None
}

/// A header bar over a preferences page.
fn page_view(page: &adw::PreferencesPage) -> adw::ToolbarView {
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(page));
    toolbar
}

/// Fills `window` for `config`, in its language, showing `page`.
pub fn populate(
    window: &adw::ApplicationWindow,
    config: &AppConfig,
    launcher: &LauncherFile,
    page: SettingsPage,
    on_event: OnEvent,
) -> SettingsUi {
    let lang = config.language.as_str();
    let t = |key: &str| tr(lang, key);
    // Differs from the main window's "uti", which the extension looks for.
    window.set_title(Some(&t("windowTitle")));

    let stack = gtk::Stack::new();
    let add_page = |p: SettingsPage, groups: &[adw::PreferencesGroup]| {
        let prefs = adw::PreferencesPage::new();
        for g in groups {
            prefs.add(g);
        }
        stack.add_named(&page_view(&prefs), Some(p.id()));
    };

    // General
    let general = adw::PreferencesGroup::new();
    let autostart_row = adw::SwitchRow::builder()
        .title(t("general.autoStart.label"))
        .subtitle(t("general.autoStart.description"))
        .active(autostart::is_enabled())
        .build();
    let (w, failed) = (window.clone(), t("general.autoStart.failed"));
    autostart_row.connect_active_notify(move |row| {
        let on = row.is_active();
        if on == autostart::is_enabled() {
            return;
        }
        if let Err(e) = autostart::set_enabled(on) {
            eprintln!("Failed to update autostart: {e}");
            ui::tell(&w, &failed);
            // Comes back here, with nothing left to do.
            row.set_active(!on);
        }
    });
    general.add(&autostart_row);
    let language_labels: Vec<String> =
        LANGUAGES.iter().map(|l| t(&format!("general.language.options.{l}"))).collect();
    let language =
        combo(&t("general.language.label"), &language_labels, index_of(&LANGUAGES, lang));
    let e = on_event.clone();
    language.connect_selected_notify(move |row| {
        if let Some(l) = LANGUAGES.get(row.selected() as usize) {
            e(Event::Language((*l).to_string()));
        }
    });
    general.add(&language);
    let e = on_event.clone();
    general.add(&link_row(
        &t("shortcuts.label"),
        Some(&t("shortcuts.description")),
        "uti-go-next-symbolic",
        move || e(Event::Shortcuts),
    ));

    // Mouse
    let mouse = group(&t("sections.mouse"));
    let double_click = adw::SwitchRow::builder()
        .title(t("mouse.desktopDoubleClick.label"))
        .subtitle(t("mouse.desktopDoubleClick.description"))
        .active(config.mouse.desktop_double_click)
        .build();
    let e = on_event.clone();
    double_click.connect_active_notify(move |row| e(Event::DesktopDoubleClick(row.is_active())));
    mouse.add(&double_click);
    let left_right = adw::SwitchRow::builder()
        .title(t("mouse.leftRightClick.label"))
        .subtitle(t("mouse.leftRightClick.description"))
        .active(config.mouse.left_right_click)
        .build();
    let e = on_event.clone();
    left_right.connect_active_notify(move |row| e(Event::LeftRightClick(row.is_active())));
    mouse.add(&left_right);

    // Appearance
    let appearance = adw::PreferencesGroup::new();
    let scheme_labels: Vec<String> = ColorScheme::ALL
        .iter()
        .map(|s| t(&format!("appearance.theme.colorScheme.options.{}", s.id())))
        .collect();
    let current = ColorScheme::parse(&config.theme.color_scheme);
    let scheme = combo(
        &t("appearance.theme.colorScheme.label"),
        &scheme_labels,
        ColorScheme::ALL.iter().position(|s| *s == current).unwrap_or(0) as u32,
    );
    let e = on_event.clone();
    scheme.connect_selected_notify(move |row| {
        if let Some(s) = ColorScheme::ALL.get(row.selected() as usize) {
            e(Event::ColorScheme(s.id().to_string()));
        }
    });
    appearance.add(&scheme);
    // App says whether it can be used (`set_glass`).
    let glass = adw::SwitchRow::builder()
        .title(t("appearance.theme.glass.label"))
        .sensitive(false)
        .build();
    let e = on_event.clone();
    let glass_changed = glass.connect_active_notify(move |row| e(Event::Glass(row.is_active())));
    appearance.add(&glass);
    let size_labels: Vec<String> =
        SIZES.iter().map(|s| t(&format!("appearance.theme.size.options.{s}"))).collect();
    let size = combo(
        &t("appearance.theme.size.label"),
        &size_labels,
        index_of(&SIZES, &config.theme.size),
    );
    let e = on_event.clone();
    size.connect_selected_notify(move |row| {
        if let Some(s) = SIZES.get(row.selected() as usize) {
            e(Event::Size((*s).to_string()));
        }
    });
    appearance.add(&size);
    let reset_size = gtk::Button::builder()
        .label(t("appearance.theme.resize.reset"))
        .valign(gtk::Align::Center)
        .sensitive(config.theme.resized())
        .build();
    let e = on_event.clone();
    reset_size.connect_clicked(move |_| e(Event::ResetWindowSize));
    let resize = adw::ActionRow::builder()
        .title(t("appearance.theme.resize.label"))
        .subtitle(t("appearance.theme.resize.description"))
        .build();
    resize.add_suffix(&reset_size);
    appearance.add(&resize);
    let scrollbar_labels: Vec<String> = Scrollbar::ALL
        .iter()
        .map(|s| t(&format!("appearance.theme.scrollbar.options.{}", s.id())))
        .collect();
    let current = Scrollbar::parse(&config.theme.scrollbar);
    let scrollbar = combo(
        &t("appearance.theme.scrollbar.label"),
        &scrollbar_labels,
        Scrollbar::ALL.iter().position(|s| *s == current).unwrap_or(0) as u32,
    );
    let e = on_event.clone();
    scrollbar.connect_selected_notify(move |row| {
        if let Some(s) = Scrollbar::ALL.get(row.selected() as usize) {
            e(Event::Scrollbar(s.id().to_string()));
        }
    });
    appearance.add(&scrollbar);
    add_page(SettingsPage::Appearance, &[appearance]);

    // Clipboard
    let clipboard = group(&t("sections.clipboard"));
    let (min, max, step) = HISTORY_LIMIT;
    // A value set by hand may lie outside: it is shown, not cut.
    let current = config.clipboard_history_limit as f64;
    let limit = adw::SpinRow::with_range(min.min(current), max.max(current), step);
    limit.set_title(&t("clipboard.historyLimit.label"));
    limit.set_subtitle(&t("clipboard.historyLimit.description"));
    limit.set_value(current);
    let e = on_event.clone();
    limit.connect_value_notify(move |row| e(Event::HistoryLimit(row.value() as usize)));
    clipboard.add(&limit);

    // Snippets and Launcher: edited in the popup, files here.
    let snippets_group = adw::PreferencesGroup::builder().description(t("snippets.hint")).build();
    snippets_group.add(&link_row(
        &t("snippets.openConfig.label"),
        Some(&t("snippets.openConfig.description")),
        "uti-document-edit-symbolic",
        open_json(window, SnippetsStore::get_storage_path(), || {
            "{\n  \"items\": []\n}\n".to_owned()
        }),
    ));
    add_page(SettingsPage::Snippets, &[snippets_group]);

    let launcher_group =
        adw::PreferencesGroup::builder().description(t("launcher.editor.hint")).build();
    let launcher_invalid = adw::ActionRow::builder()
        .title(t("launcher.editor.invalid"))
        .use_markup(false)
        .css_classes(["error"])
        .visible(false)
        .build();
    launcher_invalid.add_prefix(&gtk::Image::from_icon_name("uti-dialog-warning-symbolic"));
    launcher_group.add(&launcher_invalid);
    let e = on_event.clone();
    launcher_group.add(&link_row(
        &t("launcher.palette.label"),
        Some(&t("launcher.palette.description")),
        "uti-list-add-symbolic",
        move || e(Event::OpenPalette),
    ));
    launcher_group.add(&link_row(
        &t("launcher.openConfig.label"),
        Some(&t("launcher.openConfig.description")),
        "uti-document-edit-symbolic",
        open_json(window, get_launcher_config_path(), default_file),
    ));
    let (e, w, l) = (on_event.clone(), window.clone(), lang.to_owned());
    launcher_group.add(&link_row(
        &t("launcher.reset.label"),
        Some(&t("launcher.reset.description")),
        "uti-edit-undo-symbolic",
        move || {
            let t = |key: &str| tr(&l, key);
            let dialog = adw::AlertDialog::new(
                Some(&t("launcher.reset.confirm")),
                Some(&t("launcher.reset.confirmBody")),
            );
            dialog.add_responses(&[
                ("cancel", &t("launcher.editor.cancel")),
                ("reset", &t("launcher.reset.button")),
            ]);
            dialog.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
            dialog.set_close_response("cancel");
            crate::ui::focus_cancel(&dialog, &t("launcher.editor.cancel"));
            let e = e.clone();
            dialog.connect_response(Some("reset"), move |_, _| e(Event::ResetLauncher));
            dialog.present(Some(&w));
        },
    ));
    add_page(SettingsPage::Launcher, &[launcher_group]);

    // Advanced
    let advanced = group(&t("sections.advanced"));
    let w = window.clone();
    advanced.add(&link_row(
        &t("advanced.openConfigFolder"),
        None,
        "uti-folder-open-symbolic",
        move || {
            let dir = AppConfig::get_config_dir();
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("Failed to create {}: {e}", dir.display());
                ui::tell_failed(&w, "main.failed.save", &dir.display().to_string());
                return;
            }
            open_path(&w, &dir);
        },
    ));
    let e = on_event.clone();
    advanced.add(&link_row(
        &t("advanced.reloadConfig"),
        None,
        "uti-view-refresh-symbolic",
        move || e(Event::Reload),
    ));
    add_page(SettingsPage::General, &[general, mouse, clipboard, advanced]);

    // About
    let about = adw::PreferencesGroup::new();
    let version = adw::ActionRow::builder().title(t("about.version.label")).build();
    // Pictures that are compared do not change with each release.
    let pictures = std::env::var_os("UTI_DEBUG_SNAPSHOT").is_some();
    version.add_suffix(
        &gtk::Label::builder()
            .label(if pictures {
                "0.0.0"
            } else {
                env!("CARGO_PKG_VERSION")
            })
            .css_classes(["dim-label", "numeric"])
            .selectable(true)
            .build(),
    );
    about.add(&version);
    let w = window.clone();
    about.add(&link_row(
        &t("about.checkForUpdates.label"),
        None,
        "adw-external-link-symbolic",
        move || crate::app::open_software_updates(&w),
    ));
    let w = window.clone();
    about.add(&link_row(
        &t("about.openGitHub.label"),
        Some(&t("about.openGitHub.description")),
        "adw-external-link-symbolic",
        move || open_uri(&w, GITHUB_URL),
    ));
    if let Some(command) = update::command() {
        about.add(&command_row(
            &t("about.updateCommand.label"),
            command,
            &t("about.updateCommand.copy"),
        ));
    }
    add_page(SettingsPage::About, &[about]);

    // Sidebar
    let sidebar = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
    for p in SettingsPage::ALL {
        let row = gtk::Box::builder().spacing(12).build();
        row.append(&gtk::Image::from_icon_name(p.icon()));
        row.append(&gtk::Label::new(Some(&t(&format!("sections.{}", p.id())))));
        sidebar.append(&row);
    }
    let split = adw::NavigationSplitView::new();
    let content = adw::NavigationPage::builder()
        .title(t(&format!("sections.{}", page.id())))
        .child(&stack)
        .build();
    let (st, sp, c, l) = (stack.clone(), split.clone(), content.clone(), lang.to_owned());
    sidebar.connect_row_selected(move |_, row| {
        let Some(p) = row.and_then(|r| SettingsPage::ALL.get(r.index() as usize)) else {
            return;
        };
        st.set_visible_child_name(p.id());
        c.set_title(&tr(&l, &format!("sections.{}", p.id())));
        sp.set_show_content(true);
    });
    let sidebar_view = adw::ToolbarView::new();
    sidebar_view.add_top_bar(&adw::HeaderBar::new());
    sidebar_view.set_content(Some(
        &gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&sidebar)
            .build(),
    ));
    split.set_sidebar(Some(
        &adw::NavigationPage::builder()
            .title(t("windowTitle"))
            .child(&sidebar_view)
            .build(),
    ));
    split.set_content(Some(&content));
    // The overlay stays, with what it tells, when the page is built again.
    match window.content().and_downcast::<adw::ToastOverlay>() {
        Some(overlay) => overlay.set_child(Some(&split)),
        None => window.set_content(Some(&ui::toast_overlay(&split))),
    }

    let ui = SettingsUi {
        window: window.clone(),
        sidebar,
        stack,
        launcher_invalid,
        reset_size,
        glass,
        glass_changed,
        glass_says: ["description", "unavailable"]
            .map(|says| t(&format!("appearance.theme.glass.{says}"))),
    };
    ui.set_launcher(launcher);
    ui.open(page);
    ui
}

fn group(title: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder().title(title).build()
}

fn combo(title: &str, labels: &[String], selected: u32) -> adw::ComboRow {
    let model = gtk::StringList::new(&labels.iter().map(String::as_str).collect::<Vec<_>>());
    adw::ComboRow::builder().title(title).model(&model).selected(selected).build()
}

/// An activatable row with a trailing icon that runs `on_activate`.
fn link_row(
    title: &str,
    subtitle: Option<&str>,
    icon: &str,
    on_activate: impl Fn() + 'static,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(title).activatable(true).build();
    if let Some(subtitle) = subtitle {
        row.set_subtitle(subtitle);
    }
    row.add_suffix(&gtk::Image::from_icon_name(icon));
    row.connect_activated(move |_| on_activate());
    row
}

/// The keys of the popup by where they work: what the popup does not show, not
/// what anyone tries (Enter, Esc).
fn shortcuts(lang: &str) -> adw::ShortcutsDialog {
    let key_of = |item| ui::menu_action(item).1.unwrap_or_default();
    let sections = [
        (
            "shortcuts.everywhere",
            vec![
                ("shortcuts.menu", "<Shift>F10 Menu"),
                ("shortcuts.number", "1...9"),
                ("shortcuts.search", "<Control>f"),
                ("shortcuts.move", "Left Right Up Down"),
                ("main.undo.button", "<Control>z"),
            ],
        ),
        (
            "sections.clipboard",
            vec![
                ("main.menu.addToSnippets", key_of(MenuItem::AddToSnippets)),
                ("main.menu.deleteFromHistory", key_of(MenuItem::DeleteFromHistory)),
            ],
        ),
        (
            "sections.snippets",
            vec![
                ("main.menu.edit", key_of(MenuItem::Edit)),
                ("main.menu.delete", key_of(MenuItem::Delete)),
            ],
        ),
        (
            "sections.launcher",
            vec![
                ("shortcuts.open", "Right Left"),
                ("main.menu.edit", key_of(MenuItem::Edit)),
                ("main.menu.delete", key_of(MenuItem::Delete)),
            ],
        ),
    ];
    let dialog = adw::ShortcutsDialog::new();
    for (title, keys) in sections {
        let section = adw::ShortcutsSection::new(Some(&tr(lang, title)));
        for (title, key) in keys {
            let item = adw::ShortcutsItem::new(&tr(lang, title), key);
            // What works without the key.
            match title {
                "shortcuts.menu" => item.set_subtitle(&tr(lang, "shortcuts.rightClick")),
                "shortcuts.search" => item.set_subtitle(&tr(lang, "shortcuts.typing")),
                _ => {},
            }
            section.add(item);
        }
        dialog.add(section);
    }
    dialog
}

/// A row showing a selectable shell `command` with a copy button.
fn command_row(title: &str, command: &'static str, copy_label: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .use_markup(false)
        .subtitle_selectable(true)
        .build();
    // Not in the builder, which would still read it as markup.
    row.set_subtitle(command);
    let copy = gtk::Button::builder()
        .icon_name("uti-edit-copy-symbolic")
        .tooltip_text(copy_label)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    copy.connect_clicked(move |b| {
        b.clipboard().set_text(command);
        b.set_icon_name("uti-object-select-symbolic");
        let b = b.downgrade();
        glib::timeout_add_seconds_local_once(2, move || {
            if let Some(b) = b.upgrade() {
                b.set_icon_name("uti-edit-copy-symbolic");
            }
        });
    });
    row.add_suffix(&copy);
    row
}

/// Returns a handler that creates `path` with `default` if missing, then
/// opens it in the default editor.
fn open_json(
    window: &adw::ApplicationWindow,
    path: PathBuf,
    default: fn() -> String,
) -> impl Fn() + 'static {
    let window = window.clone();
    move || {
        if !path.exists() {
            let created = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| crate::sys::fs::write_atomic(&path, default().as_bytes()));
            if let Err(e) = created {
                eprintln!("Failed to create {}: {e}", path.display());
                ui::tell_failed(&window, "main.failed.save", &path.display().to_string());
                return;
            }
        }
        open_path(&window, &path);
    }
}

fn open_path(window: &adw::ApplicationWindow, path: &Path) {
    let file = gio::File::for_path(path);
    let shown = path.display().to_string();
    if crate::sys::dry_open(&shown) {
        return;
    }
    let w = window.clone();
    gtk::FileLauncher::new(Some(&file)).launch(Some(window), None::<&gio::Cancellable>, move |r| {
        if let Err(e) = r {
            ui::not_opened(&w, &shown, &e);
        }
    });
}

fn open_uri(window: &adw::ApplicationWindow, uri: &'static str) {
    if crate::sys::dry_open(uri) {
        return;
    }
    let w = window.clone();
    gtk::UriLauncher::new(uri).launch(Some(window), None::<&gio::Cancellable>, move |r| {
        if let Err(e) = r {
            ui::not_opened(&w, uri, &e);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_of_falls_back_to_first() {
        assert_eq!(index_of(&SIZES, "wide"), 2);
        assert_eq!(index_of(&SIZES, "huge"), 0);
        assert_eq!(index_of(&LANGUAGES, "ja"), 1);
    }

    #[test]
    fn every_option_is_translated() {
        for lang in LANGUAGES {
            for s in SIZES {
                let key = format!("appearance.theme.size.options.{s}");
                assert_ne!(tr(lang, &key), key);
            }
            for s in ColorScheme::ALL {
                let key = format!("appearance.theme.colorScheme.options.{}", s.id());
                assert_ne!(tr(lang, &key), key);
            }
            for s in Scrollbar::ALL {
                let key = format!("appearance.theme.scrollbar.options.{}", s.id());
                assert_ne!(tr(lang, &key), key);
            }
            for l in LANGUAGES {
                let key = format!("general.language.options.{l}");
                assert_ne!(tr(lang, &key), key);
            }
        }
    }
}
