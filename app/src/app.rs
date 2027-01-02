//! Main popup window controller
//!
//! Widgets send [`Msg`] values over a channel; one local task owns the model
//! and handles them in order, so no `RefCell` is needed and signal handlers
//! never re-enter the model. Keyboard focus is decided by [`Nav`]; after
//! every message the GTK focus is moved to match it.
//!
//! [`App::update`] only says who handles a message: the methods of [`App`] are
//! in `ui/`, in the file of their subject.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::clipboard::ClipboardStore;
use crate::config::AppConfig;
use crate::desktop::{self, Desktop, DesktopEvent};
use crate::launcher::apps::AppMeta;
use crate::launcher::entry::Entry;
use crate::launcher::palette::Places;
use crate::launcher::power::PowerAction;
use crate::launcher::{get_launcher_config_path, LauncherFile};
use crate::snippets::SnippetsStore;
use crate::state::clipboard::LastRead;
use crate::state::drag::Drags;
use crate::state::drop::Hit;
use crate::state::list::{Key, Tab};
use crate::state::menu::MenuItem;
use crate::state::nav::{Focus, Nav};
use crate::state::rerender::Busy;
use crate::state::settings::SettingsPage;
use crate::state::undo::Offer;
use crate::state::window::WindowState;
use crate::sys::apps::{app_argv, app_meta};
use crate::sys::debug_keys;
use crate::sys::places::load_places;
use crate::ui::main_window::build::{build_ui, register_actions};
use crate::ui::main_window::drag::{DragState, DropList};
use crate::ui::main_window::inspect::debug_snapshot;
use crate::ui::main_window::item_editor::OpenEditor;
use crate::ui::main_window::item_form::EditorEvent;
use crate::ui::main_window::launcher::{load_apps, CascadeLevel};
use crate::ui::main_window::menu::MenuAnchor;
use crate::ui::main_window::palette::OpenPalette;
use crate::ui::main_window::{TabData, Ui};
use crate::ui::open::open_software_updates;
use crate::ui::settings;

/// Messages handled by the main window.
#[derive(Debug)]
pub enum Msg {
    Toggle,
    /// See [`DesktopEvent::TrayClicked`].
    #[cfg(windows)]
    TrayClicked(Instant),
    Show,
    Hide,
    /// The window has had a new size for a moment.
    Resized,
    /// The extension has the position request; show the window now.
    Present,
    /// High contrast was turned on or off.
    ContrastChanged,
    FocusChanged(bool),
    /// GNOME Shell (desktop background, panel) was clicked.
    ShellPressed,
    /// The daemon saw a left double click somewhere.
    DoubleClicked,
    /// The extension's answer to `PointerOnDesktop`.
    PointerOnDesktop(bool),
    /// The daemon saw a right press while left was held.
    LeftRightClicked,
    /// The daemon or the extension (re)appeared on the bus.
    ServicesAppeared,
    SetPinned(bool),
    /// Opens the settings window, at the General page for `None`.
    OpenSettings(Option<SettingsPage>),
    /// Show the list of keys, over Settings.
    OpenShortcuts,
    CheckUpdates,
    Quit,
    /// A tab button was clicked.
    SelectTab(Tab),
    SearchChanged(String),
    /// A navigation key, routed by [`Nav`] according to the current focus.
    Key(Key),
    /// GTK focus moved (mouse click or Tab key).
    FocusMoved(Focus),
    FocusSearch,
    /// The search bar was revealed (typing in minimal).
    SearchRevealed,
    /// A row was clicked; visible index in the current tab.
    Activate(usize),
    /// Context menu of visible row `index` of Launcher level `depth` (0
    /// for the other tabs), at this point in its list (`None`: below the
    /// row). An index past the rows is the empty space below them.
    OpenMenu(usize, usize, Option<MenuAnchor>),
    MenuClosed,
    /// Shortly after the menu closed: hide if focus went to another window.
    MenuSettled,
    /// A context menu entry chosen for row `index` of level `depth` (as in
    /// [`Msg::OpenMenu`]).
    RowAction(MenuItem, usize, usize),
    /// Re-render the Launcher keeping its open levels (recent files
    /// changed).
    LauncherRefresh,
    /// The system refused a power action.
    PowerFailed(PowerAction),
    /// The folder delete confirmation closed; the folder id when confirmed.
    DeleteConfirmed(Option<String>),
    /// Undo what is offered ([`App::changes`]).
    Undo,
    /// The offer with this number to undo is gone.
    UndoGone(u64),
    /// A Launcher row at this depth (0: the tab's list) was clicked.
    TreeClick(usize, usize),
    /// The pointer moved onto a Launcher row at this depth.
    TreeHover(usize, usize),
    /// The pointer left the rows of this Launcher depth.
    TreeLeave(usize),
    /// The hover delay of this token passed.
    TreeHoverElapsed(u64),
    /// A row drag started from visible row `index` of a list.
    DragBegin(DropList, usize),
    /// A drag moved over a list (`None`: below its rows); `true` for a
    /// drag from another app.
    DragMotion(DropList, Option<Hit>, bool),
    DragLeave(DropList),
    /// A row (or URIs from another app) was dropped on a list; applied once
    /// the drag has ended.
    Drop(DropList, Option<Hit>, Option<Vec<String>>),
    /// A drag from another app left a list this long ago, with this token.
    ExternalLeft(u64),
    /// The row drag ended (dropped or cancelled).
    DragEnd,
    /// A palette category tab was chosen.
    PaletteTab(usize),
    /// A palette row was pressed (selects it; the palette takes the keys).
    PalettePress(usize),
    PaletteClose,
    /// Something happened in the item editor.
    Editor(EditorEvent),
    /// Shortly after the editor's file chooser closed.
    DialogSettled,
    /// New clipboard text, reported by the desktop.
    ClipboardText(String),
    /// The clipboard's text, read on focus.
    ClipboardRead(String),
    /// Installed applications changed.
    AppsChanged,
    /// The icons of the apps are there, on Windows some seconds later.
    IconsLoaded,
    Setting(settings::Event),
    /// Development aid: `UTI_DEBUG_SNAPSHOT` after a `debug-key`.
    DebugSnapshot,
    /// The same of the settings window.
    DebugSnapshotSettings,
    /// Development aid: write the Launcher state and row positions as JSON.
    DebugState(String),
    /// Development aid: `title=value` for a row of the settings window,
    /// `page=id` to show another page, or `close`.
    DebugSetting(String),
    /// Open the palette asked for from Settings, now that the popup is shown.
    PresentPalette,
    /// Rebuild the settings window (language changed).
    RepopulateSettings,
    SettingsClosed,
}

pub type Sender = async_channel::Sender<Msg>;

pub fn send(tx: &Sender, msg: Msg) {
    // Unbounded: only fails once the model task has ended (app quitting).
    let _ = tx.try_send(msg);
}

/// Main window model.
pub struct App {
    pub tx: Sender,
    pub ui: Ui,
    pub window: WindowState,
    pub nav: Nav,
    pub desktop: Box<dyn Desktop>,
    pub tabs: HashMap<Tab, TabData>,
    pub history: ClipboardStore,
    /// What can be undone while `undo_toast` offers it.
    pub undo_offer: Offer,
    pub undo_toast: Option<adw::Toast>,
    /// Text last read on focus ([`App::read_clipboard`]).
    clipboard_read: LastRead,
    pub snippets: SnippetsStore,
    /// The history item or snippet that the menu is of: its row moves when
    /// something is copied meanwhile.
    pub menu_id: Option<String>,
    /// The dialog that asks before a folder is deleted, while it is open.
    pub question: glib::WeakRef<adw::AlertDialog>,
    /// Window height already trimmed to whole rows.
    pub rows_fitted: Rc<Cell<bool>>,
    /// Window size last set by the app; any other was set by the user.
    pub applied_size: Rc<Cell<(i32, i32)>>,
    /// Size it had when it was pinned: less than asked for on a small screen.
    pub pinned_size: (i32, i32),
    pub launcher: LauncherFile,
    /// Installed apps shown in launcher search, loaded once and refreshed
    /// by `AppInfoMonitor` (no rescans per keystroke).
    pub apps: Vec<gio::AppInfo>,
    /// Command line of each app (field codes removed), for command icons.
    pub app_argv: Vec<Vec<String>>,
    /// What the launcher tree needs of each app in `apps`.
    pub app_meta: Vec<AppMeta>,
    /// Application names with recent files, read when Launcher rows are
    /// built.
    pub recent_apps: HashSet<String>,
    /// Home, user directories and bookmarks, read at start.
    pub places: Places,
    pub home: PathBuf,
    /// Rows of the Launcher tab's list.
    pub launcher_rows: Vec<Entry>,
    /// Open Launcher levels, mirroring `nav.tree()` depths 1..
    pub cascade: Vec<CascadeLevel>,
    pub config: AppConfig,
    pub settings: Option<settings::SettingsUi>,
    /// The stylesheet of the glass, while the popup is see-through.
    pub glass: Option<gtk::CssProvider>,
    pub drag: Option<DragState>,
    pub palette: Option<OpenPalette>,
    /// The item editor beside the popup, when open.
    pub editor: Option<OpenEditor>,
    /// Category the palette opens on (the last one shown).
    pub palette_category: usize,
    pub drags: Drags,
    /// Open the palette once the popup is shown (from Settings).
    pub palette_pending: bool,
    /// When the window was hidden last.
    #[cfg(windows)]
    pub hidden_at: Option<Instant>,
    /// Levels closed during a drag, unparented once it ends (the dragged
    /// row may be in one).
    pub parked: Vec<gtk::Popover>,
}

/// Builds the main window and starts the message loop; shows the window
/// unless `minimized`, or opens Settings with `open_settings`.
pub fn start(app: &adw::Application, minimized: bool, open_settings: bool) {
    let (tx, rx) = async_channel::unbounded();
    let config = AppConfig::load();
    crate::i18n::set_language(&config.language);
    let ui = build_ui(app, &tx, &config.theme);
    register_actions(app, &tx);

    let t = tx.clone();
    let desktop = desktop::connect(app, &config, move |event| {
        send(
            &t,
            match event {
                DesktopEvent::Toggle => Msg::Toggle,
                #[cfg(windows)]
                DesktopEvent::TrayClicked(pressed) => Msg::TrayClicked(pressed),
                DesktopEvent::Show => Msg::Show,
                DesktopEvent::OpenSettings => Msg::OpenSettings(None),
                DesktopEvent::Quit => Msg::Quit,
                DesktopEvent::DoubleClicked => Msg::DoubleClicked,
                DesktopEvent::LeftRightClicked => Msg::LeftRightClicked,
                DesktopEvent::ClipboardText(text) => Msg::ClipboardText(text),
                DesktopEvent::ShellPressed => Msg::ShellPressed,
                DesktopEvent::ServicesAppeared => Msg::ServicesAppeared,
            },
        );
    });
    desktop.init_window(ui.root.upcast_ref());

    let mut history = ClipboardStore::load_default();
    history.max_items = config.clipboard_history_limit;

    let mut window = WindowState::new();
    window.set_desktop_double_click(config.mouse.desktop_double_click);
    window.set_left_right_click(config.mouse.left_right_click);
    let apps = load_apps(&tx);
    let argv = app_argv(&apps);
    let mut model = App {
        tx: tx.clone(),
        ui,
        window,
        nav: Nav::new(),
        desktop,
        tabs: Tab::ALL.iter().map(|t| (*t, TabData::default())).collect(),
        history,
        undo_offer: Offer::default(),
        undo_toast: None,
        clipboard_read: LastRead::default(),
        snippets: SnippetsStore::load(&SnippetsStore::get_storage_path()),
        menu_id: None,
        question: glib::WeakRef::new(),
        rows_fitted: Rc::default(),
        applied_size: Rc::new(Cell::new(config.theme.window_size())),
        pinned_size: config.theme.window_size(),
        launcher: LauncherFile::load(&get_launcher_config_path()),
        app_meta: app_meta(&apps, &argv),
        app_argv: argv,
        apps,
        recent_apps: HashSet::new(),
        places: load_places(),
        home: glib::home_dir(),
        launcher_rows: Vec::new(),
        cascade: Vec::new(),
        config,
        settings: None,
        glass: None,
        drag: None,
        drags: Drags::default(),
        palette: None,
        editor: None,
        palette_category: 0,
        palette_pending: false,
        #[cfg(windows)]
        hidden_at: None,
        parked: Vec::new(),
    };
    let t = tx.clone();
    let app_monitor = gio::AppInfoMonitor::get();
    app_monitor.connect_changed(move |_| send(&t, Msg::AppsChanged));
    let t = tx.clone();
    adw::StyleManager::default()
        .connect_high_contrast_notify(move |_| send(&t, Msg::ContrastChanged));
    model.apply_color_scheme();
    model.apply_scrollbar();
    for tab in Tab::ALL {
        model.refresh(tab);
    }
    model.show_tab(model.nav.tab());

    if open_settings {
        send(&tx, Msg::OpenSettings(None));
    } else if !minimized {
        send(&tx, Msg::Show);
    }
    glib::spawn_future_local(async move {
        // Reports nothing once dropped.
        let _app_monitor = app_monitor;
        while let Ok(msg) = rx.recv().await {
            model.update(msg);
        }
    });
}

impl App {
    fn update(&mut self, msg: Msg) {
        if debug_keys() {
            let text = format!("{msg:?}");
            // Not what was copied or typed; `Msg::Key` has a line of its own.
            let shown = match msg {
                Msg::Editor(EditorEvent::Save(_)) => "Editor(Save)",
                Msg::ClipboardText(_)
                | Msg::ClipboardRead(_)
                | Msg::SearchChanged(_)
                | Msg::Drop(..)
                | Msg::Key(_) => text.split('(').next().unwrap_or_default(),
                _ => &text,
            };
            eprintln!(
                "DEBUG msg={shown} active={} nav_focus={:?}",
                self.ui.root.is_active(),
                self.nav.focus()
            );
        }
        let command = match msg {
            Msg::Toggle => self.window.toggle(Instant::now()),
            #[cfg(windows)]
            Msg::TrayClicked(pressed) => {
                self.window.tray_clicked(pressed, self.hidden_at, Instant::now())
            },
            Msg::Show => self.window.show(Instant::now()),
            Msg::Hide => self.window.hide(),
            Msg::FocusChanged(false) if !self.desktop.left(self.ui.root.upcast_ref()) => None,
            Msg::FocusChanged(false) => self.focus_lost(),
            Msg::ShellPressed => self.window.shell_pressed(Instant::now()),
            Msg::DoubleClicked => self.window.double_clicked(),
            Msg::PointerOnDesktop(on) => self.window.pointer_on_desktop(on, Instant::now()),
            Msg::LeftRightClicked => self.window.left_right_clicked(Instant::now()),
            Msg::ServicesAppeared => {
                self.services_appeared();
                None
            },
            Msg::FocusChanged(true) => {
                if !self.desktop.watches_clipboard() {
                    self.read_clipboard();
                }
                None
            },
            Msg::SetPinned(pinned) => self.set_pinned(pinned),
            Msg::AppsChanged | Msg::IconsLoaded | Msg::LauncherRefresh
                if self.busy().rows_wait(matches!(msg, Msg::LauncherRefresh)) =>
            {
                let t = self.tx.clone();
                glib::timeout_add_local_once(Duration::from_millis(200), move || send(&t, msg));
                None
            },
            // The popup is hidden by then: shown again, to say so.
            Msg::PowerFailed(action) => {
                self.power_failed(action);
                None
            },
            Msg::LauncherRefresh => {
                self.rerender_launcher(None);
                None
            },
            // Hidden again before the desktop knew where to show it.
            Msg::Present if !self.window.is_visible() => None,
            Msg::ContrastChanged => {
                self.sync_glass();
                None
            },
            Msg::Present => {
                self.present();
                None
            },
            Msg::PresentPalette => {
                self.present_palette();
                None
            },
            Msg::Resized => {
                self.save_window_size();
                None
            },
            Msg::OpenSettings(page) => {
                self.open_settings(page.unwrap_or_default());
                self.hide_for_settings()
            },
            Msg::OpenShortcuts => self.open_shortcuts(),
            Msg::Setting(event) => {
                self.apply_setting(event);
                None
            },
            Msg::RepopulateSettings => {
                self.repopulate_settings();
                None
            },
            Msg::DebugSnapshot => {
                self.snapshot_popovers();
                None
            },
            Msg::DebugSnapshotSettings => {
                if let Some(ui) = &self.settings {
                    debug_snapshot(&ui.window, &[]);
                }
                None
            },
            Msg::DebugSetting(change) => {
                self.debug_setting(&change);
                None
            },
            Msg::DebugState(path) => {
                self.write_state(&path);
                None
            },
            Msg::SettingsClosed => {
                self.settings = None;
                None
            },
            Msg::CheckUpdates => {
                open_software_updates(&self.ui.root);
                None
            },
            Msg::Quit => {
                if let Some(app) = self.ui.root.application() {
                    app.quit();
                }
                None
            },
            Msg::SelectTab(tab) => {
                let effect = self.nav.select_tab(tab);
                self.navigate(effect)
            },
            Msg::SearchChanged(query) => {
                self.search_for(query);
                self.sync_search_bar();
                None
            },
            Msg::Key(key) => self.key_pressed(key),
            Msg::FocusMoved(focus) => {
                self.focus_moved(focus);
                None
            },
            Msg::FocusSearch => {
                self.nav.focus_search();
                self.sync_focus();
                None
            },
            Msg::SearchRevealed => {
                // The bar moves focus to the entry itself; grabbing it again
                // would select the typed text.
                self.nav.focus_search();
                None
            },
            Msg::Activate(i) => self.activate(i),
            Msg::OpenMenu(depth, i, point) => {
                self.open_menu(depth, i, point);
                None
            },
            Msg::MenuClosed => {
                self.menu_closed();
                None
            },
            // Another one is open by now, counted for itself.
            Msg::MenuSettled if self.ui.menu.is_visible() => self.window.popover_closed(true),
            Msg::MenuSettled => self.menu_settled(),
            Msg::RowAction(item, depth, i) => {
                self.row_action(item, depth, i);
                None
            },
            Msg::DeleteConfirmed(id) => {
                self.delete_confirmed(id);
                None
            },
            Msg::Undo => {
                self.undo();
                None
            },
            Msg::UndoGone(offer) => {
                self.undo_offer.gone(offer);
                None
            },
            Msg::ClipboardText(text) => {
                self.add_history(text);
                None
            },
            Msg::ClipboardRead(text) => {
                if self.clipboard_read.is_new(&text) {
                    self.add_history(text);
                }
                None
            },
            Msg::AppsChanged => {
                self.apps_changed();
                None
            },
            Msg::IconsLoaded => {
                self.rerender_launcher(None);
                None
            },
            Msg::TreeClick(depth, index) => self.tree_click(depth, index),
            // Windows tells of the pointer during a drag too: `drag_motion`
            // says what opens and closes then.
            Msg::TreeHover(..) | Msg::TreeLeave(_) if self.drag.is_some() => None,
            Msg::TreeHover(depth, index) => {
                self.tree_hover(depth, index);
                None
            },
            Msg::TreeLeave(depth) => {
                if let Some(tree) = self.nav.pointer_tree() {
                    tree.leave(depth);
                }
                None
            },
            Msg::TreeHoverElapsed(token) => {
                let action = self.nav.pointer_tree().and_then(|t| t.hover_elapsed(token));
                self.tree_action(action)
            },
            Msg::DragBegin(list, index) => {
                self.drag_begin(list, index);
                None
            },
            Msg::DragMotion(list, hit, external) => {
                self.drag_over(list, hit, external);
                None
            },
            Msg::ExternalLeft(token) => {
                self.external_left(token);
                None
            },
            Msg::DragLeave(list) => {
                self.drag_leave(list);
                None
            },
            Msg::Drop(list, hit, uris) => {
                self.dropped(list, hit, uris);
                None
            },
            Msg::DragEnd => {
                self.drag_end();
                None
            },
            Msg::PaletteTab(category) => {
                self.palette_tab(category);
                None
            },
            Msg::PalettePress(index) => {
                self.palette_press(index);
                None
            },
            Msg::Editor(event) => self.editor_event(event),
            Msg::DialogSettled => {
                self.sync_focus();
                self.window.popover_closed(self.ui.root.is_active())
            },
            Msg::PaletteClose => {
                self.palette_close();
                None
            },
        };
        if let Some(command) = command {
            if debug_keys() {
                eprintln!("DEBUG command={command:?}");
            }
            self.apply(command);
        }
    }

    fn busy(&self) -> Busy {
        Busy {
            dragging: self.drag.is_some(),
            menu: self.ui.menu.is_visible(),
            waiting: self.nav.tree().is_waiting(),
            level: self.window.is_visible() && !self.cascade.is_empty(),
        }
    }

    /// Tells the desktop which mouse triggers are on.
    pub fn sync_mouse_triggers(&self) {
        let mouse = &self.config.mouse;
        self.desktop
            .set_mouse_triggers(mouse.desktop_double_click, mouse.left_right_click);
    }

    fn add_history(&mut self, text: String) {
        if text.trim().is_empty() || self.history.items.first().is_some_and(|i| i.text == text) {
            return;
        }
        // A row chosen meanwhile stays the chosen one.
        let chosen = self.clipboard_row_chosen();
        self.history.add(text);
        self.save_history();
        self.refresh(Tab::Clipboard);
        if let Some(row) = chosen.and_then(|id| self.row_of(Tab::Clipboard, &id)) {
            self.nav.set_selected(Tab::Clipboard, row);
            self.sync_focus();
        }
    }

    /// Id of the selected history item, unless it is just the first one.
    fn clipboard_row_chosen(&self) -> Option<String> {
        let row = self.nav.selected();
        let shown = self.nav.tab() == Tab::Clipboard && self.window.is_visible();
        (shown && row > 0).then(|| self.row_id(Tab::Clipboard, row))?
    }

    /// Saves the history; `false`, and says so, if that failed.
    pub fn save_history(&mut self) -> bool {
        let saved = self.history.save(&ClipboardStore::get_storage_path());
        if let Err(e) = &saved {
            self.not_saved("clipboard.json", e);
        }
        saved.is_ok()
    }

    /// Reads the clipboard when the desktop does not report copies.
    fn read_clipboard(&self) {
        let clipboard = self.ui.root.clipboard();
        if clipboard.formats().contain_mime_type(crate::desktop::SECRET_HINT) {
            return;
        }
        let tx = self.tx.clone();
        glib::spawn_future_local(async move {
            if let Ok(Some(text)) = clipboard.read_text_future().await {
                send(&tx, Msg::ClipboardRead(text.to_string()));
            }
        });
    }
}
