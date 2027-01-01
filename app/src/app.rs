//! Main popup window controller
//!
//! Widgets send [`Msg`] values over a channel; one local task owns the model
//! and handles them in order, so no `RefCell` is needed and signal handlers
//! never re-enter the model. Keyboard focus is decided by [`Nav`]; after
//! every message the GTK focus is moved to match it.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::clipboard::{ClipboardItem, ClipboardStore};
use crate::config::{AppConfig, ThemeConfig};
use crate::desktop::{self, Desktop, DesktopEvent};
use crate::editor::{self, EditorEvent, EditorUi, Saved};
use crate::launcher::apps::{AppMeta, Category};
use crate::launcher::edit::{self, Anchor, Place};
use crate::launcher::entry::{self, Entry, Opener, Sources};
use crate::launcher::external::{self, Local};
use crate::launcher::palette::{
    self as catalog, PaletteCategory, PaletteItem, Places, SettingsPanel,
};
use crate::launcher::places::{self, DirItem, UserDir};
use crate::launcher::power::PowerAction;
use crate::launcher::recent_files;
use crate::launcher::{get_launcher_config_path, LauncherFile, LauncherNode, NodeKind};
use crate::settings;
use crate::snippets::{SnippetItem, SnippetsStore};
use crate::state::appearance::{self, ColorScheme};
use crate::state::drop::{self, Hit, Spot};
use crate::state::editor::{EditTarget, NewNode};
use crate::state::launcher::{match_command, rank, SearchText};
use crate::state::list::{self, Key, Tab};
use crate::state::menu::{launcher_menu, row_menu, MenuItem, Sections};
use crate::state::nav::{Effect, Focus, Nav};
use crate::state::palette::PaletteEffect;
use crate::state::scrollbar::Scrollbar;
use crate::state::settings::SettingsPage;
use crate::state::size::Size;
use crate::state::tree::{Row, TreeAction, HOVER_DELAY};
use crate::state::window::{WindowCommand, WindowState};
use crate::ui;

/// Popup widths up to which the key hints leave something out, for text at 100%.
const NARROW: f64 = 300.0;
const NARROWEST: f64 = 240.0;

/// Title the GNOME extension uses to find the main window.
pub const MAIN_WINDOW_TITLE: &str = "uti";
/// How long after a menu closed focus is back in the window (ADR-036).
const MENU_SETTLE: std::time::Duration = std::time::Duration::from_millis(150);
/// How long the focus may take to come back once a file chooser closed.
const DIALOG_SETTLE: std::time::Duration = std::time::Duration::from_millis(1500);
/// Writes the config at most this often while the window is resized.
const RESIZE_SAVE_DELAY: std::time::Duration = std::time::Duration::from_millis(400);
/// Frosted glass, on top of style.css.
const GLASS: &str = include_str!("../data/glass.css");
const RELEASES_URL: &str = "https://github.com/noppomario/uti/releases";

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
    OpenMenu(usize, usize, Option<ui::MenuAnchor>),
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

/// A row an open Launcher level belongs to, found again after re-rendering.
enum OpenStep {
    Node(String),
    Index(usize),
}

/// A list rows are dragged within.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropList {
    /// Launcher level `depth` (0: the tab's list).
    Launcher(usize),
    Snippets,
    /// The item palette (a drag source only).
    Palette,
}

/// What a row drag carries.
enum Payload {
    Launcher(entry::Drag),
    /// A snippet, by id.
    Snippet(String),
    /// Files or links from another app: the nodes for them, known once
    /// dropped.
    External(Vec<NodeKind>),
}

/// A row drag in progress.
struct DragState {
    payload: Payload,
    /// List and visible row it started from.
    from: (DropList, usize),
    /// Where it was dropped, applied at the drag's end.
    dropped: Option<DropPlace>,
    /// Last row hovered, for spring-loading: (depth, index, opens).
    hovered: Option<(usize, usize, bool)>,
    /// A drag from another app reports no end: its last leave, ended
    /// unless motion follows.
    left: Option<u64>,
}

/// Where a drop puts the dragged item.
#[derive(Debug, Clone)]
enum DropPlace {
    Launcher(Place),
    /// Before this snippet (`None`: at the end).
    Snippet(Option<String>),
}

/// What shows the drop position in a list.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Indicator {
    /// The insertion line at this height (list coordinates).
    Line(f64),
    /// The folder row (or empty-level row) dropped into.
    Into(usize),
}

/// The open item palette (ADR-040).
struct OpenPalette {
    ui: ui::PaletteUi,
    /// Items of each category shown ([`PaletteCategory::shown`]).
    items: Vec<Vec<PaletteItem>>,
    /// Where Enter adds items.
    anchor: Anchor,
    /// The popup was pinned for the palette: unpin when it closes.
    restore_pin: bool,
    /// Category whose rows the list shows.
    shown: Option<usize>,
}

/// The open item editor (ADR-043).
struct OpenEditor {
    ui: EditorUi,
    target: EditTarget,
    /// [`EditTarget::debug_name`].
    name: String,
}

/// What can be undone: something deleted with where it was, or the id of a
/// snippet added from the history.
enum Change {
    Copy(usize, ClipboardItem),
    Snippet(usize, SnippetItem),
    Node(Place, LauncherNode),
    Added(String),
}

/// An open Launcher level below the tab's list.
struct CascadeLevel {
    popover: gtk::Popover,
    list: gtk::ListBox,
    entries: Vec<Entry>,
}

type Sender = async_channel::Sender<Msg>;

fn send(tx: &Sender, msg: Msg) {
    // Unbounded: only fails once the model task has ended (app quitting).
    let _ = tx.try_send(msg);
}

/// Search query and visible rows of one tab.
#[derive(Default)]
struct TabData {
    query: String,
    /// Indices into the backing store for the visible rows.
    visible: Vec<usize>,
}

/// Widgets the model updates directly.
struct Ui {
    root: adw::ApplicationWindow,
    stack: gtk::Stack,
    tab_group: adw::ToggleGroup,
    search: gtk::SearchEntry,
    search_bar: gtk::SearchBar,
    toolbar: adw::ToolbarView,
    lists: HashMap<Tab, gtk::ListBox>,
    pin: gtk::ToggleButton,
    hints: ui::KeyHints,
    /// Row context menu, parented to `stack`.
    menu: gtk::PopoverMenu,
    /// Whether the drop position under the pointer takes the dragged row
    /// (read by drop targets, which must answer at once).
    drop_ok: Rc<Cell<bool>>,
}

/// Main window model.
struct App {
    tx: Sender,
    ui: Ui,
    window: WindowState,
    nav: Nav,
    desktop: Box<dyn Desktop>,
    tabs: HashMap<Tab, TabData>,
    history: ClipboardStore,
    /// What can be put back while `undo_toast` offers it, the first first.
    changes: Vec<Change>,
    undo_toast: Option<adw::Toast>,
    /// Number of the last offer to undo.
    undo_offer: u64,
    /// Text last read on focus ([`App::read_clipboard`]).
    clipboard_read: Option<String>,
    snippets: SnippetsStore,
    /// The history item or snippet that the menu is of: its row moves when
    /// something is copied meanwhile.
    menu_id: Option<String>,
    /// The dialog that asks before a folder is deleted, while it is open.
    question: glib::WeakRef<adw::AlertDialog>,
    /// Window height already trimmed to whole rows.
    rows_fitted: Rc<Cell<bool>>,
    /// Window size last set by the app; any other was set by the user.
    applied_size: Rc<Cell<(i32, i32)>>,
    /// Size it had when it was pinned: less than asked for on a small screen.
    pinned_size: (i32, i32),
    launcher: LauncherFile,
    /// Installed apps shown in launcher search, loaded once and refreshed
    /// by `AppInfoMonitor` (no rescans per keystroke).
    apps: Vec<gio::AppInfo>,
    /// Command line of each app (field codes removed), for command icons.
    app_argv: Vec<Vec<String>>,
    /// What the launcher tree needs of each app in `apps`.
    app_meta: Vec<AppMeta>,
    /// Application names with recent files, read when Launcher rows are
    /// built.
    recent_apps: HashSet<String>,
    /// Home, user directories and bookmarks, read at start.
    places: Places,
    home: PathBuf,
    /// Rows of the Launcher tab's list.
    launcher_rows: Vec<Entry>,
    /// Open Launcher levels, mirroring `nav.tree()` depths 1..
    cascade: Vec<CascadeLevel>,
    config: AppConfig,
    settings: Option<settings::SettingsUi>,
    /// The stylesheet of the glass, while the popup is see-through.
    glass: Option<gtk::CssProvider>,
    drag: Option<DragState>,
    palette: Option<OpenPalette>,
    /// The item editor beside the popup, when open.
    editor: Option<OpenEditor>,
    /// Category the palette opens on (the last one shown).
    palette_category: usize,
    /// Next token of a drag from another app leaving a list.
    drag_token: u64,
    /// How many drags of uti's rows have begun.
    drags: Rc<Cell<u32>>,
    /// Open the palette once the popup is shown (from Settings).
    palette_pending: bool,
    /// When the window was hidden last.
    #[cfg(windows)]
    hidden_at: Option<Instant>,
    /// Levels closed during a drag, unparented once it ends (the dragged
    /// row may be in one).
    parked: Vec<gtk::Popover>,
}

/// Installed apps that should appear in launchers.
fn load_apps(tx: &Sender) -> Vec<gio::AppInfo> {
    let tx = tx.clone();
    let apps = crate::sys::apps::load(move || send(&tx, Msg::IconsLoaded));
    if debug_keys() {
        eprintln!("DEBUG apps={}", apps.len());
    }
    apps
}

/// Has `popover` open beside `row` of `list`; `false` before the row has a place.
fn point_to_row(popover: &gtk::Popover, list: &gtk::ListBox, row: &gtk::ListBoxRow) -> bool {
    let Some(b) = row.compute_bounds(list).filter(|b| b.height() > 0.0) else {
        return false;
    };
    let (y, height) = (b.y() as i32, b.height() as i32);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(0, y, list.width(), height)));
    true
}

/// Whether the rows of `list` have their places, which new ones get with the next frame.
fn has_places(list: &gtk::ListBox) -> bool {
    list.row_at_index(0).is_none_or(|row| row.height() > 0)
}

/// Each app's command line without `%` field codes.
fn app_argv(apps: &[gio::AppInfo]) -> Vec<Vec<String>> {
    apps.iter()
        .map(|a| {
            a.commandline()
                .and_then(|c| glib::shell_parse_argv(c).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.starts_with('%'))
                .collect()
        })
        .collect()
}

/// Launcher metadata of each app; `argv` from [`app_argv`].
fn app_meta(apps: &[gio::AppInfo], argv: &[Vec<String>]) -> Vec<AppMeta> {
    apps.iter()
        .zip(argv)
        .map(|(a, argv)| AppMeta {
            id: crate::sys::apps::id(a),
            name: a.name().to_string(),
            description: a.description().map(|d| d.to_string()).unwrap_or_default(),
            exec: argv.first().cloned(),
            categories: crate::sys::apps::categories(a),
        })
        .collect()
}

/// GNOME Settings panels for the palette (hidden desktop files).
fn load_panels() -> Vec<SettingsPanel> {
    let all = gio::AppInfo::all();
    all.iter()
        .zip(app_argv(&all))
        .filter_map(|(a, argv)| {
            let icon = a.icon().and_then(|i| IconExt::to_string(&i));
            SettingsPanel::from_desktop(&a.id()?, &a.name(), icon.as_deref(), &argv)
        })
        .collect()
}

/// Home, XDG user directories and GTK bookmarks.
fn load_places() -> Places {
    use glib::UserDirectory as U;
    let home = glib::home_dir().to_string_lossy().into_owned();
    let dirs: Vec<(UserDir, Option<String>)> = [
        (UserDir::Desktop, U::Desktop),
        (UserDir::Documents, U::Documents),
        (UserDir::Downloads, U::Downloads),
        (UserDir::Music, U::Music),
        (UserDir::Pictures, U::Pictures),
        (UserDir::Videos, U::Videos),
        (UserDir::Public, U::PublicShare),
        (UserDir::Templates, U::Templates),
    ]
    .into_iter()
    .map(|(d, u)| (d, glib::user_special_dir(u).map(|p| p.to_string_lossy().into_owned())))
    .collect();
    let bookmarks = std::fs::read_to_string(glib::user_config_dir().join("gtk-3.0/bookmarks"))
        .map(|t| places::bookmarks(&t))
        .unwrap_or_default();
    Places {
        user: places::user_dirs(&dirs, &home),
        home,
        bookmarks,
    }
}

/// A file by path or URI.
fn gfile(path: &str) -> gio::File {
    if places::is_uri(path) {
        gio::File::for_uri(path)
    } else {
        gio::File::for_path(path)
    }
}

/// The entries of folder `dir` (path or URI); empty when unreadable.
fn read_dir(dir: &str) -> Vec<DirItem> {
    let file = gfile(dir);
    let attrs = "standard::name,standard::display-name,standard::type";
    let Ok(children) =
        file.enumerate_children(attrs, gio::FileQueryInfoFlags::NONE, None::<&gio::Cancellable>)
    else {
        return Vec::new();
    };
    children
        .filter_map(Result::ok)
        .map(|info| {
            let child = file.child(info.name());
            DirItem {
                name: info.display_name().to_string(),
                path: child
                    .path()
                    .map_or_else(|| child.uri().to_string(), |p| p.to_string_lossy().into_owned()),
                dir: info.file_type() == gio::FileType::Directory,
            }
        })
        .collect()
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
        changes: Vec::new(),
        undo_toast: None,
        undo_offer: 0,
        clipboard_read: None,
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
        drag_token: 0,
        drags: Rc::default(),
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
            Msg::FocusChanged(false) => {
                // Pinned: a click on another window closes the open levels
                // (not a menu or dialog opened over them: ADR-036).
                // Not while dragging either (the drag takes focus).
                if self.ui.pin.is_active() && self.nav.focus() != Focus::Menu && self.drag.is_none()
                {
                    self.close_cascade();
                }
                self.window.focus_lost()
            },
            Msg::ShellPressed => self.window.shell_pressed(Instant::now()),
            Msg::DoubleClicked => self.window.double_clicked(),
            Msg::PointerOnDesktop(on) => self.window.pointer_on_desktop(on, Instant::now()),
            Msg::LeftRightClicked => self.window.left_right_clicked(Instant::now()),
            Msg::ServicesAppeared => {
                self.sync_mouse_triggers();
                // Lost with the extension, which GNOME turns off while the
                // screen is locked.
                if self.ui.pin.is_active() {
                    self.desktop.set_above(self.ui.root.upcast_ref(), true);
                }
                None
            },
            Msg::FocusChanged(true) => {
                if !self.desktop.watches_clipboard() {
                    self.read_clipboard();
                }
                None
            },
            Msg::SetPinned(pinned) => {
                if !pinned {
                    if let Some(p) = &mut self.palette {
                        p.restore_pin = false;
                    }
                    self.nav.close_palette();
                    self.sync_palette();
                }
                self.save_window_size();
                let root = &self.ui.root;
                if pinned {
                    self.pinned_size = (root.width(), root.height());
                } else if root.default_size() != self.applied_size.get() {
                    // As before: it fits where it is shown next.
                    let (width, height) = self.applied_size.get();
                    crate::desktop::set_size(root.upcast_ref(), width, height);
                }
                root.set_resizable(pinned);
                self.window.set_pinned(pinned)
            },
            // New rows would end a drag, a menu or a hover that opens a folder,
            // and an open level would be another window: a click on it would go
            // to what is behind. Until then the rows are of the old apps. A
            // recent file that was removed has to go from its open level.
            Msg::AppsChanged | Msg::IconsLoaded | Msg::LauncherRefresh
                if self.drag.is_some()
                    || self.ui.menu.is_visible()
                    || self.nav.tree().is_waiting()
                    || (self.window.is_visible()
                        && !self.cascade.is_empty()
                        && !matches!(msg, Msg::LauncherRefresh)) =>
            {
                let t = self.tx.clone();
                glib::timeout_add_local_once(Duration::from_millis(200), move || send(&t, msg));
                None
            },
            // The popup is hidden by then: shown again, to say so.
            Msg::PowerFailed(action) => {
                if let Some(command) = self.window.show(Instant::now()) {
                    self.apply(command);
                }
                // Not in Settings, which may be open behind.
                ui::tell_failed(&self.ui.root, "main.failed.power", action.label());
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
                self.sync_glass();
                self.desktop.present(self.ui.root.upcast_ref());
                self.sync_focus();
                if !self.rows_fitted.get() && !self.config.theme.resized() {
                    let fitted = self.rows_fitted.clone();
                    let (root, lists, tab) =
                        (self.ui.root.clone(), self.ui.lists.clone(), self.nav.tab());
                    // After the first layout, so rows have their real size.
                    let applied = self.applied_size.clone();
                    // One left over from a show that ended early may come later.
                    let fit = move |root: &adw::ApplicationWindow| {
                        if fitted.get() {
                            return;
                        }
                        if let Some(height) = fit_to_rows(root, &lists, tab) {
                            fitted.set(true);
                            // Not the width it has: that can be the one before.
                            let size = (applied.get().0, height);
                            applied.set(size);
                            crate::desktop::set_size(root.upcast_ref(), size.0, size.1);
                        }
                    };
                    glib::idle_add_local_once(move || {
                        if root.height() > 0 {
                            return fit(&root);
                        }
                        // Hidden again: the next show does it.
                        if !root.is_visible() {
                            return;
                        }
                        // Shown, but the compositor has not told its size yet.
                        root.add_tick_callback(move |root, _| {
                            if root.height() == 0 {
                                return glib::ControlFlow::Continue;
                            }
                            fit(root);
                            glib::ControlFlow::Break
                        });
                    });
                }
                debug_snapshot(&self.ui.root, &[]);
                // A popover of a window the compositor has not mapped yet
                // closes at once.
                let t = self.tx.clone();
                match self.ui.root.surface() {
                    Some(surface) if self.palette_pending && !surface.is_mapped() => {
                        let handler = Rc::new(Cell::new(None::<glib::SignalHandlerId>));
                        let h = handler.clone();
                        handler.set(Some(surface.connect_mapped_notify(move |s| {
                            if let Some(id) = h.take() {
                                s.disconnect(id);
                                send(&t, Msg::PresentPalette);
                            }
                        })));
                    },
                    _ => send(&t, Msg::PresentPalette),
                }
                None
            },
            Msg::PresentPalette => {
                if std::mem::take(&mut self.palette_pending) {
                    let effect = self.nav.select_tab(Tab::Launcher);
                    self.navigate(effect);
                    self.open_palette(Anchor::End(None));
                }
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
            Msg::OpenShortcuts => {
                let page = self.settings.as_ref().map(settings::SettingsUi::page);
                self.open_settings(page.unwrap_or_default());
                if let Some(ui) = &self.settings {
                    ui.show_shortcuts(&self.config.language);
                }
                self.hide_for_settings()
            },
            Msg::Setting(event) => {
                self.apply_setting(event);
                None
            },
            Msg::RepopulateSettings => {
                self.repopulate_settings();
                None
            },
            Msg::DebugSnapshot => {
                let mut popovers: Vec<gtk::Popover> =
                    self.cascade.iter().map(|l| l.popover.clone()).collect();
                if self.ui.menu.is_visible() {
                    popovers.push(self.ui.menu.clone().upcast());
                }
                popovers.extend(self.palette.as_ref().map(|p| p.ui.popover.clone()));
                popovers.extend(self.editor.as_ref().map(|e| e.ui.popover.clone()));
                debug_snapshot(&self.ui.root, &popovers);
                None
            },
            Msg::DebugSnapshotSettings => {
                if let Some(ui) = &self.settings {
                    debug_snapshot(&ui.window, &[]);
                }
                None
            },
            Msg::DebugSetting(change) => {
                if change == "close" {
                    if let Some(ui) = &self.settings {
                        ui.window.close();
                    }
                    return;
                }
                let (title, value) = change.split_once('=').unwrap_or((&change, ""));
                let undo = || ui::undo_button(&self.ui.root).is_some_and(|b| b.grab_focus());
                let done = title == "focus-undo" && undo();
                let done = done
                    || self.settings.as_ref().is_some_and(|ui| {
                        if title == "focus" {
                            return ui.debug_focus(value);
                        }
                        if title != "page" {
                            return ui.debug_set(title, value);
                        }
                        SettingsPage::from_id(value).map(|page| ui.open(page)).is_some()
                    });
                eprintln!("DEBUG setting {change}: {done}");
                None
            },
            Msg::DebugState(path) => {
                // Written whole, then renamed: readers poll for the file.
                let tmp = format!("{path}.tmp");
                let written = std::fs::write(&tmp, self.debug_state().to_string())
                    .and_then(|()| std::fs::rename(&tmp, &path));
                if let Err(e) = written {
                    eprintln!("Debug state failed: {e}");
                }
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
            Msg::Key(key) => {
                self.search_now();
                let effect = self.nav.on_key(key);
                let command = self.navigate(effect);
                if debug_keys() {
                    let focused = gtk::prelude::GtkWindowExt::focus(&self.ui.root)
                        .map(|w| w.type_().name().to_string());
                    eprintln!(
                        "DEBUG key={key:?} tab={:?} nav_focus={:?} gtk_focus={focused:?} pinned={}",
                        self.nav.tab(),
                        self.nav.focus(),
                        self.ui.pin.is_active()
                    );
                }
                command
            },
            Msg::FocusMoved(focus) => {
                self.nav.focus_moved(focus);
                self.sync_search_bar();
                // To a row that was made anew behind the question.
                if let Some(question) = self.question.upgrade() {
                    ui::keep_focus(&question, crate::i18n::t("launcher.editor.cancel"));
                }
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
                self.nav.menu_closed();
                self.sync_focus();
                // Focus comes back to the window only after the popup is gone.
                let t = self.tx.clone();
                glib::timeout_add_local_once(MENU_SETTLE, move || send(&t, Msg::MenuSettled));
                None
            },
            // Another one is open by now, counted for itself.
            Msg::MenuSettled if self.ui.menu.is_visible() => self.window.popover_closed(true),
            Msg::MenuSettled => {
                // Closing the menu can leave GTK focus on its hidden items,
                // whose keys never reach the window's handler.
                self.sync_focus();
                self.window.popover_closed(self.ui.root.is_active())
            },
            Msg::RowAction(item, depth, i) => {
                self.row_action(item, depth, i);
                None
            },
            Msg::DeleteConfirmed(id) => {
                if let Some(id) = id {
                    self.delete_node(&id);
                }
                self.nav.menu_closed();
                self.sync_focus();
                let t = self.tx.clone();
                glib::timeout_add_local_once(MENU_SETTLE, move || send(&t, Msg::MenuSettled));
                None
            },
            Msg::Undo => {
                self.undo();
                None
            },
            Msg::UndoGone(offer) => {
                if offer == self.undo_offer {
                    self.changes.clear();
                }
                None
            },
            Msg::ClipboardText(text) => {
                self.add_history(text);
                None
            },
            Msg::ClipboardRead(text) => {
                // Read again without a copy in between: maybe deleted since.
                if self.clipboard_read.as_ref() != Some(&text) {
                    self.clipboard_read = Some(text.clone());
                    self.add_history(text);
                }
                None
            },
            Msg::AppsChanged => {
                self.apps = load_apps(&self.tx);
                self.app_argv = app_argv(&self.apps);
                self.app_meta = app_meta(&self.apps, &self.app_argv);
                self.rerender_launcher(None);
                None
            },
            Msg::IconsLoaded => {
                self.rerender_launcher(None);
                None
            },
            Msg::TreeClick(depth, index) => {
                if depth == 0 {
                    self.nav.focus_moved(Focus::List);
                }
                self.nav.list_clicked();
                let action = self.nav.tree_mut().click(depth, index);
                self.tree_action(action)
            },
            // Windows tells of the pointer during a drag too: `drag_motion`
            // says what opens and closes then.
            Msg::TreeHover(..) | Msg::TreeLeave(_) if self.drag.is_some() => None,
            Msg::TreeHover(depth, index) => {
                let Some(tree) = self.nav.pointer_tree() else {
                    return;
                };
                if let Some(token) = tree.hover(depth, index) {
                    let t = self.tx.clone();
                    glib::timeout_add_local_once(HOVER_DELAY, move || {
                        send(&t, Msg::TreeHoverElapsed(token))
                    });
                }
                self.sync_tree();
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
                if external && self.drag.is_none() && self.ui.pin.is_active() {
                    self.drag = Some(DragState {
                        payload: Payload::External(Vec::new()),
                        from: (list, usize::MAX),
                        dropped: None,
                        hovered: None,
                        left: None,
                    });
                    self.nav.tree_mut().cancel_pending();
                }
                if let Some(drag) = &mut self.drag {
                    drag.left = None;
                }
                self.drag_motion(list, hit);
                None
            },
            Msg::ExternalLeft(token) => {
                if self.drag.as_ref().is_some_and(|d| {
                    matches!(d.payload, Payload::External(_)) && d.left == Some(token)
                }) {
                    self.drag_end();
                }
                None
            },
            Msg::DragLeave(list) => {
                if let Some(drag) = self
                    .drag
                    .as_mut()
                    .filter(|d| matches!(d.payload, Payload::External(_)) && d.dropped.is_none())
                {
                    let token = self.drag_token;
                    self.drag_token += 1;
                    drag.left = Some(token);
                    let t = self.tx.clone();
                    glib::timeout_add_local_once(
                        std::time::Duration::from_millis(300),
                        move || send(&t, Msg::ExternalLeft(token)),
                    );
                }
                if self.drop_shown().is_some_and(|(l, _)| l == list) {
                    self.show_drop(None);
                }
                if let (DropList::Launcher(d), Some(tree)) = (list, self.nav.pointer_tree()) {
                    tree.leave(d);
                }
                None
            },
            Msg::Drop(list, hit, uris) => {
                let at = self.drop_at(list, hit).map(|(place, _)| place);
                let kinds = uris.map(|uris| self.dropped_nodes(&uris));
                if let Some(drag) = &mut self.drag {
                    drag.dropped = at;
                    if let (Payload::External(nodes), Some(kinds)) = (&mut drag.payload, kinds) {
                        *nodes = kinds;
                        // No drag end comes from another app: apply it once
                        // the drop has returned.
                        let t = self.tx.clone();
                        glib::idle_add_local_once(move || send(&t, Msg::DragEnd));
                    }
                }
                self.show_drop(None);
                // In case the source row is gone and never reports the end.
                // Another drag may have begun by then.
                let (t, drag, drags) = (self.tx.clone(), self.drags.get(), self.drags.clone());
                glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                    if drags.get() == drag {
                        send(&t, Msg::DragEnd);
                    }
                });
                None
            },
            Msg::DragEnd => {
                self.drag_end();
                None
            },
            Msg::PaletteTab(category) => {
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
                None
            },
            Msg::PalettePress(index) => {
                if let Some(p) = self.nav.palette_mut() {
                    p.select(index);
                }
                self.nav.focus_palette();
                self.sync_palette();
                self.sync_tree();
                self.sync_focus();
                None
            },
            Msg::Editor(event) => self.editor_event(event),
            Msg::DialogSettled => {
                self.sync_focus();
                self.window.popover_closed(self.ui.root.is_active())
            },
            Msg::PaletteClose => {
                self.nav.close_palette();
                self.sync_palette();
                self.sync_tree();
                self.sync_focus();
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

    /// Filters the current tab by `query`.
    fn search_for(&mut self, query: String) {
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
    fn search_now(&mut self) {
        self.search_for(self.ui.search.text().to_string());
    }

    /// Applies a navigation effect, then moves GTK focus to [`Nav::focus`].
    fn navigate(&mut self, effect: Option<Effect>) -> Option<WindowCommand> {
        let command = match effect {
            Some(Effect::ShowTab(tab)) => {
                // The editor belongs to the tab it was opened on.
                self.close_editor();
                self.show_tab(tab);
                None
            },
            Some(Effect::Activate(i)) => self.activate(i),
            Some(Effect::AddSnippet(i)) => {
                self.add_snippet(i);
                None
            },
            Some(Effect::OpenMenu(i)) => {
                self.open_menu(0, i, None);
                None
            },
            Some(Effect::Delete(i)) => {
                self.delete_row(i);
                None
            },
            Some(Effect::Edit(i)) => {
                self.edit_snippet(i);
                None
            },
            Some(Effect::TreeMenu { depth, index }) => {
                self.open_menu(depth, index, None);
                None
            },
            Some(Effect::TreeEdit { depth, index }) => {
                self.launcher_key(&[MenuItem::Edit], depth, index);
                None
            },
            Some(Effect::TreeDelete { depth, index }) => {
                self.launcher_key(&[MenuItem::Delete, MenuItem::RemoveFromHistory], depth, index);
                None
            },
            Some(Effect::ClearQuery) => {
                self.ui.search.set_text("");
                None
            },
            Some(Effect::TogglePin) => self.window.set_pinned(!self.ui.pin.is_active()),
            Some(Effect::TreeOpen {
                depth,
                index,
                enter,
            }) => {
                self.open_level(depth, index, enter);
                None
            },
            Some(Effect::TreeActivate { depth, index }) => self.activate_entry(depth, index),
            Some(Effect::Palette(effect)) => {
                match effect {
                    PaletteEffect::ShowCategory(c) => self.palette_category = c,
                    PaletteEffect::Add(i) => self.palette_add(i),
                    PaletteEffect::Close => self.nav.close_palette(),
                    PaletteEffect::Select(_) => {},
                }
                None
            },
            // Selections are applied by sync_tree / sync_focus.
            Some(Effect::SelectRow(_) | Effect::TreeChanged) | None => None,
        };
        self.sync_palette();
        self.sync_tree();
        self.sync_focus();
        command
    }

    /// Applies a tree action from pointer input, then mirrors the tree.
    fn tree_action(&mut self, action: Option<TreeAction>) -> Option<WindowCommand> {
        let command = match action {
            Some(TreeAction::Open {
                depth,
                index,
                enter,
            }) => {
                self.open_level(depth, index, enter);
                None
            },
            Some(TreeAction::Activate { depth, index }) => self.activate_entry(depth, index),
            // Keys only; pointer input does not produce these.
            Some(TreeAction::Menu { .. } | TreeAction::Edit { .. } | TreeAction::Delete { .. }) => {
                None
            },
            Some(TreeAction::Unhandled) | None => None,
        };
        self.sync_tree();
        command
    }

    /// Rows of Launcher level `depth` (0: the tab's list).
    fn level_entries(&self, depth: usize) -> Option<&[Entry]> {
        match depth {
            0 => Some(&self.launcher_rows),
            d => self.cascade.get(d - 1).map(|l| l.entries.as_slice()),
        }
    }

    fn level_list(&self, depth: usize) -> Option<&gtk::ListBox> {
        match depth {
            0 => self.ui.lists.get(&Tab::Launcher),
            d => self.cascade.get(d - 1).map(|l| &l.list),
        }
    }

    /// Opens the children of row `index` at `depth` beside it.
    fn open_level(&mut self, depth: usize, index: usize, enter: bool) {
        let Some(entry) = self.level_entries(depth).and_then(|e| e.get(index)).cloned() else {
            return;
        };
        let Some(parent) = self.level_list(depth).cloned() else {
            return;
        };
        let Some(row) = parent.row_at_index(index as i32) else {
            return;
        };
        self.truncate_cascade(depth);
        self.read_recent_apps();
        // For the next time, if the popup is pinned.
        self.look_for_gone_files();
        let entries = self.sources().children(&entry);
        let empty = if self.sources().menu_children(&entry).is_some() {
            crate::i18n::t("main.rows.empty")
        } else {
            crate::i18n::t("main.rows.noRecent")
        };
        let (popover, list) = ui::cascade_popover(&parent);
        self.fill_level(&list, depth + 1, &entries, false);
        if entries.is_empty() {
            list.append(&ui::empty_row(empty));
        }
        self.style_scrolled(&list);
        let t = self.tx.clone();
        let d = depth + 1;
        list.connect_row_activated(move |_, r| send(&t, Msg::TreeClick(d, r.index() as usize)));
        track_pointer(&list, d, &self.tx);
        drop_target(&list, DropList::Launcher(d), &self.tx, &self.ui.drop_ok);
        open_menu_on_press(&list, d, &self.tx);
        if point_to_row(&popover, &parent, &row) {
            crate::desktop::open_level(&popover);
        } else {
            // A list that was just filled again has no places for its rows yet.
            // Opened before, the level would move under a resting pointer, and a
            // click would go to the row that was there first.
            let (popover, row) = (popover.downgrade(), row.downgrade());
            parent.add_tick_callback(move |parent, _| match (popover.upgrade(), row.upgrade()) {
                (Some(popover), Some(row))
                    if row.parent().is_some() && popover.parent().is_some() =>
                {
                    if !point_to_row(&popover, parent, &row) {
                        return glib::ControlFlow::Continue;
                    }
                    crate::desktop::open_level(&popover);
                    glib::ControlFlow::Break
                },
                _ => glib::ControlFlow::Break,
            });
        }
        let rows = entries.iter().map(|e| self.sources().row(e)).collect();
        self.nav.tree_mut().push(depth, index, rows, enter);
        self.cascade.push(CascadeLevel {
            popover,
            list,
            entries,
        });
    }

    /// Closes the popovers of levels deeper than `depth`.
    fn truncate_cascade(&mut self, depth: usize) {
        while self.cascade.len() > depth {
            if let Some(level) = self.cascade.pop() {
                level.popover.popdown();
                if self.drag.is_some() {
                    self.parked.push(level.popover);
                } else {
                    level.popover.unparent();
                }
            }
        }
    }

    fn close_cascade(&mut self) {
        self.nav.tree_mut().close_all();
        self.sync_tree();
    }

    /// Mirrors the Launcher tree: open popovers, selections, open path.
    fn sync_tree(&mut self) {
        let tree = self.nav.tree();
        let depth = tree.depth();
        let active = tree.active();
        let selected: Vec<Option<usize>> = (0..=depth).map(|d| tree.selected(d)).collect();
        let owners: Vec<Option<usize>> = (1..=depth + 1).map(|d| tree.owner(d)).collect();
        self.truncate_cascade(depth);
        for d in 0..=depth {
            let Some(list) = self.level_list(d) else {
                continue;
            };
            if d == active && self.nav.focus() != Focus::Palette {
                list.remove_css_class("uti-tree-inactive");
            } else {
                list.add_css_class("uti-tree-inactive");
            }
            match selected[d].and_then(|i| list.row_at_index(i as i32)) {
                Some(row) => list.select_row(Some(&row)),
                None => list.unselect_all(),
            }
            let mut i = 0;
            while let Some(row) = list.row_at_index(i) {
                if owners[d] == Some(i as usize) {
                    row.add_css_class("uti-path");
                } else {
                    row.remove_css_class("uti-path");
                }
                i += 1;
            }
        }
    }

    /// Puts GTK focus where [`Nav`] says it is.
    fn sync_focus(&self) {
        // The editor's fields keep the focus while it is open.
        if self.editor.is_some() {
            return;
        }
        // Focus is moved by our own key handling, and GTK only draws focus
        // rings after its own keyboard navigation; keep them on (the popup
        // is keyboard-driven).
        self.ui.root.set_focus_visible(true);
        // Before focusing: a hidden search entry cannot take focus.
        self.sync_search_bar();
        match self.nav.focus() {
            // The popover holds focus while it is open.
            Focus::Menu => {},
            // The palette never takes GTK focus: it stays on the Launcher
            // list, where the window's key handler sees the keys (not in a
            // closed menu, whose keys never reach the window).
            Focus::Palette => {
                let Some(list) = self.ui.lists.get(&Tab::Launcher) else {
                    return;
                };
                let in_list = gtk::prelude::GtkWindowExt::focus(&self.ui.root)
                    .is_some_and(|w| w.is_ancestor(list));
                if !in_list {
                    match list.selected_row() {
                        Some(row) => row.grab_focus(),
                        None => list.grab_focus(),
                    };
                }
            },
            Focus::Search => {
                self.ui.search.grab_focus();
            },
            Focus::Pin => {
                self.ui.pin.grab_focus();
            },
            Focus::List => {
                let Some(listbox) = self.ui.lists.get(&self.nav.tab()) else {
                    return;
                };
                match listbox.row_at_index(self.nav.selected() as i32) {
                    Some(row) => {
                        listbox.select_row(Some(&row));
                        row.grab_focus();
                    },
                    // Empty list: focus the list itself. Keys still reach the
                    // window-level handler even if nothing takes focus.
                    None => {
                        if !listbox.grab_focus() {
                            gtk::prelude::GtkWindowExt::set_focus(
                                &self.ui.root,
                                None::<&gtk::Widget>,
                            );
                        }
                    },
                }
            },
        }
    }

    /// Tells the desktop which mouse triggers are on.
    fn sync_mouse_triggers(&self) {
        let mouse = &self.config.mouse;
        self.desktop
            .set_mouse_triggers(mouse.desktop_double_click, mouse.left_right_click);
    }

    fn position_and_present(&mut self) {
        let tx = self.tx.clone();
        self.desktop.position_at_pointer(Box::new(move || send(&tx, Msg::Present)));
    }

    /// Shows or hides the search bar for `theme.size`.
    fn sync_search_bar(&self) {
        // The entry tells of what is typed only after a moment.
        let has_query = !self.ui.search.text().is_empty()
            || self.tabs.get(&self.nav.tab()).is_some_and(|d| !d.query.is_empty());
        let show = self.size().show_search(self.nav.focus() == Focus::Search, has_query);
        if self.ui.search_bar.is_search_mode() != show {
            self.ui.search_bar.set_search_mode(show);
        }
    }

    fn size(&self) -> Size {
        Size::parse(&self.config.theme.size)
    }

    fn apply(&mut self, command: WindowCommand) {
        match command {
            WindowCommand::PositionAndPresent(tab) => {
                self.look_for_gone_files();
                self.clear_searches();
                let effect = self.nav.select_tab(tab);
                self.navigate(effect);
                self.position_and_present();
            },
            WindowCommand::QueryPointerOnDesktop => {
                let tx = self.tx.clone();
                self.desktop
                    .pointer_on_desktop(Box::new(move |on| send(&tx, Msg::PointerOnDesktop(on))));
            },
            WindowCommand::Hide => {
                self.ui.menu.popdown();
                // Its answer is no: shown again, the popup takes the keys.
                if let Some(question) = self.question.upgrade() {
                    question.force_close();
                }
                self.close_editor();
                self.nav.close_palette();
                self.palette_pending = false;
                self.sync_palette();
                self.close_cascade();
                self.ui.root.set_visible(false);
                self.desktop.hidden(self.ui.root.upcast_ref());
                #[cfg(windows)]
                self.hidden_at.replace(Instant::now());
            },
            WindowCommand::SetAbove(above) => {
                if self.ui.pin.is_active() != above {
                    self.ui.pin.set_active(above);
                }
                self.desktop.set_above(self.ui.root.upcast_ref(), above);
            },
        }
    }

    /// Every tab starts unfiltered when the window is shown.
    fn clear_searches(&mut self) {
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
    fn activate(&mut self, visible_index: usize) -> Option<WindowCommand> {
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
    fn source(&self, tab: Tab, visible_index: usize) -> Option<usize> {
        self.tabs.get(&tab)?.visible.get(visible_index).copied()
    }

    /// Id of the history item or snippet in visible row `visible_index`.
    fn row_id(&self, tab: Tab, visible_index: usize) -> Option<String> {
        let source = self.source(tab, visible_index)?;
        match tab {
            Tab::Clipboard => self.history.items.get(source).map(|i| i.id.clone()),
            Tab::Snippets => self.snippets.items.get(source).map(|i| i.id.clone()),
            Tab::Launcher => None,
        }
    }

    /// The visible row of history item or snippet `id`.
    fn row_of(&self, tab: Tab, id: &str) -> Option<usize> {
        let rows = self.tabs.get(&tab)?.visible.len();
        (0..rows).find(|&row| self.row_id(tab, row).as_deref() == Some(id))
    }

    /// Menu sections of row `index` of level `depth` of the current tab.
    fn menu_sections(&self, depth: usize, index: usize) -> Sections {
        let tab = self.nav.tab();
        if tab != Tab::Launcher {
            let len = self.tabs.get(&tab).map_or(0, |d| d.visible.len());
            return row_menu(tab, index, len, self.searching(tab));
        }
        let Some(level) = self.level_entries(depth) else {
            return Vec::new();
        };
        let row =
            self.sources()
                .menu_row(level, index, depth == 0 && self.searching(Tab::Launcher));
        launcher_menu(row, self.launcher.editable())
    }

    fn searching(&self, tab: Tab) -> bool {
        self.tabs.get(&tab).is_some_and(|d| !d.query.trim().is_empty())
    }

    /// Shows the context menu of row `index` of level `depth` of the
    /// current tab, at `anchor` in that level's list.
    fn open_menu(&mut self, depth: usize, index: usize, anchor: Option<ui::MenuAnchor>) {
        let tab = self.nav.tab();
        // Edited by hand (or broken) since: show and offer what is there now.
        if tab == Tab::Launcher && self.launcher.reload_if_changed(&get_launcher_config_path()) {
            self.rerender_launcher(None);
            if let Some(settings) = &self.settings {
                settings.set_launcher(&self.launcher);
            }
        }
        let sections = self.menu_sections(depth, index);
        let list = if tab == Tab::Launcher {
            self.level_list(depth).cloned()
        } else {
            self.ui.lists.get(&tab).cloned()
        };
        let Some(listbox) = list else {
            return;
        };
        if sections.is_empty() {
            return;
        }
        if tab == Tab::Launcher {
            // A level beside the row can lie in front of the menu and get the
            // click meant for it: on Hyprland always, elsewhere if it appears later.
            self.nav.tree_mut().close_below(depth);
            self.nav.tree_mut().select(depth, index);
            self.sync_tree();
        } else {
            self.nav.set_selected(tab, index);
        }
        self.menu_id = self.row_id(tab, index);
        self.sync_focus();
        let row = listbox.row_at_index(index as i32);
        // The given anchor, or below the start of the row (keyboard).
        let anchor = anchor.unwrap_or_else(|| {
            let (x, y) = row
                .as_ref()
                .and_then(|r| r.compute_bounds(&listbox))
                .map_or((0.0, 0.0), |b| (f64::from(b.x() + 24.0), f64::from(b.y() + b.height())));
            ui::MenuAnchor { x, y }
        });
        // The menu stays a child of the main window even for a Launcher
        // level: a grabbing popup on a non-grabbing one (the level) is
        // dismissed at once (ADR-038). Only its position is the level's.
        let Some(at) = self.menu_point(depth, &listbox, anchor.x, anchor.y) else {
            return;
        };
        let menu = &self.ui.menu;
        menu.set_menu_model(Some(&ui::menu_model(&sections, depth, index)));
        menu.set_pointing_to(Some(&gdk::Rectangle::new(at.0 as i32, at.1 as i32, 1, 1)));
        self.nav.menu_opened();
        self.window.popover_opened();
        menu.popup();
        // GtkMenuSectionBox shows its separators from an idle callback, after
        // the popup size is fixed; without a second layout the menu scrolls.
        let menu = menu.clone();
        glib::idle_add_local_once(move || {
            menu.queue_resize();
            menu.present();
        });
    }

    /// Point (x, y) of `list` (level `depth`) in the coordinates of the
    /// menu's parent, the main window's stack.
    fn menu_point(&self, depth: usize, list: &gtk::ListBox, x: f64, y: f64) -> Option<(f64, f64)> {
        let point = gtk::graphene::Point::new(x as f32, y as f32);
        let Some(level) = depth.checked_sub(1).and_then(|d| self.cascade.get(d)) else {
            let p = list.compute_point(&self.ui.stack, &point)?;
            return Some((f64::from(p.x()), f64::from(p.y())));
        };
        let in_popover = list.compute_point(&level.popover, &point)?;
        let (ox, oy) = popover_origin(&self.ui.root, &level.popover);
        let window = gtk::graphene::Point::new(
            (f64::from(in_popover.x()) + ox) as f32,
            (f64::from(in_popover.y()) + oy) as f32,
        );
        let p = self.ui.root.compute_point(&self.ui.stack, &window)?;
        // A popover cannot point outside its parent: the menu opens from
        // the window's edge, at the row's height.
        let stack = &self.ui.stack;
        Some((
            f64::from(p.x()).clamp(0.0, f64::from(stack.width() - 1)),
            f64::from(p.y()).clamp(0.0, f64::from(stack.height() - 1)),
        ))
    }

    /// A menu entry chosen for row `index` of level `depth`.
    fn row_action(&mut self, item: MenuItem, depth: usize, index: usize) {
        if self.nav.tab() == Tab::Launcher {
            self.launcher_action(item, depth, index);
            return;
        }
        let index = match self.menu_id.take() {
            None => index,
            Some(id) => match self.row_of(self.nav.tab(), &id) {
                Some(row) => row,
                None => return,
            },
        };
        match item {
            MenuItem::AddToSnippets => self.add_snippet(index),
            MenuItem::Delete | MenuItem::DeleteFromHistory => self.delete_row(index),
            MenuItem::Edit => self.edit_snippet(index),
            MenuItem::NewSnippet => {
                let before =
                    self.source(Tab::Snippets, index).and_then(|i| self.snippets.items.get(i));
                let before = before.map(|i| i.id.clone());
                self.open_editor(EditTarget::NewSnippet(before));
            },
            MenuItem::MoveUp => self.move_snippet(index, -1),
            MenuItem::MoveDown => self.move_snippet(index, 1),
            _ => {},
        }
    }

    /// F2 / Delete on a Launcher row: the first of `items` its menu has.
    fn launcher_key(&mut self, items: &[MenuItem], depth: usize, index: usize) {
        let sections = self.menu_sections(depth, index);
        let has = |item: &MenuItem| sections.iter().flatten().any(|e| e == item);
        if let Some(item) = items.iter().find(|i| has(i)) {
            self.launcher_action(*item, depth, index);
        }
    }

    /// The rows the open levels belong to, from the root to level `depth`.
    fn owners(&self, depth: usize) -> Vec<&Entry> {
        let tree = self.nav.tree();
        (1..=depth)
            .filter_map(|d| self.level_entries(d - 1)?.get(tree.owner(d)?))
            .collect()
    }

    /// Runs a Launcher menu entry on row `index` of level `depth`.
    fn launcher_action(&mut self, item: MenuItem, depth: usize, index: usize) {
        let Some(level) = self.level_entries(depth) else {
            return;
        };
        let entry = level.get(index).cloned();
        let node_id = match &entry {
            Some(Entry::Node(path)) => {
                entry::node_at(&self.launcher.nodes, path).map(|n| n.id.clone())
            },
            _ => None,
        };
        let new_place = || self.sources().new_place(&self.owners(depth), entry.as_ref());
        match item {
            MenuItem::Edit => {
                if let Some(id) = node_id {
                    self.open_editor(EditTarget::Node(id));
                }
            },
            MenuItem::AddFolder
            | MenuItem::AddCommand
            | MenuItem::AddFile
            | MenuItem::AddDirectory
            | MenuItem::AddUrl => {
                let kind = match item {
                    MenuItem::AddFolder => NewNode::Folder,
                    MenuItem::AddFile => NewNode::File,
                    MenuItem::AddDirectory => NewNode::Directory,
                    MenuItem::AddUrl => NewNode::Url,
                    _ => NewNode::Command,
                };
                if let Some(place) = new_place() {
                    let anchor = edit::anchor_of(&self.launcher.nodes, &place);
                    self.open_editor(EditTarget::NewNode(kind, anchor));
                }
            },
            MenuItem::AddSeparator => {
                if let Some(place) = new_place() {
                    let node = LauncherNode::new(NodeKind::Separator);
                    let id = node.id.clone();
                    self.edit_launcher(Some(id), |nodes| edit::insert(nodes, &place, node));
                }
            },
            MenuItem::MoveUp | MenuItem::MoveDown => {
                let Some(id) = node_id else {
                    return;
                };
                let delta = if item == MenuItem::MoveUp { -1 } else { 1 };
                let apps = self.app_meta.clone();
                let shown = move |n: &LauncherNode| entry::node_shown(&apps, n);
                self.edit_launcher(Some(id.clone()), |nodes| {
                    edit::move_by(nodes, &id, delta, shown)
                });
            },
            MenuItem::Delete => {
                let Some(id) = node_id else {
                    return;
                };
                if edit::descendants(&self.launcher.nodes, &id) > 0 {
                    self.confirm_delete(&id, depth, index);
                } else {
                    self.delete_node(&id);
                }
            },
            MenuItem::AddToLauncher => {
                let Some(kind) = entry.as_ref().and_then(|e| self.sources().node_for(e)) else {
                    return;
                };
                let place = self.sources().add_place(&self.owners(depth));
                let node = LauncherNode::new(kind);
                self.edit_launcher(None, |nodes| edit::insert(nodes, &place, node));
            },
            MenuItem::OpenFolder | MenuItem::CopyPath | MenuItem::RemoveFromHistory => {
                match entry {
                    Some(Entry::Recent { file, .. }) => self.recent_action(item, &file.path),
                    Some(Entry::Listed { path, .. }) => self.recent_action(item, &path),
                    _ => {},
                }
            },
            MenuItem::AllItems => {
                if let Some(place) = new_place() {
                    let anchor = edit::anchor_of(&self.launcher.nodes, &place);
                    self.open_palette(anchor);
                }
            },
            MenuItem::FixConfig => self.open_settings(SettingsPage::Launcher),
            _ => {},
        }
    }

    /// Open Folder, Copy Path or Remove from History for a recent file.
    fn recent_action(&mut self, item: MenuItem, path: &str) {
        let file = gfile(path);
        match item {
            MenuItem::OpenFolder => {
                self.desktop.leaving();
                if crate::sys::dry_open(&format!("folder of {path}")) {
                    return;
                }
                let (root, name) = (self.ui.root.clone(), path.to_owned());
                gtk::FileLauncher::new(Some(&file)).open_containing_folder(
                    Some(&self.ui.root),
                    None::<&gio::Cancellable>,
                    move |r| {
                        if let Err(e) = r {
                            ui::not_opened(&root, &name, &e);
                        }
                    },
                );
            },
            MenuItem::CopyPath => self.ui.root.clipboard().set_text(path),
            MenuItem::RemoveFromHistory => {
                let t = self.tx.clone();
                let done = move || send(&t, Msg::LauncherRefresh);
                if let Err(e) = crate::sys::recent::remove(path, done) {
                    eprintln!("Failed to remove a recent file: {e}");
                }
            },
            _ => {},
        }
    }

    /// Asks before deleting folder `id` (row `index` of level `depth`) with
    /// its items.
    fn confirm_delete(&mut self, id: &str, depth: usize, index: usize) {
        let Some(node) = edit::find(&self.launcher.nodes, id) else {
            return;
        };
        let name = match &node.kind {
            NodeKind::Folder { name, .. } => name.clone(),
            _ => return,
        };
        let count = edit::descendants(&self.launcher.nodes, id);
        let t = crate::i18n::t;
        let dialog = ui::delete_folder_dialog(
            &t("launcher.editor.deleteFolder").replace("{name}", &name),
            &t("launcher.editor.deleteFolderBody").replace("{count}", &count.to_string()),
            t("launcher.editor.cancel"),
            t("launcher.editor.delete"),
        );
        let (t, id) = (self.tx.clone(), id.to_owned());
        dialog.connect_response(None, move |_, response| {
            let confirmed = (response == ui::DELETE_RESPONSE).then(|| id.clone());
            send(&t, Msg::DeleteConfirmed(confirmed));
        });
        self.nav.tree_mut().select(depth, index);
        self.nav.menu_opened();
        self.window.popover_opened();
        crate::desktop::present_dialog(&dialog, self.ui.root.upcast_ref());
        self.question = dialog.downgrade();
    }

    /// Applies `edit` to the launcher tree and saves it, then re-renders
    /// the Launcher keeping the open levels and selecting node `select`;
    /// `false` when nothing was saved.
    fn edit_launcher(
        &mut self,
        select: Option<String>,
        edit: impl FnOnce(&mut Vec<LauncherNode>) -> bool,
    ) -> bool {
        let open = self.open_path();
        let tree = self.nav.tree();
        let at = (tree.active(), tree.selected(tree.active()).unwrap_or(0));
        let path = get_launcher_config_path();
        // The rows shown are of the file as it was, also if the edit fails.
        let reloaded = self.launcher.reload_if_changed(&path);
        let saved = match self.launcher.edit(&path, edit) {
            Ok(false) if !reloaded => return false,
            Ok(saved) => saved,
            Err(e) => {
                self.not_saved("launcher.json", &e);
                false
            },
        };
        self.refresh_launcher();
        self.reopen(&open, select.as_deref(), at);
        if let Some(settings) = &self.settings {
            settings.set_launcher(&self.launcher);
        }
        saved
    }

    /// Re-renders the Launcher, keeping its open levels and selection (or
    /// selecting node `select`).
    fn rerender_launcher(&mut self, select: Option<&str>) {
        let open = self.open_path();
        let tree = self.nav.tree();
        let at = (tree.active(), tree.selected(tree.active()).unwrap_or(0));
        self.refresh_launcher();
        self.reopen(&open, select, at);
    }

    /// A row drag started: remember what it carries.
    fn drag_begin(&mut self, list: DropList, index: usize) {
        self.drags.set(self.drags.get() + 1);
        let payload = match list {
            DropList::Launcher(d) => self
                .level_entries(d)
                .and_then(|l| l.get(index))
                .and_then(|e| self.sources().drag(e))
                .map(Payload::Launcher),
            DropList::Snippets => self
                .source(Tab::Snippets, index)
                .and_then(|i| self.snippets.items.get(i))
                .map(|s| Payload::Snippet(s.id.clone())),
            DropList::Palette => self
                .palette_item(index)
                .map(|item| Payload::Launcher(entry::Drag::Copy(item.kind.clone()))),
        };
        self.drag = payload.map(|payload| DragState {
            payload,
            from: (list, index),
            dropped: None,
            hovered: None,
            left: None,
        });
        self.nav.tree_mut().cancel_pending();
    }

    /// The drag moved over `list`: shows where it would land and
    /// spring-loads folders.
    fn drag_motion(&mut self, list: DropList, hit: Option<Hit>) {
        let at = self.drop_at(list, hit).map(|(_, indicator)| indicator);
        self.ui.drop_ok.set(at.is_some());
        self.show_drop(at.map(|indicator| (list, indicator)));
        let DropList::Launcher(d) = list else {
            return;
        };
        let len = self.level_entries(d).map_or(0, <[Entry]>::len);
        let Some(index) = hit.map(|h| h.index).filter(|&i| i < len) else {
            return;
        };
        let opens = matches!(at, Some(Indicator::Into(i)) if i == index);
        let Some(drag) = &mut self.drag else {
            return;
        };
        if drag.hovered == Some((d, index, opens)) {
            return;
        }
        drag.hovered = Some((d, index, opens));
        let Some(tree) = self.nav.pointer_tree() else {
            return;
        };
        if let Some(token) = tree.drag_hover(d, index, opens) {
            let t = self.tx.clone();
            glib::timeout_add_local_once(HOVER_DELAY, move || {
                send(&t, Msg::TreeHoverElapsed(token))
            });
        }
        self.sync_tree();
    }

    /// Where the dragged row would land over `hit` in `list`, and how that
    /// is shown; `None` where it cannot go (or would not move).
    fn drop_at(&self, list: DropList, hit: Option<Hit>) -> Option<(DropPlace, Indicator)> {
        let drag = self.drag.as_ref()?;
        match (list, &drag.payload) {
            (DropList::Launcher(d), payload @ (Payload::Launcher(_) | Payload::External(_))) => {
                if self.searching(Tab::Launcher) {
                    return None;
                }
                let level = self.level_entries(d)?;
                let src = self.sources();
                let spot = drop::spot(level.len(), |i| src.is_folder(&level[i]), hit);
                let place = src.drop_place(&self.owners(d), level, spot)?;
                if let Payload::Launcher(entry::Drag::Move(id)) = payload {
                    let nodes = &self.launcher.nodes;
                    if edit::check_move(nodes, id, &place).is_err()
                        || edit::is_noop(nodes, id, &place)
                    {
                        return None;
                    }
                }
                let indicator = indicator(self.level_list(d)?, spot, level.len())?;
                Some((DropPlace::Launcher(place), indicator))
            },
            (DropList::Snippets, Payload::Snippet(_)) => {
                if self.searching(Tab::Snippets) {
                    return None;
                }
                let visible = &self.tabs.get(&Tab::Snippets)?.visible;
                let spot = drop::spot(visible.len(), |_| false, hit);
                let from = drag.from.1;
                let noop = match spot {
                    Spot::Before(v) => v == from || v == from + 1,
                    _ => from + 1 == visible.len(),
                };
                if noop {
                    return None;
                }
                let before = match spot {
                    Spot::Before(v) => Some(self.snippets.items.get(*visible.get(v)?)?.id.clone()),
                    _ => None,
                };
                let indicator = indicator(self.ui.lists.get(&Tab::Snippets)?, spot, visible.len())?;
                Some((DropPlace::Snippet(before), indicator))
            },
            _ => None,
        }
    }

    /// Lists that take row drops: the Launcher levels and Snippets.
    fn drop_lists(&self) -> Vec<(DropList, &gtk::ListBox)> {
        let mut lists: Vec<(DropList, &gtk::ListBox)> = (0..=self.cascade.len())
            .filter_map(|d| Some((DropList::Launcher(d), self.level_list(d)?)))
            .collect();
        lists.extend(self.ui.lists.get(&Tab::Snippets).map(|l| (DropList::Snippets, l)));
        lists
    }

    /// Shows the drop position in one list (none for `None`).
    fn show_drop(&self, at: Option<(DropList, Indicator)>) {
        for (list, widget) in self.drop_lists() {
            let shown = at.filter(|(l, _)| *l == list).map(|(_, i)| i);
            let line = match shown {
                Some(Indicator::Line(y)) => Some(y),
                _ => None,
            };
            let into = match shown {
                Some(Indicator::Into(i)) => Some(i),
                _ => None,
            };
            ui::show_drop_line(widget, line);
            ui::mark_drop_into(widget, into);
        }
    }

    /// The list showing a drop position, with its line height or folder row.
    fn drop_shown(&self) -> Option<(DropList, Indicator)> {
        self.drop_lists().into_iter().find_map(|(list, widget)| {
            ui::drop_line_y(widget)
                .map(Indicator::Line)
                .or_else(|| ui::drop_into(widget).map(Indicator::Into))
                .map(|i| (list, i))
        })
    }

    /// The drag ended: applies its drop, if any.
    fn drag_end(&mut self) {
        self.ui.drop_ok.set(false);
        self.show_drop(None);
        let Some(drag) = self.drag.take() else {
            return;
        };
        self.unpark();
        match (drag.payload, drag.dropped) {
            (Payload::Launcher(entry::Drag::Move(id)), Some(DropPlace::Launcher(place))) => {
                self.edit_launcher(Some(id.clone()), |nodes| {
                    edit::move_to(nodes, &id, &place).is_ok()
                });
            },
            (Payload::Launcher(entry::Drag::Copy(kind)), Some(DropPlace::Launcher(place))) => {
                let node = LauncherNode::new(kind);
                let id = node.id.clone();
                self.edit_launcher(Some(id), |nodes| edit::insert(nodes, &place, node));
            },
            (Payload::External(kinds), Some(DropPlace::Launcher(place))) => {
                let nodes: Vec<LauncherNode> = kinds.into_iter().map(LauncherNode::new).collect();
                let first = nodes.first().map(|n| n.id.clone());
                self.edit_launcher(first, |nodes_| {
                    nodes.into_iter().enumerate().all(|(i, node)| {
                        let at = Place {
                            parent: place.parent.clone(),
                            index: place.index + i,
                        };
                        edit::insert(nodes_, &at, node)
                    })
                });
            },
            (Payload::Snippet(id), Some(DropPlace::Snippet(before))) => {
                self.edit_snippets(|s| s.move_before(&id, before.as_deref()));
                self.select_snippet(&id);
            },
            _ => {},
        }
    }

    /// Nodes for URIs dropped from another app, in order; ones that are
    /// gone or not URIs are left out.
    fn dropped_nodes(&self, uris: &[String]) -> Vec<NodeKind> {
        let local = |path: &str| match gio::File::for_path(path)
            .query_file_type(gio::FileQueryInfoFlags::NONE, None::<&gio::Cancellable>)
        {
            gio::FileType::Directory => Local::Dir,
            gio::FileType::Unknown => Local::Missing,
            _ => Local::File,
        };
        let installed = |id: &str| self.app_meta.iter().any(|a| a.id == id);
        uris.iter()
            .filter_map(|uri| external::node_for(uri, local, installed, &self.home))
            .collect()
    }

    /// Opens the item palette (or moves its anchor) on the Launcher tab,
    /// pinning the popup while it is open (ADR-040); closes the editor.
    fn open_palette(&mut self, anchor: Anchor) {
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
        let pui = ui::palette_popover(&self.ui.toolbar, &tabs, self.size().panel_width());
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

    /// Opens the item editor for `target` beside the popup (ADR-043),
    /// closing the palette or another editor.
    fn open_editor(&mut self, target: EditTarget) {
        self.close_editor();
        self.nav.close_palette();
        self.sync_palette();
        let t = self.tx.clone();
        let on_event: editor::OnEvent = Rc::new(move |e| send(&t, Msg::Editor(e)));
        let width = self.size().panel_width();
        let parent = &self.ui.toolbar;
        let (ui, kind) = match &target {
            EditTarget::Snippet(_) | EditTarget::NewSnippet(_) => {
                let item = match &target {
                    EditTarget::Snippet(id) => {
                        match self.snippets.items.iter().find(|i| i.id == *id) {
                            Some(item) => Some(item),
                            None => return,
                        }
                    },
                    _ => None,
                };
                let title = crate::i18n::t(target.title_key(&NodeKind::Separator));
                let ui = editor::snippet_editor(parent, title, item, width, on_event);
                (ui, NodeKind::Separator)
            },
            EditTarget::Node(_) | EditTarget::NewNode(..) => {
                if !self.launcher.editable() {
                    return;
                }
                let kind = match &target {
                    EditTarget::Node(id) => match edit::find(&self.launcher.nodes, id) {
                        Some(node) => node.kind.clone(),
                        None => return,
                    },
                    EditTarget::NewNode(new, _) => new.template(),
                    _ => unreachable!("snippets above"),
                };
                let app = match &kind {
                    NodeKind::App { desktop_id, .. } => {
                        self.app_meta.iter().find(|a| a.id == *desktop_id)
                    },
                    _ => None,
                };
                let title = crate::i18n::t(target.title_key(&kind));
                let root = self.ui.root.clone();
                let Some(ui) =
                    editor::node_editor(parent, &root, title, kind.clone(), app, width, on_event)
                else {
                    return;
                };
                (ui, kind)
            },
        };
        ui.show(self.ui.toolbar.height());
        let name = target.debug_name(&kind);
        self.editor = Some(OpenEditor { ui, target, name });
    }

    /// Closes the item editor without saving; keys go back to the popup.
    fn close_editor(&mut self) {
        if let Some(e) = self.editor.take() {
            // While its field still has a window: on Windows the input
            // method otherwise keeps using the field after it is gone.
            gtk::prelude::GtkWindowExt::set_focus(&self.ui.root, None::<&gtk::Widget>);
            e.ui.popover.popdown();
            e.ui.popover.unparent();
            self.sync_focus();
        }
    }

    fn editor_event(&mut self, event: EditorEvent) -> Option<WindowCommand> {
        match event {
            EditorEvent::Cancel => self.close_editor(),
            EditorEvent::Save(saved) => {
                let target = self.editor.as_ref().map(|e| e.target.clone())?;
                if self.save_edit(target, saved) {
                    self.close_editor();
                } else if let Some(editor) = &self.editor {
                    editor.ui.show_not_saved();
                }
            },
            // The chooser takes focus from the popup, like a menu (ADR-036).
            EditorEvent::Dialog(true) => self.window.popover_opened(),
            EditorEvent::Dialog(false) => {
                let t = self.tx.clone();
                let root = self.ui.root.clone();
                let mut waited = MENU_SETTLE;
                // The desktop gives the focus back, a slow one later.
                glib::timeout_add_local(MENU_SETTLE, move || {
                    if !root.is_active() && waited < DIALOG_SETTLE {
                        waited += MENU_SETTLE;
                        return glib::ControlFlow::Continue;
                    }
                    send(&t, Msg::DialogSettled);
                    glib::ControlFlow::Break
                });
            },
        }
        None
    }

    /// Saves what the editor of `target` returned; `false` if it cannot.
    fn save_edit(&mut self, target: EditTarget, saved: Saved) -> bool {
        match (target, saved) {
            (EditTarget::Node(id), Saved::Node(kind)) => {
                self.edit_launcher(Some(id.clone()), |nodes| {
                    // Also when nothing was changed in it.
                    let there = edit::find(nodes, &id).is_some();
                    edit::update(nodes, &id, kind);
                    there
                })
            },
            (EditTarget::NewNode(_, anchor), Saved::Node(kind)) => {
                let node = LauncherNode::new(kind);
                let id = node.id.clone();
                self.edit_launcher(Some(id), |nodes| {
                    let place = edit::resolve(nodes, &anchor);
                    edit::insert(nodes, &place, node)
                })
            },
            (EditTarget::Snippet(id), Saved::Snippet { label, value }) => {
                let saved = self.edit_snippets(|s| s.update(&id, label, value));
                self.select_snippet(&id);
                saved
            },
            (EditTarget::NewSnippet(before), Saved::Snippet { label, value }) => {
                let mut id = String::new();
                let saved = self.edit_snippets(|s| {
                    id = s.add(value, label);
                    s.move_before(&id, before.as_deref());
                    true
                });
                self.select_snippet(&id);
                saved
            },
            _ => false,
        }
    }

    /// The palette item of row `index` of the shown category.
    fn palette_item(&self, index: usize) -> Option<&PaletteItem> {
        let category = self.nav.palette()?.category();
        self.palette.as_ref()?.items.get(category)?.get(index)
    }

    /// Adds the palette item of row `index` at the palette's anchor.
    fn palette_add(&mut self, index: usize) {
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
    fn sync_palette(&mut self) {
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
                let spec = ui::RowSpec {
                    hint: None,
                    icon: Some(icon.upcast()),
                    text: &item.name,
                    tooltip: &item.name,
                    branch: None,
                };
                let row = ui::build_row(&spec);
                // Keys stay with the window's handler (see sync_focus).
                row.set_focusable(false);
                let (t, e) = (self.tx.clone(), self.tx.clone());
                ui::drag_source(
                    &row,
                    || true,
                    move || send(&t, Msg::DragBegin(DropList::Palette, index)),
                    move || send(&e, Msg::DragEnd),
                );
                list.append(&row);
            }
            if p.items[category].is_empty() {
                list.append(&ui::empty_row(crate::i18n::t("main.rows.empty")));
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

    /// Unparents the levels closed during a drag.
    fn unpark(&mut self) {
        for popover in self.parked.drain(..) {
            popover.unparent();
        }
    }

    /// The open levels as the rows they belong to: a tree node by id, a
    /// generated row by index.
    fn open_path(&self) -> Vec<OpenStep> {
        let tree = self.nav.tree();
        (1..=tree.depth())
            .filter_map(|d| {
                let index = tree.owner(d)?;
                Some(match self.level_entries(d - 1)?.get(index)? {
                    Entry::Node(path) => {
                        OpenStep::Node(entry::node_at(&self.launcher.nodes, path)?.id.clone())
                    },
                    _ => OpenStep::Index(index),
                })
            })
            .collect()
    }

    /// Row of `level` that `step` names.
    fn find_step(&self, level: &[Entry], step: &OpenStep) -> Option<usize> {
        match step {
            OpenStep::Index(i) => (*i < level.len()).then_some(*i),
            OpenStep::Node(id) => level.iter().position(|e| match e {
                Entry::Node(path) => {
                    entry::node_at(&self.launcher.nodes, path).is_some_and(|n| n.id == *id)
                },
                _ => false,
            }),
        }
    }

    /// Opens the levels of `open` again (after re-rendering) and selects
    /// node `select` where it is shown, else the row at `at` (depth, index).
    fn reopen(&mut self, open: &[OpenStep], select: Option<&str>, at: (usize, usize)) {
        let mut depth = 0;
        for step in open {
            let Some(index) = self.level_entries(depth).and_then(|l| self.find_step(l, step))
            else {
                break;
            };
            self.nav.tree_mut().select(depth, index);
            self.open_level(depth, index, false);
            depth += 1;
        }
        let active = select
            .and_then(|id| {
                (0..=depth).rev().find_map(|d| {
                    let i =
                        self.find_step(self.level_entries(d)?, &OpenStep::Node(id.to_owned()))?;
                    Some((d, i))
                })
            })
            .unwrap_or_else(|| {
                let d = at.0.min(depth);
                let len = self.level_entries(d).map_or(0, <[Entry]>::len);
                (d, at.1.min(len.saturating_sub(1)))
            });
        self.nav.tree_mut().select_near(active.0, active.1);
        self.sync_tree();
    }

    /// Adds a visible Clipboard row to snippets; the history item stays.
    fn add_snippet(&mut self, visible_index: usize) {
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
    fn delete_row(&mut self, visible_index: usize) {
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

    /// Deletes launcher node `id`, with the items of a folder.
    fn delete_node(&mut self, id: &str) {
        let mut removed = None;
        let saved = self.edit_launcher(None, |nodes| {
            removed = edit::place_of(nodes, id).zip(edit::remove(nodes, id));
            removed.is_some()
        });
        if let Some((place, node)) = removed.filter(|_| saved) {
            self.offer_undo(Change::Node(place, node));
        }
    }

    /// Offers for some seconds to undo `change`, together with what is still
    /// offered, if that is of its kind: all deleted, or all added.
    fn offer_undo(&mut self, change: Change) {
        let added = |change: &Change| matches!(change, Change::Added(_));
        let new = added(&change);
        self.changes.retain(|c| added(c) == new);
        self.changes.push(change);
        ui::tell_nothing(&self.ui.root);
        self.show_undo();
    }

    /// Shows the button that undoes `changes`, after what is told now.
    fn show_undo(&mut self) {
        let new = matches!(self.changes.last(), Some(Change::Added(_)));
        let title = match (new, self.changes.len()) {
            (true, 1) => crate::i18n::t("main.undo.added").to_owned(),
            (true, n) => crate::i18n::t("main.undo.addedMore").replace("{count}", &n.to_string()),
            (false, 1) => crate::i18n::t("main.undo.deleted").to_owned(),
            (false, n) => {
                crate::i18n::t("main.undo.deletedMore").replace("{count}", &n.to_string())
            },
        };
        self.undo_offer += 1;
        let (undo, gone, offer) = (self.tx.clone(), self.tx.clone(), self.undo_offer);
        self.undo_toast = ui::offer_undo(
            &self.ui.root,
            &title,
            move || send(&undo, Msg::Undo),
            move || send(&gone, Msg::UndoGone(offer)),
        );
    }

    /// Undoes what is offered, the last first: each item then has the place it had.
    /// What cannot be saved now stays offered.
    fn undo(&mut self) {
        let changes = std::mem::take(&mut self.changes);
        if let Some(toast) = self.undo_toast.take() {
            toast.dismiss();
        }
        let mut failed = Vec::new();
        for change in changes.into_iter().rev() {
            let (tab, id) = match &change {
                Change::Copy(at, item) => {
                    self.history.restore(*at, item.clone());
                    self.save_history();
                    self.refresh(Tab::Clipboard);
                    (Tab::Clipboard, item.id.clone())
                },
                Change::Snippet(at, item) => {
                    self.edit_snippets(|s| s.restore(*at, item.clone()));
                    if !self.snippets.items.iter().any(|i| i.id == item.id) {
                        failed.push(change);
                        continue;
                    }
                    (Tab::Snippets, item.id.clone())
                },
                Change::Node(place, node) => {
                    self.edit_launcher(Some(node.id.clone()), |nodes| {
                        edit::restore(nodes, place, node.clone())
                    });
                    if edit::find(&self.launcher.nodes, &node.id).is_none() {
                        failed.push(change);
                    }
                    continue;
                },
                Change::Added(id) => {
                    self.edit_snippets(|s| s.remove(id).is_some());
                    if self.snippets.items.iter().any(|i| i.id == *id) {
                        failed.push(change);
                    }
                    continue;
                },
            };
            if self.nav.tab() == tab {
                if let Some(row) = self.row_of(tab, &id) {
                    self.nav.set_selected(tab, row);
                }
            }
        }
        if !failed.is_empty() {
            failed.reverse();
            self.changes = failed;
            self.show_undo();
        }
        self.sync_focus();
    }

    /// Opens a visible Snippets row in the editor.
    fn edit_snippet(&mut self, visible_index: usize) {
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
    fn move_snippet(&mut self, visible_index: usize, delta: isize) {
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
    fn select_snippet(&mut self, id: &str) {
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
    fn edit_snippets(&mut self, edit: impl FnOnce(&mut SnippetsStore) -> bool) -> bool {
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
    fn save_history(&mut self) -> bool {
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

    /// Launches Launcher row `index` at `depth` and hides the window.
    fn activate_entry(&mut self, depth: usize, index: usize) -> Option<WindowCommand> {
        let entry = self.level_entries(depth)?.get(index)?.clone();
        let started = match &entry {
            Entry::Node(path) => {
                let src = self.sources();
                if let Some(a) = src.app_at(path) {
                    self.launch_app(a, None)
                } else if let Some(action) = src.power_at(path) {
                    self.power(action);
                    true
                } else {
                    match &entry::node_at(&self.launcher.nodes, path)?.kind {
                        NodeKind::File { path, .. } => {
                            self.open_uri(&gfile(&places::expand(path, &self.home)).uri())
                        },
                        NodeKind::Url { url, .. } => self.open_uri(url),
                        _ => {
                            let item = entry::command_at(&self.launcher.nodes, path)?;
                            spawn(&item.command, &item.args, None)
                        },
                    }
                }
            },
            Entry::Recent {
                opener: Opener::Default,
                file,
            } => self.open_uri(&gio::File::for_path(&file.path).uri()),
            Entry::Listed { path, .. } | Entry::OpenDir(path) | Entry::More { dir: path, .. } => {
                self.open_uri(&gfile(path).uri())
            },
            Entry::Gap | Entry::Category(_) => return None,
            Entry::Recent {
                opener: Opener::Command(command),
                file,
            } => {
                let item = entry::command_at(&self.launcher.nodes, command)?;
                spawn(&item.command, &item.args, Some(&file.path))
            },
            Entry::Recent {
                opener: Opener::App(a),
                file,
            } => self.launch_app(*a, Some(&file.path)),
            Entry::App(a) => self.launch_app(*a, None),
            Entry::Power(action) => {
                self.power(*action);
                true
            },
        };
        if !started {
            // It stays open, to say so.
            self.tell("main.failed.start", &self.entry_text(&entry, false).0);
            return None;
        }
        self.close_cascade();
        self.window.hide()
    }

    /// Says in the window in use that something failed: text `key`, about
    /// `name`.
    fn tell(&self, key: &'static str, name: &str) {
        let settings = self.settings.as_ref().map(|s| &s.window);
        let window = settings
            .filter(|w| w.is_active() || !self.ui.root.is_visible())
            .unwrap_or(&self.ui.root);
        ui::tell_failed(window, key, name);
    }

    /// Prints why file `name` was not saved and says that it was not.
    fn not_saved(&self, name: &str, error: &dyn std::fmt::Display) {
        eprintln!("Failed to save {name}: {error}");
        self.tell("main.failed.save", name);
    }

    /// Opens `uri` with its default app; only logs it with `UTI_DRY_OPEN`
    /// (e2e checks). `false` if no app could start.
    fn open_uri(&self, uri: &str) -> bool {
        if crate::sys::dry_open(uri) {
            return true;
        }
        let context = gtk::prelude::WidgetExt::display(&self.ui.root).app_launch_context();
        if dev_sandbox() {
            for var in SANDBOX_VARS {
                context.unsetenv(var);
            }
        }
        if let Err(e) = gio::AppInfo::launch_default_for_uri(uri, Some(&context)) {
            eprintln!("Failed to open a file or link: {e}");
            return false;
        }
        true
    }

    /// Launches installed app `index`, with `file` when given; `false` if it
    /// could not start.
    fn launch_app(&self, index: usize, file: Option<&str>) -> bool {
        let Some(app) = self.apps.get(index) else {
            return false;
        };
        let context = gtk::prelude::WidgetExt::display(&self.ui.root).app_launch_context();
        if dev_sandbox() {
            for var in SANDBOX_VARS {
                context.unsetenv(var);
            }
        }
        let files: Vec<gio::File> = file.into_iter().map(gio::File::for_path).collect();
        if debug_keys() {
            eprintln!("DEBUG launch {:?} {file:?}", Some(crate::sys::apps::id(app)));
        }
        if let Err(e) = crate::sys::apps::launch(app, &files, context.upcast_ref()) {
            eprintln!("Failed to launch {}: {e}", app.name());
            return false;
        }
        true
    }

    /// Performs `action`; only logs it with `UTI_DRY_POWER` (e2e checks).
    fn power(&self, action: PowerAction) {
        let t = self.tx.clone();
        // Once the popup is hidden, which would hide it again.
        let failed = move || {
            glib::timeout_add_local_once(MENU_SETTLE, move || send(&t, Msg::PowerFailed(action)));
        };
        if crate::sys::has_to_fail("power") {
            return failed();
        }
        crate::sys::power::run(action, std::env::var_os("UTI_DRY_POWER").is_some(), failed);
    }

    /// Rows come from the tree, installed apps and their recent files.
    fn sources(&self) -> Sources<'_> {
        Sources {
            nodes: &self.launcher.nodes,
            apps: &self.app_meta,
            recent_apps: &self.recent_apps,
            list_dir: &read_dir,
            home: &self.home,
        }
    }

    /// Has recent files looked at in the background, for the lists opened next.
    fn look_for_gone_files(&self) {
        recent_files::look_for_gone(crate::launcher::history_sources(&self.launcher.nodes));
    }

    /// Reads which apps have recent files (once per level built).
    fn read_recent_apps(&mut self) {
        self.recent_apps = recent_files::get_available_apps().into_iter().collect();
    }

    /// Shows the settings window at `target`, creating it on first use.
    fn open_settings(&mut self, page: SettingsPage) {
        // GNOME does not raise an existing window from the popup (focus
        // stealing prevention), but focuses a new one: open it anew.
        if let Some(ui) = self.settings.take_if(|ui| !ui.window.is_active()) {
            ui.window.destroy();
        }
        if self.settings.is_none() {
            let Some(app) = self.ui.root.application().and_downcast::<adw::Application>() else {
                return;
            };
            let window = settings::new_window(&app);
            let t = self.tx.clone();
            window.connect_close_request(move |_| {
                send(&t, Msg::SettingsClosed);
                glib::Propagation::Proceed
            });
            self.settings = Some(self.populate_settings(&window, page));
        }
        self.sync_glass();
        if let Some(ui) = &self.settings {
            ui.open(page);
            self.desktop.raise(ui.window.upcast_ref());
            debug_snapshot(&ui.window, &[]);
        }
    }

    fn populate_settings(
        &self,
        window: &adw::ApplicationWindow,
        page: SettingsPage,
    ) -> settings::SettingsUi {
        let t = self.tx.clone();
        settings::populate(
            window,
            &self.config,
            &self.launcher,
            page,
            std::rc::Rc::new(move |e| send(&t, Msg::Setting(e))),
        )
    }

    /// Rebuilds the settings window (language or reload), on the same page.
    fn repopulate_settings(&mut self) {
        if let Some(ui) = self.settings.take() {
            self.settings = Some(self.populate_settings(&ui.window, ui.page()));
            self.sync_glass();
        }
    }

    /// Applies and saves a settings change.
    fn apply_setting(&mut self, event: settings::Event) {
        use settings::Event as E;
        // To what is in the file now, edited by hand or not.
        let reloaded =
            !matches!(event, E::OpenPalette | E::Shortcuts | E::ResetLauncher | E::Reload)
                && self.config.reload_if_changed();
        match event {
            settings::Event::OpenPalette => {
                if self.ui.root.is_visible() && self.nav.tab() == Tab::Launcher {
                    self.open_palette(Anchor::End(None));
                    return;
                }
                if self.ui.root.is_visible() {
                    let effect = self.nav.select_tab(Tab::Launcher);
                    self.navigate(effect);
                    self.open_palette(Anchor::End(None));
                } else if let Some(command) = self.window.show(Instant::now()) {
                    // Opened once the popup is shown (Msg::Present).
                    self.palette_pending = true;
                    self.apply(command);
                }
            },
            settings::Event::Shortcuts => send(&self.tx, Msg::OpenShortcuts),
            settings::Event::Language(lang) => {
                if lang == self.config.language && !reloaded {
                    return;
                }
                self.config.language = lang;
                self.apply_language();
                // Rebuilt after the combo's handler returns.
                let t = self.tx.clone();
                glib::idle_add_local_once(move || send(&t, Msg::RepopulateSettings));
            },
            settings::Event::ColorScheme(scheme) => {
                self.config.theme.color_scheme = scheme;
                self.apply_color_scheme();
            },
            settings::Event::Glass(on) => {
                self.config.theme.glass = on;
                self.sync_glass();
            },
            settings::Event::Size(size) => {
                self.save_window_size();
                self.config.theme.size = size;
                self.apply_size();
            },
            settings::Event::ResetWindowSize => {
                self.config.theme.reset_window_size();
                self.apply_size();
            },
            settings::Event::Scrollbar(scrollbar) => {
                self.config.theme.scrollbar = scrollbar;
                self.apply_scrollbar();
            },
            settings::Event::HistoryLimit(limit) => {
                // Trimmed on the next add, like the startup sync.
                self.config.clipboard_history_limit = limit.max(1);
                self.history.max_items = self.config.clipboard_history_limit;
            },
            settings::Event::DesktopDoubleClick(enabled) => {
                self.config.mouse.desktop_double_click = enabled;
                self.window.set_desktop_double_click(enabled);
                self.sync_mouse_triggers();
            },
            settings::Event::LeftRightClick(enabled) => {
                self.config.mouse.left_right_click = enabled;
                self.window.set_left_right_click(enabled);
                self.sync_mouse_triggers();
            },
            settings::Event::ResetLauncher => {
                let path = get_launcher_config_path();
                self.close_editor();
                if let Err(e) = self.launcher.reset(&path) {
                    self.not_saved("launcher.json", &e);
                }
                self.rerender_launcher(None);
                if let Some(ui) = &self.settings {
                    ui.set_launcher(&self.launcher);
                }
                return;
            },
            settings::Event::Reload => {
                // One with an error changes nothing: the next save would
                // write the defaults over it.
                let mut broken = Vec::new();
                if crate::sys::fs::holds::<AppConfig>(&AppConfig::get_config_path()) {
                    self.config = AppConfig::load();
                    self.apply_config();
                } else {
                    broken.push("config.json");
                }
                let snippets = SnippetsStore::get_storage_path();
                if crate::sys::fs::holds::<SnippetsStore>(&snippets) {
                    self.snippets = SnippetsStore::load(&snippets);
                } else {
                    broken.push("snippets.json");
                }
                self.launcher.reload_if_changed(&get_launcher_config_path());
                if !self.launcher.editable() {
                    broken.push("launcher.json");
                }
                for tab in Tab::ALL {
                    self.refresh(tab);
                }
                self.repopulate_settings();
                if !broken.is_empty() {
                    self.tell("main.failed.load", &broken.join(", "));
                }
                return; // Nothing changed on disk.
            },
        }
        self.save_config(reloaded);
    }

    /// Saves the settings; those `reloaded` from the file take effect too.
    fn save_config(&mut self, reloaded: bool) {
        if let Err(e) = self.config.save() {
            self.not_saved("config.json", &e);
        }
        if reloaded {
            self.apply_config();
            send(&self.tx, Msg::RepopulateSettings);
        }
    }

    /// Makes every setting take effect.
    fn apply_config(&mut self) {
        self.window.set_desktop_double_click(self.config.mouse.desktop_double_click);
        self.window.set_left_right_click(self.config.mouse.left_right_click);
        self.sync_mouse_triggers();
        self.history.max_items = self.config.clipboard_history_limit;
        self.apply_color_scheme();
        self.sync_glass();
        self.apply_size();
        self.apply_scrollbar();
        self.apply_language();
    }

    /// Applies `theme.colorScheme` to every window.
    fn apply_color_scheme(&self) {
        let scheme = match ColorScheme::parse(&self.config.theme.color_scheme) {
            ColorScheme::System => adw::ColorScheme::Default,
            ColorScheme::Light => adw::ColorScheme::ForceLight,
            ColorScheme::Dark => adw::ColorScheme::ForceDark,
        };
        adw::StyleManager::default().set_color_scheme(scheme);
    }

    /// Makes the popup see-through, or not, as `theme.glass` and the desktop
    /// have it now, and shows in Settings whether it can be.
    fn sync_glass(&mut self) {
        let blurs = self.desktop.blurs();
        let high_contrast = adw::StyleManager::default().is_high_contrast();
        let on = appearance::glass(self.config.theme.glass, blurs, high_contrast);
        let display = WidgetExt::display(&self.ui.root);
        match self.glass.take() {
            Some(css) if !on => gtk::style_context_remove_provider_for_display(&display, &css),
            None if on => {
                let css = ui::stylesheet(GLASS);
                // Above style.css, whose rules it replaces.
                let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1;
                gtk::style_context_add_provider_for_display(&display, &css, priority);
                self.glass = Some(css);
            },
            unchanged => self.glass = unchanged,
        }
        if let Some(ui) = &self.settings {
            ui.set_glass(blurs, self.config.theme.glass);
        }
    }

    /// Re-labels the main window in the configured language.
    fn apply_language(&mut self) {
        crate::i18n::set_language(&self.config.language);
        self.desktop.language_changed();
        for tab in Tab::ALL {
            if let Some(toggle) = self.ui.tab_group.toggle_by_name(ui::page_name(tab)) {
                toggle.set_tooltip(ui::tab_label(tab).0);
            }
        }
        self.ui.pin.set_tooltip_text(Some(crate::i18n::t("main.pin")));
        self.ui.hints.translate();
        self.nav.close_palette();
        self.sync_palette();
        self.show_tab(self.nav.tab());
        for tab in Tab::ALL {
            self.refresh(tab);
        }
    }

    /// Hides the popup for Settings, unless it is pinned: where it holds the
    /// keyboard it would keep it.
    fn hide_for_settings(&mut self) -> Option<WindowCommand> {
        if self.ui.pin.is_active() {
            None
        } else {
            self.window.hide()
        }
    }

    /// Resizes the main window for `theme.size`.
    fn apply_size(&mut self) {
        let size = self.size();
        for other in Size::ALL {
            self.ui.root.remove_css_class(other.css_class());
        }
        self.ui.root.add_css_class(size.css_class());
        let (width, height) = self.config.theme.window_size();
        self.applied_size.set((width, height));
        crate::desktop::set_size(self.ui.root.upcast_ref(), width, height);
        self.ui.toolbar.set_reveal_bottom_bars(size.show_footer());
        self.sync_search_bar();
        // Trim again on the next show, with the new row height.
        self.rows_fitted.set(false);
        self.sync_window_size_setting();
    }

    /// Keeps the size the user gave the pinned window, if any (ADR-044).
    fn save_window_size(&mut self) {
        let size = self.ui.root.default_size();
        if !self.ui.root.is_resizable()
            || size == self.applied_size.get()
            || size == self.pinned_size
        {
            return;
        }
        self.applied_size.set(size);
        // From now on the size it was pinned with is one the user may choose.
        self.pinned_size = size;
        let reloaded = self.config.reload_if_changed();
        self.config.theme.resize(size);
        self.save_config(reloaded);
        self.sync_window_size_setting();
    }

    fn sync_window_size_setting(&self) {
        if let Some(ui) = &self.settings {
            ui.set_resized(self.config.theme.resized());
        }
    }

    /// Applies `theme.scrollbar` to every list.
    fn apply_scrollbar(&self) {
        let style = Scrollbar::parse(&self.config.theme.scrollbar);
        for other in Scrollbar::ALL {
            self.ui.root.remove_css_class(other.css_class());
        }
        self.ui.root.add_css_class(style.css_class());
        let lists = self.ui.lists.values().chain(self.cascade.iter().map(|l| &l.list));
        for list in lists {
            self.style_scrolled(list);
        }
    }

    /// Applies `theme.scrollbar` to the scrolled window around `list`.
    fn style_scrolled(&self, list: &gtk::ListBox) {
        let style = Scrollbar::parse(&self.config.theme.scrollbar);
        let Some(pane) = list
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        else {
            return;
        };
        pane.set_vscrollbar_policy(if style.visible() {
            gtk::PolicyType::Automatic
        } else {
            // Scrolls without a scrollbar.
            gtk::PolicyType::External
        });
        pane.set_overlay_scrolling(style.overlays());
    }

    /// Shows `tab`'s page, tab button state and search text.
    fn show_tab(&self, tab: Tab) {
        let name = ui::page_name(tab);
        self.ui.stack.set_visible_child_name(name);
        if self.ui.tab_group.active_name().as_deref() != Some(name) {
            self.ui.tab_group.set_active_name(Some(name));
        }
        self.ui.search.set_placeholder_text(Some(ui::search_placeholder(tab)));
        let query = self.tabs.get(&tab).map(|d| d.query.as_str()).unwrap_or_default();
        if self.ui.search.text() != query {
            self.ui.search.set_text(query);
        }
    }

    /// Recomputes the visible rows of `tab` and re-renders its list.
    fn refresh(&mut self, tab: Tab) {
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
            listbox.set_placeholder(Some(&ui::empty_page(tab, !data.query.is_empty())));
        }
        for (index, (text, tooltip)) in rows.iter().enumerate() {
            let spec = ui::RowSpec {
                hint: (index < 9).then_some(index + 1),
                icon: None,
                text,
                tooltip,
                branch: None,
            };
            let row = ui::build_row(&spec);
            if tab == Tab::Snippets {
                drag_source(&row, DropList::Snippets, index, &self.tx, &self.ui.pin);
            }
            listbox.append(&row);
        }
        if self.nav.tab() == tab && self.ui.root.is_visible() {
            self.sync_focus();
        }
    }

    /// Recomputes the Launcher tab's rows: the tree's root, or while
    /// searching, matching commands of the whole tree and installed apps.
    /// Closes the open levels.
    fn refresh_launcher(&mut self) {
        // Levels are popovers parented to the rows' lists, which
        // `remove_all` would try (and fail) to remove.
        self.truncate_cascade(0);
        self.unpark();
        let query = self.tabs.get(&Tab::Launcher).map(|d| d.query.clone()).unwrap_or_default();
        let searching = !query.trim().is_empty();
        self.read_recent_apps();
        self.launcher_rows = if searching {
            let sources = self.sources();
            let candidates = sources.searchable();
            let texts: Vec<SearchText<'_>> = candidates
                .iter()
                .map(|c| SearchText {
                    name: &c.name,
                    description: c.description,
                    installed: matches!(c.entry, Entry::App(_)),
                })
                .collect();
            rank(&texts, &query).into_iter().map(|i| candidates[i].entry.clone()).collect()
        } else {
            self.sources().root_entries()
        };
        if let Some(data) = self.tabs.get_mut(&Tab::Launcher) {
            data.visible = (0..self.launcher_rows.len()).collect();
        }
        let rows = self.launcher_rows.iter().map(|e| self.sources().row(e)).collect();
        self.nav.set_launcher_rows(rows);
        if let Some(list) = self.ui.lists.get(&Tab::Launcher) {
            self.fill_level(list, 0, &self.launcher_rows, searching);
            if self.launcher_rows.is_empty() {
                list.set_placeholder(Some(&ui::empty_page(Tab::Launcher, searching)));
            }
        }
        self.sync_tree();
        if self.nav.tab() == Tab::Launcher && self.ui.root.is_visible() {
            self.sync_focus();
        }
    }

    /// Renders Launcher rows into `list`; `searching` shows each command's
    /// folders as its tooltip.
    fn fill_level(&self, list: &gtk::ListBox, depth: usize, entries: &[Entry], searching: bool) {
        list.remove_all();
        let rows: Vec<Row> = entries.iter().map(|e| self.sources().row(e)).collect();
        for (index, (entry, row)) in entries.iter().zip(&rows).enumerate() {
            if !row.selectable {
                let r = ui::separator_row();
                if !searching && self.sources().drag(entry).is_some() {
                    drag_source(&r, DropList::Launcher(depth), index, &self.tx, &self.ui.pin);
                }
                list.append(&r);
                continue;
            }
            let (text, tooltip) = self.entry_text(entry, searching);
            let spec = ui::RowSpec {
                hint: None,
                icon: Some(self.entry_icon(entry)),
                text: &text,
                tooltip: &tooltip,
                // Folders open their items; launchable rows their recent files.
                branch: row.branch.then_some(if row.activates {
                    ui::Branch::RecentFiles
                } else {
                    ui::Branch::Folder
                }),
            };
            let r = ui::build_row(&spec);
            if !searching && self.sources().drag(entry).is_some() {
                drag_source(&r, DropList::Launcher(depth), index, &self.tx, &self.ui.pin);
            }
            list.append(&r);
        }
    }

    /// Icon of a Launcher row: folders and file types by theme name, apps
    /// their own, categories and power actions their symbolic icons; a
    /// command its `icon`, else the icon of the installed app it starts,
    /// else a generic one.
    fn entry_icon(&self, entry: &Entry) -> gio::Icon {
        let themed = |names: &[&str]| gio::ThemedIcon::from_names(names).upcast::<gio::Icon>();
        let generic = || themed(&["application-x-executable"]);
        let app_icon =
            |a: usize| self.apps.get(a).and_then(crate::sys::apps::icon).unwrap_or_else(generic);
        match entry {
            Entry::Node(path) => {
                match entry::node_at(&self.launcher.nodes, path).map(|n| &n.kind) {
                    Some(NodeKind::Folder { .. }) => themed(&["folder"]),
                    Some(NodeKind::Apps { category, .. }) => {
                        themed(&[category.map_or("uti-view-app-grid-symbolic", Category::icon)])
                    },
                    Some(NodeKind::Power { action, .. }) => {
                        themed(&[action.map_or("uti-system-shutdown-symbolic", PowerAction::icon)])
                    },
                    Some(NodeKind::App {
                        icon: Some(icon), ..
                    }) => named_icon(icon, &self.home),
                    Some(NodeKind::App { .. }) => {
                        self.sources().app_at(path).map_or_else(generic, app_icon)
                    },
                    Some(
                        NodeKind::File {
                            icon: Some(icon), ..
                        }
                        | NodeKind::Directory {
                            icon: Some(icon), ..
                        }
                        | NodeKind::Url {
                            icon: Some(icon), ..
                        },
                    ) => named_icon(icon, &self.home),
                    Some(NodeKind::File { path, .. }) => file_icon(path),
                    Some(NodeKind::Directory { path, .. }) => {
                        themed(places::dir_icons(path, &self.home, &self.places.user))
                    },
                    Some(NodeKind::Url { url, .. }) => {
                        let scheme = url.split(':').next().unwrap_or("https");
                        gio::AppInfo::default_for_uri_scheme(scheme)
                            .and_then(|a| a.icon())
                            .unwrap_or_else(|| themed(&["uti-web-browser-symbolic"]))
                    },
                    Some(NodeKind::Recent { .. }) => themed(&["uti-document-open-recent-symbolic"]),
                    Some(NodeKind::Command(c)) => {
                        if let Some(icon) = &c.icon {
                            return named_icon(icon, &self.home);
                        }
                        match_command(&c.command, &c.args, &self.app_argv)
                            .and_then(|i| crate::sys::apps::icon(self.apps.get(i)?))
                            .unwrap_or_else(generic)
                    },
                    _ => generic(),
                }
            },
            Entry::Category(c) => themed(&[c.icon()]),
            Entry::Power(p) => themed(&[p.icon()]),
            Entry::Recent { file, .. } => file_icon(&file.path),
            Entry::App(a) => app_icon(*a),
            Entry::Listed { path, dir: true } => {
                themed(places::dir_icons(path, &self.home, &self.places.user))
            },
            Entry::Listed { path, .. } => file_icon(path),
            Entry::OpenDir(_) => themed(&["folder-open"]),
            Entry::More { .. } => themed(&["uti-view-more-horizontal-symbolic"]),
            Entry::Gap => generic(),
        }
    }

    /// Launcher tree state and each level's row rectangles (main window
    /// coordinates; its top-left is at the pointer when shown), for e2e tests.
    /// Label and rectangle (window coordinates) of each shown menu entry.
    fn debug_menu_items(&self) -> Vec<serde_json::Value> {
        fn walk(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
            if w.type_().name() == "GtkModelButton" {
                out.push(w.clone());
                return;
            }
            let mut child = w.first_child();
            while let Some(c) = child {
                walk(&c, out);
                child = c.next_sibling();
            }
        }
        let menu = &self.ui.menu;
        if !menu.is_visible() {
            return Vec::new();
        }
        let mut buttons = Vec::new();
        walk(menu.upcast_ref(), &mut buttons);
        let (ox, oy) = popover_origin(&self.ui.root, menu.upcast_ref());
        buttons
            .iter()
            .filter(|b| b.is_mapped())
            .filter_map(|b| {
                let r = b.compute_bounds(menu)?;
                let label = b.property::<Option<String>>("text").unwrap_or_default();
                Some(serde_json::json!({
                    "label": label,
                    // Language independent (model buttons do not expose
                    // their action).
                    "action": MenuItem::ALL
                        .into_iter()
                        .find(|i| crate::i18n::t(i.key()) == label)
                        .map(|i| ui::menu_action(i).0),
                    "sensitive": b.is_sensitive(),
                    "rect": [f64::from(r.x()) + ox, f64::from(r.y()) + oy, r.width(), r.height()],
                }))
            })
            .collect()
    }

    /// Whether the compositor has not shown the last frame of the popup, its
    /// levels or its menu yet: where the pointer is then still goes to what was there.
    /// Only asked with glass, which is slow without a graphics card: GTK 4.22,
    /// which has none, never calls a frame complete in which nothing changed.
    fn is_drawing(&self) -> bool {
        let root = &self.ui.root;
        let mut shown: Vec<&gtk::Widget> = vec![root.upcast_ref()];
        shown.extend(self.cascade.iter().map(|level| level.popover.upcast_ref::<gtk::Widget>()));
        let menu = self.ui.menu.upcast_ref::<gtk::Widget>();
        shown.extend(menu.is_visible().then_some(menu));
        self.glass.is_some()
            && root.is_visible()
            && shown.iter().any(|widget| {
                let surface = widget.native().and_then(|native| native.surface());
                let Some(surface) = surface.filter(gdk::Surface::is_mapped) else {
                    return true;
                };
                let clock = surface.frame_clock();
                let last = clock.timings(clock.frame_counter());
                last.is_some_and(|frame| !frame.is_complete())
            })
    }

    fn debug_state(&self) -> serde_json::Value {
        let tree = self.nav.tree();
        let root = &self.ui.root;
        let levels: Vec<serde_json::Value> = (0..=tree.depth())
            .map(|d| {
                let (list, origin) = match d {
                    0 => (self.ui.lists.get(&Tab::Launcher), (0.0, 0.0)),
                    d => match self.cascade.get(d - 1) {
                        Some(l) => (Some(&l.list), popover_origin(root, &l.popover)),
                        None => (None, (0.0, 0.0)),
                    },
                };
                let base: &gtk::Widget = match d {
                    0 => root.upcast_ref(),
                    d => self.cascade[d - 1].popover.upcast_ref(),
                };
                let mut rows = Vec::new();
                let mut shown = Vec::new();
                let mut i = 0;
                while let Some(row) = list.and_then(|l| l.row_at_index(i)) {
                    shown.push(ui::shown_text(&row).unwrap_or_default());
                    let b = row.compute_bounds(base).unwrap_or_else(gtk::graphene::Rect::zero);
                    rows.push(serde_json::json!([
                        f64::from(b.x()) + origin.0,
                        f64::from(b.y()) + origin.1,
                        b.width(),
                        b.height()
                    ]));
                    i += 1;
                }
                let texts: Vec<String> = self
                    .level_entries(d)
                    .unwrap_or_default()
                    .iter()
                    .map(|e| self.entry_text(e, false).0)
                    .collect();
                serde_json::json!({
                    "texts": texts,
                    "shown": shown,
                    "selected": tree.selected(d),
                    "owner": tree.owner(d),
                    "rows": rows,
                })
            })
            .collect();
        let search = self.ui.search.compute_bounds(root).filter(|_| self.ui.search.is_mapped());
        let search = search.map(|b| [b.x(), b.y(), b.width(), b.height()]);
        let accent = adw::StyleManager::default().accent_color_rgba();
        let accent =
            [accent.red(), accent.green(), accent.blue()].map(|c| (c * 255.0).round() as u8);
        serde_json::json!({
            "visible": root.is_visible(),
            // Has the keyboard.
            "focused": root.is_active(),
            // Has the pointer: it is where the pointer is, on the screen.
            "hovered": root.state_flags().contains(gtk::StateFlags::PRELIGHT),
            "size": [root.width(), root.height()],
            // Where the window starts in its surface, inside the shadow.
            "offset": [root.surface_transform().0, root.surface_transform().1],
            "pinned": self.ui.pin.is_active(),
            "tab": ui::page_name(self.nav.tab()),
            // The last tab still fades out, and takes the pointer.
            "fading": self.ui.stack.is_transition_running(),
            "drawing": self.is_drawing(),
            "icons": crate::sys::apps::icons_loaded(),
            "iconTheme": gtk::IconTheme::for_display(&WidgetExt::display(root)).theme_name().as_str(),
            "active": tree.active(),
            "levels": levels,
            "menu": self.ui.menu.is_visible(),
            "menuItems": self.debug_menu_items(),
            "editor": self.debug_editor(),
            // The tab buttons, equal widths in tab order.
            "tabs": self.ui.tab_group.compute_bounds(&self.ui.root).map(|b| {
                serde_json::json!([b.x(), b.y(), b.width(), b.height()])
            }),
            "drag": self.drag.is_some(),
            "drop": self.drop_shown().map(|(list, indicator)| {
                let list = match list {
                    DropList::Launcher(d) => serde_json::json!(d),
                    DropList::Snippets => serde_json::json!("snippets"),
                    DropList::Palette => serde_json::json!("palette"),
                };
                match indicator {
                    Indicator::Line(y) => serde_json::json!({"list": list, "line": y}),
                    Indicator::Into(i) => serde_json::json!({"list": list, "into": i}),
                }
            }),
            "clipboard": self.debug_clipboard(),
            "snippets": self.debug_snippets(),
            "query": self.ui.search.text().to_string(),
            // Until it is gone: the rows below it still move.
            "searchShown": self
                .ui
                .search_bar
                .first_child()
                .and_downcast::<gtk::Revealer>()
                .map(|revealer| revealer.is_child_revealed()),
            "told": ui::told(root),
            "undo": ui::undo_button(root).and_then(|b| b.compute_bounds(root)).map(|b| {
                [b.x(), b.y(), b.width(), b.height()]
            }),
            "undoFocus": ui::undo_button(root).is_some_and(|b| b.has_focus()),
            // In a window of its own while the popup is unpinned.
            "dialog": self.question.upgrade().is_some_and(|question| {
                desktop::is_in_front(&question, root.upcast_ref())
            }),
            // What the page says instead of rows.
            "message": self.ui.lists.get(&self.nav.tab()).and_then(|list| {
                let page = list.first_child().and_downcast::<adw::StatusPage>()?;
                page.is_child_visible().then(|| page.title().to_string())
            }),
            "tabTips": Tab::ALL
                .iter()
                .filter_map(|&t| self.ui.tab_group.toggle_by_name(ui::page_name(t)))
                .map(|t| t.tooltip().to_string())
                .collect::<Vec<_>>(),
            "scrollbar": Scrollbar::ALL
                .iter()
                .find(|s| root.has_css_class(s.css_class()))
                .map(|s| s.id()),
            // The entry, where it is shown.
            "search": search,
            "hints": self.ui.hints.debug_state(root),
            "glass": self.glass.is_some(),
            "accent": accent,
            "dark": adw::StyleManager::default().is_dark(),
            "lightText": ui::is_light(&root.color()),
            "settings": self.settings.as_ref().map(settings::SettingsUi::debug_state),
            "palette": self.debug_palette(),
            "focus": format!("{:?}", self.nav.focus()),
        })
    }

    /// The palette: category, rows and their rectangles (window
    /// coordinates), for e2e tests.
    fn debug_palette(&self) -> serde_json::Value {
        let (Some(state), Some(p)) = (self.nav.palette(), &self.palette) else {
            return serde_json::Value::Null;
        };
        let origin = popover_origin(&self.ui.root, &p.ui.popover);
        let rect = |w: &gtk::Widget| {
            let b = w.compute_bounds(&p.ui.popover).unwrap_or_else(gtk::graphene::Rect::zero);
            serde_json::json!([
                f64::from(b.x()) + origin.0,
                f64::from(b.y()) + origin.1,
                b.width(),
                b.height()
            ])
        };
        let mut rows = Vec::new();
        let mut i = 0;
        while let Some(row) = p.ui.list.row_at_index(i) {
            rows.push(rect(row.upcast_ref()));
            i += 1;
        }
        serde_json::json!({
            "visible": p.ui.popover.is_visible(),
            "category": state.category(),
            "selected": state.selected(),
            "texts": p.items[state.category()].iter().map(|i| &i.name).collect::<Vec<_>>(),
            "rows": rows,
            "tabs": p.ui.tabs.iter().map(|t| rect(t.upcast_ref())).collect::<Vec<_>>(),
            "close": rect(p.ui.close.upcast_ref()),
        })
    }

    /// The item editor: its kind (`edit-url`), fields with their text and
    /// rectangle, and the Save button (window coordinates).
    fn debug_editor(&self) -> serde_json::Value {
        let Some(e) = &self.editor else {
            return serde_json::Value::Null;
        };
        let popover = &e.ui.popover;
        let origin = popover_origin(&self.ui.root, popover);
        let rect = |w: &gtk::Widget| {
            let b = w.compute_bounds(popover).unwrap_or_else(gtk::graphene::Rect::zero);
            serde_json::json!([
                f64::from(b.x()) + origin.0,
                f64::from(b.y()) + origin.1,
                b.width(),
                b.height()
            ])
        };
        let fields: serde_json::Map<String, serde_json::Value> =
            e.ui.fields
                .iter()
                .filter(|(_, w)| w.is_visible())
                .map(|(name, w)| {
                    let value = serde_json::json!({
                        "text": EditorUi::text(w),
                        "rect": rect(w),
                        "focus": w.has_focus() || w.focus_child().is_some(),
                    });
                    ((*name).to_string(), value)
                })
                .collect();
        serde_json::json!({
            "name": e.name,
            "visible": popover.is_visible(),
            "fields": fields,
            "save": rect(e.ui.save.upcast_ref()),
            "browse": e.ui.browse.as_ref().map(|b| rect(b.upcast_ref())),
            "valid": e.ui.save.is_sensitive(),
        })
    }

    /// Snippets tab rows: texts and rectangles (window coordinates).
    fn debug_snippets(&self) -> serde_json::Value {
        let text = |i: usize| self.snippets.items.get(i).map(|s| s.value.as_str());
        self.debug_list(Tab::Snippets, &text)
    }

    /// Rows of the Clipboard tab, like [`Self::debug_snippets`].
    fn debug_clipboard(&self) -> serde_json::Value {
        let text = |i: usize| self.history.items.get(i).map(|c| c.text.as_str());
        self.debug_list(Tab::Clipboard, &text)
    }

    /// Texts (`text` of the stored item) and rectangles of a flat tab's rows.
    fn debug_list<'a>(
        &self,
        tab: Tab,
        text: &dyn Fn(usize) -> Option<&'a str>,
    ) -> serde_json::Value {
        let Some(list) = self.ui.lists.get(&tab) else {
            return serde_json::Value::Null;
        };
        let visible = self.tabs.get(&tab).map(|d| d.visible.clone()).unwrap_or_default();
        let texts: Vec<&str> = visible.iter().filter_map(|&i| text(i)).collect();
        let list_rows: Vec<gtk::ListBoxRow> = (0..).map_while(|i| list.row_at_index(i)).collect();
        let shown: Vec<String> = list_rows.iter().filter_map(ui::shown_text).collect();
        let rows: Vec<serde_json::Value> = list_rows
            .iter()
            .map(|row| {
                let b = row.compute_bounds(&self.ui.root).unwrap_or_else(gtk::graphene::Rect::zero);
                serde_json::json!([b.x(), b.y(), b.width(), b.height()])
            })
            .collect();
        let selected = self.nav.selected();
        serde_json::json!({"texts": texts, "shown": shown, "rows": rows, "selected": selected})
    }

    /// Label and tooltip of a Launcher row.
    fn entry_text(&self, entry: &Entry, searching: bool) -> (String, String) {
        let src = self.sources();
        let app_text = |a: usize| {
            self.app_meta
                .get(a)
                .map_or_else(Default::default, |app| (app.name.clone(), app.description.clone()))
        };
        match entry {
            Entry::Node(path) => {
                let name = src.node_name(path).unwrap_or_default().to_string();
                let tip = match entry::node_at(&self.launcher.nodes, path).map(|n| &n.kind) {
                    _ if searching => src.breadcrumb(path),
                    Some(NodeKind::Command(c)) => c.command.clone(),
                    Some(NodeKind::File { path, .. } | NodeKind::Directory { path, .. }) => {
                        path.clone()
                    },
                    Some(NodeKind::Url { url, .. }) => url.clone(),
                    Some(NodeKind::App { .. }) => {
                        src.app_at(path).map(|a| app_text(a).1).unwrap_or_default()
                    },
                    _ => name.clone(),
                };
                (name, tip)
            },
            Entry::Category(c) => (c.label().to_string(), c.label().to_string()),
            Entry::Power(p) => (p.label().to_string(), p.label().to_string()),
            Entry::Recent { file, .. } => (file.name.clone(), file.path.clone()),
            Entry::App(a) => app_text(*a),
            Entry::Listed { path, .. } => (places::base_name(path), path.clone()),
            Entry::OpenDir(path) => {
                (crate::i18n::t("main.rows.openThisFolder").to_string(), path.clone())
            },
            Entry::More { dir, hidden } => (
                crate::i18n::t("main.rows.more").replace("{n}", &hidden.to_string()),
                dir.clone(),
            ),
            Entry::Gap => Default::default(),
        }
    }
}

/// Icon of a file's content type, guessed from its name.
fn file_icon(path: &str) -> gio::Icon {
    let (content_type, _) = gio::content_type_guess(Some(path), None);
    gio::content_type_get_icon(&content_type)
}

/// An icon by theme name, or from a file for a path.
fn named_icon(icon: &str, home: &std::path::Path) -> gio::Icon {
    match places::icon_file(icon, home) {
        Some(path) => gio::FileIcon::new(&gio::File::for_path(path)).upcast(),
        None => gio::ThemedIcon::new(icon).upcast(),
    }
}

/// Sends hover and leave messages for the rows of Launcher level `depth`.
fn track_pointer(list: &gtk::ListBox, depth: usize, tx: &Sender) {
    let motion = gtk::EventControllerMotion::new();
    let last = std::rc::Rc::new(std::cell::Cell::new(-1));
    let (t, l, lb) = (tx.clone(), last.clone(), list.clone());
    let on_move = move |y: f64| {
        let index = lb.row_at_y(y as i32).map_or(-1, |r| r.index());
        if index >= 0 && index != l.get() {
            send(&t, Msg::TreeHover(depth, index as usize));
        }
        l.set(index);
    };
    let enter = on_move.clone();
    motion.connect_enter(move |_, _, y| enter(y));
    motion.connect_motion(move |_, _, y| on_move(y));
    let t = tx.clone();
    motion.connect_leave(move |_| {
        last.set(-1);
        send(&t, Msg::TreeLeave(depth));
    });
    list.add_controller(motion);
}

fn build_ui(app: &adw::Application, tx: &Sender, theme: &ThemeConfig) -> Ui {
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
            .child(&ui::with_drop_line(&listbox))
            .build();
        stack.add_named(&scrolled, Some(ui::page_name(tab)));

        let (title, icon) = ui::tab_label(tab);
        tab_group.add(
            adw::Toggle::builder()
                .name(ui::page_name(tab))
                .icon_name(icon)
                .tooltip(title)
                .build(),
        );
    }
    let t = tx.clone();
    tab_group.connect_active_name_notify(move |g| {
        let name = g.active_name();
        if let Some(tab) = Tab::ALL.into_iter().find(|t| Some(ui::page_name(*t)) == name.as_deref())
        {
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
    let hints = ui::KeyHints::new();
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
        .content(&ui::toast_overlay(&toolbar))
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
    root.insert_action_group(ui::ROW_ACTIONS, Some(&row_actions(tx)));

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
        // The button of `ui::offer_undo`.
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
        if in_popup && !in_search && ui::is_ctrl(state) && matches!(key, gdk::Key::z | gdk::Key::Z)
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
            stack_k.visible_child_name().as_deref() == Some(ui::page_name(Tab::Clipboard));
        let mapped = if on_list && ui::is_space(key, state) {
            // GTK would start the row of the tab, also with the palette or a
            // deeper level open.
            Some(Key::Enter)
        } else {
            ui::map_key(key, state).filter(|k| *k != Key::AddSnippet || on_clipboard)
        };
        let Some(k) = mapped else {
            let starts = in_popup && !in_search && ui::starts_search(key, state);
            // Also Home or Ctrl+V, for the entry that is seen.
            let edits = on_list && search_bar_k.is_search_mode();
            return if appearing || starts || edits {
                type_there()
            } else if on_list && ui::moves_selection(key) {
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

/// Context menu actions (see [`ui::menu_model`]); each takes the row's
/// `(depth, index)`.
fn row_actions(tx: &Sender) -> gio::SimpleActionGroup {
    let group = gio::SimpleActionGroup::new();
    // Both deletes share one action, which runs the tab's delete.
    for item in MenuItem::ALL.into_iter().filter(|i| *i != MenuItem::DeleteFromHistory) {
        let (name, _) = ui::menu_action(item);
        let action = gio::SimpleAction::new(name, Some(&<(i32, i32)>::static_variant_type()));
        let t = tx.clone();
        action.connect_activate(move |_, v| {
            if let Some((depth, index)) = v.and_then(|v| v.get::<(i32, i32)>()) {
                send(&t, Msg::RowAction(item, depth.max(0) as usize, index.max(0) as usize));
            }
        });
        group.add_action(&action);
    }
    group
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
        drop_target(&listbox, DropList::Launcher(0), tx, drop_ok);
    } else {
        listbox.connect_row_activated(move |_, row| send(&t, Msg::Activate(row.index() as usize)));
        if tab == Tab::Snippets {
            drop_target(&listbox, DropList::Snippets, tx, drop_ok);
        }
    }
    open_menu_on_press(&listbox, 0, tx);
    listbox
}

/// How `spot` is shown in `list` of `len` rows: a line between rows, or
/// the folder row (the empty-level row for an empty level).
fn indicator(list: &gtk::ListBox, spot: Spot, len: usize) -> Option<Indicator> {
    match (spot, spot.line(len)) {
        (Spot::Into(i), _) => Some(Indicator::Into(i)),
        (_, Some(line)) => ui::row_edge(list, line.row, line.below).map(Indicator::Line),
        (_, None) => Some(Indicator::Into(0)),
    }
}

/// Lets row `index` of `list` be dragged while pinned (organize mode).
fn drag_source(
    row: &gtk::ListBoxRow,
    list: DropList,
    index: usize,
    tx: &Sender,
    pin: &gtk::ToggleButton,
) {
    let (t, e, pin) = (tx.clone(), tx.clone(), pin.clone());
    ui::drag_source(
        row,
        move || pin.is_active(),
        move || send(&t, Msg::DragBegin(list, index)),
        move || send(&e, Msg::DragEnd),
    );
}

/// Takes row drags over `list`.
fn drop_target(list_box: &gtk::ListBox, list: DropList, tx: &Sender, ok: &Rc<Cell<bool>>) {
    let (m, l, d) = (tx.clone(), tx.clone(), tx.clone());
    ui::drop_target(
        list_box,
        ok.clone(),
        move |hit, external| send(&m, Msg::DragMotion(list, hit, external)),
        move || send(&l, Msg::DragLeave(list)),
        move |hit, uris| send(&d, Msg::Drop(list, hit, uris)),
    );
}

/// Opens the context menu of the row under a right click, or a finger that
/// stays, on `list` (Launcher level `depth`); below the rows, of the space after
/// them.
fn open_menu_on_press(list: &gtk::ListBox, depth: usize, tx: &Sender) {
    let t = tx.clone();
    let lb = list.clone();
    let open_at = Rc::new(move |x: f64, y: f64| {
        let t = t.clone();
        let open = move |lb: &gtk::ListBox| {
            let index = lb.row_at_y(y as i32).map_or_else(
                || (0..).take_while(|&i| lb.row_at_index(i).is_some()).count(),
                |r| r.index() as usize,
            );
            send(&t, Msg::OpenMenu(depth, index, Some(ui::MenuAnchor { x, y })));
        };
        if has_places(&lb) {
            return open(&lb);
        }
        // A list that was just filled again: every place would be below its rows.
        lb.add_tick_callback(move |lb, _| {
            let lb = lb.downcast_ref::<gtk::ListBox>().expect("the list");
            if !has_places(lb) {
                return glib::ControlFlow::Continue;
            }
            open(lb);
            glib::ControlFlow::Break
        });
    });
    let right_click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
    let open = open_at.clone();
    right_click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        open(x, y);
    });
    list.add_controller(right_click);
    let long_press = gtk::GestureLongPress::builder().touch_only(true).build();
    long_press.connect_pressed(move |gesture, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        open_at(x, y);
    });
    list.add_controller(long_press);
}

/// Starts `command args.. [extra]` without a shell; `false` if it could not
/// start. GSubprocess reaps the child, so no zombies are left behind.
fn spawn(command: &str, args: &[String], extra: Option<&str>) -> bool {
    let mut argv: Vec<&std::ffi::OsStr> = vec![command.as_ref()];
    argv.extend(args.iter().map(std::ffi::OsStr::new));
    argv.extend(extra.map(std::ffi::OsStr::new));
    if debug_keys() {
        eprintln!("DEBUG spawn {argv:?}");
    }
    let launcher = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
    if dev_sandbox() {
        for var in SANDBOX_VARS {
            launcher.unsetenv(var);
        }
    }
    match launcher.spawn(&argv) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("Failed to start {command}: {e}");
            false
        },
    }
}

/// Development aid: `UTI_DEBUG_KEYS` logs keys, messages and window commands.
fn debug_keys() -> bool {
    std::env::var_os("UTI_DEBUG_KEYS").is_some()
}

/// XDG variables `app/run-dev.sh` points at its sandbox.
const SANDBOX_VARS: [&str; 2] = ["XDG_CONFIG_HOME", "XDG_DATA_HOME"];

/// Whether the app runs from `app/run-dev.sh`; launched apps then get the
/// session's XDG directories back instead of the sandbox.
fn dev_sandbox() -> bool {
    std::env::var_os("UTI_DEV_SANDBOX").is_some()
}

/// Opens the Updates page of GNOME Software, which installs uti updates from
/// the COPR repository; falls back to the GitHub Releases page without it.
pub fn open_software_updates(parent: &adw::ApplicationWindow) {
    if !spawn("gnome-software", &["--mode=updates".to_string()], None) {
        open_uri(parent, RELEASES_URL);
    }
}

/// Opens `uri` in the default handler.
///
/// The parent is passed only while it is mapped: exporting a hidden surface
/// (xdg-foreign, used for the portal) is a Wayland protocol error that makes
/// Mutter disconnect the app.
fn open_uri(parent: &adw::ApplicationWindow, uri: &'static str) {
    if crate::sys::dry_open(uri) {
        return;
    }
    let window = parent.clone();
    let parent = parent.is_mapped().then_some(parent);
    gtk::UriLauncher::new(uri).launch(parent, None::<&gio::Cancellable>, move |r| {
        if let Err(e) = r {
            ui::not_opened(&window, uri, &e);
        }
    });
}

/// The window height, trimmed so the list ends on a row boundary instead of
/// showing half of the next row above the footer. Row height depends on the
/// theme and font, so it is measured rather than hard-coded; `None` with too few
/// rows to do so.
fn fit_to_rows(
    root: &adw::ApplicationWindow,
    lists: &HashMap<Tab, gtk::ListBox>,
    tab: Tab,
) -> Option<i32> {
    // Not one of another tab, which may have other rows.
    let listbox = lists.get(&tab).filter(|list| list.is_mapped())?;
    // Two rows are needed to know the pitch.
    // In the parent's coordinates, which count the padding of the list.
    let parent = listbox.parent()?;
    let a = listbox.row_at_index(0)?.compute_bounds(&parent)?;
    let b = listbox.row_at_index(1)?.compute_bounds(&parent)?;
    let scrolled = listbox.ancestor(gtk::ScrolledWindow::static_type())?;
    let top = f64::from(a.y());
    let pitch = f64::from(b.y() - a.y());
    let gap = pitch - f64::from(a.height());
    let viewport = f64::from(scrolled.height());
    if pitch <= 0.0 || viewport <= 0.0 {
        return None;
    }
    // Same padding below the last full row as above the first one.
    let rows = ((viewport - 2.0 * top + gap) / pitch).floor().max(1.0);
    let fitted = 2.0 * top + rows * pitch - gap;
    let excess = (viewport - fitted).round() as i32;
    Some(root.height() - excess.max(0))
}

/// Origin of `popover` in `root` widget coordinates (popup positions are
/// relative to the parent's surface).
fn popover_origin(root: &adw::ApplicationWindow, popover: &gtk::Popover) -> (f64, f64) {
    let (mut x, mut y) = popover.surface_transform();
    let mut native: Option<gtk::Native> = Some(popover.clone().upcast());
    while let Some(n) =
        native.filter(|n| n.upcast_ref::<gtk::Widget>() != root.upcast_ref::<gtk::Widget>())
    {
        if let Some(popup) = n.surface().and_downcast::<gdk::Popup>() {
            x += f64::from(popup.position_x());
            y += f64::from(popup.position_y());
        }
        native = n.upcast_ref::<gtk::Widget>().parent().and_then(|w| w.native());
    }
    let (rx, ry) = root.surface_transform();
    (x - rx, y - ry)
}

/// How long a debug snapshot waits for the window to look as it did before.
const SNAPSHOT_SETTLE: std::time::Duration = std::time::Duration::from_millis(200);

/// Development aid: with `UTI_DEBUG_SNAPSHOT=<file.png>`, renders the window
/// and the given popovers (separate surfaces) to one PNG, as soon as two
/// pictures in a row are the same: nothing moves any more.
fn debug_snapshot(root: &adw::ApplicationWindow, popovers: &[gtk::Popover]) {
    static LATEST: AtomicU32 = AtomicU32::new(0);
    let Some(path) = std::env::var_os("UTI_DEBUG_SNAPSHOT").map(std::path::PathBuf::from) else {
        return;
    };
    // One that is still waiting would write the picture asked for before.
    let id = LATEST.fetch_add(1, Ordering::Relaxed) + 1;
    // Always the same picture: a blinking caret is there or not.
    root.settings().set_gtk_cursor_blink(false);
    let root = root.clone();
    let popovers = popovers.to_vec();
    let mut last = None;
    let mut tries = 0;
    glib::timeout_add_local(SNAPSHOT_SETTLE, move || {
        if LATEST.load(Ordering::Relaxed) != id {
            return glib::ControlFlow::Break;
        }
        let now = render(&root, &popovers);
        tries += 1;
        if tries < 20 && (now.is_none() || now != last) {
            last = now;
            return glib::ControlFlow::Continue;
        }
        missing_icons(root.upcast_ref());
        popovers.iter().for_each(|popover| missing_icons(popover.upcast_ref()));
        // Written whole, then renamed: scripts wait for the file.
        let tmp = path.with_extension("tmp");
        let written =
            now.map(|png| std::fs::write(&tmp, &png).and_then(|()| std::fs::rename(&tmp, &path)));
        if !matches!(written, Some(Ok(()))) {
            eprintln!("Snapshot failed: {written:?}");
        }
        glib::ControlFlow::Break
    });
}

/// Development aid: tells of each symbolic icon shown in `widget` that neither uti
/// nor the icon theme has. GTK draws a sign for it, and says nothing. Others are
/// those of apps and files, which the system may lack.
fn missing_icons(widget: &gtk::Widget) {
    if !widget.is_mapped() {
        return;
    }
    if let Some(image) = widget.downcast_ref::<gtk::Image>() {
        let names = match image.gicon().and_downcast::<gio::ThemedIcon>() {
            Some(icon) => icon.names(),
            None => image.icon_name().into_iter().collect(),
        };
        let theme = gtk::IconTheme::for_display(&image.display());
        let own = names.first().is_some_and(|name| name.ends_with("-symbolic"));
        if own && !names.iter().any(|name| theme.has_icon(name)) {
            eprintln!("Missing icon: {names:?}");
        }
        // GIO adds each name without "-symbolic".
        let own = |name: &&glib::GString| name.starts_with("uti-") && name.ends_with("-symbolic");
        for name in names.iter().filter(own) {
            let mirrored = format!("{name}-rtl");
            if theme.has_icon(&mirrored["uti-".len()..]) && !theme.has_icon(&mirrored) {
                eprintln!("Missing icon: {mirrored}");
            }
        }
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        missing_icons(&widget);
        child = widget.next_sibling();
    }
}

/// Development aid: writes the picture `path` to `<path>.rgba` for a check of
/// its colors: width and height (32 bits, little endian), then the pixels.
fn decode(path: &str) {
    let written = gdk::Texture::from_filename(path).map(|texture| {
        let mut downloader = gdk::TextureDownloader::new(&texture);
        downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
        let (pixels, stride) = downloader.download_bytes();
        let (width, height) = (texture.width(), texture.height());
        let mut out = [width.to_le_bytes(), height.to_le_bytes()].concat();
        for line in pixels.chunks(stride) {
            out.extend(&line[..width as usize * 4]);
        }
        // Written whole, then renamed: scripts wait for the file.
        let tmp = format!("{path}.tmp");
        std::fs::write(&tmp, out).and_then(|()| std::fs::rename(&tmp, format!("{path}.rgba")))
    });
    if !matches!(written, Ok(Ok(()))) {
        eprintln!("Not decoded: {path}: {written:?}");
    }
}

/// The window and the visible ones of `popovers` as a PNG.
fn render(root: &adw::ApplicationWindow, popovers: &[gtk::Popover]) -> Option<glib::Bytes> {
    let snapshot = gtk::Snapshot::new();
    let at = |w: &gtk::Widget, (x, y): (f64, f64)| {
        snapshot.save();
        snapshot.translate(&gtk::graphene::Point::new(x as f32, y as f32));
        gtk::WidgetPaintable::new(Some(w)).snapshot(
            &snapshot,
            f64::from(w.width()),
            f64::from(w.height()),
        );
        snapshot.restore();
    };
    at(root.upcast_ref(), (0.0, 0.0));
    for popover in popovers.iter().filter(|p| p.is_visible()) {
        at(popover.upcast_ref(), popover_origin(root, popover));
    }
    let node = snapshot.to_node()?;
    Some(root.renderer()?.render_texture(&node, None).save_to_png_bytes())
}

/// Development aid: does what a script writes to file `path`, one action per
/// line (`name` or `name<TAB>parameter`), and removes the file. For Windows,
/// which has no D-Bus to call the actions through.
fn watch_commands(app: &adw::Application, path: std::path::PathBuf) {
    let app = app.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(10), move || {
        // Not there, or still being written.
        let Ok(commands) = std::fs::read_to_string(&path) else {
            return glib::ControlFlow::Continue;
        };
        if std::fs::remove_file(&path).is_ok() {
            for command in commands.lines() {
                let (name, parameter) =
                    command.split_once('\t').map_or((command, None), |(n, p)| (n, Some(p)));
                app.activate_action(
                    name,
                    parameter.map(glib::prelude::ToVariant::to_variant).as_ref(),
                );
            }
        }
        glib::ControlFlow::Continue
    });
}

/// An action name and the message it sends.
type ActionSpec = (&'static str, fn() -> Msg);

/// Registers the GActions the extension's panel menu invokes via
/// `org.freedesktop.Application.ActivateAction`.
fn register_actions(app: &adw::Application, tx: &Sender) {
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
    if std::env::var_os("UTI_DEBUG_KEYS").is_some() {
        // Development aid: inject navigation keys over D-Bus, e.g.
        // ActivateAction debug-key [<"right">] {}
        let action = gio::SimpleAction::new("debug-key", Some(glib::VariantTy::STRING));
        let t = tx.clone();
        action.connect_activate(move |_, v| {
            let key = match v.and_then(|v| v.get::<String>()).as_deref() {
                Some("up") => Key::Up,
                Some("down") => Key::Down,
                Some("left") => Key::Left,
                Some("right") => Key::Right,
                Some("enter") => Key::Enter,
                Some("escape") => Key::Escape,
                Some("s") => Key::AddSnippet,
                Some("menu") => Key::Menu,
                Some("delete") => Key::Delete,
                Some("f2") => Key::Rename,
                // As when the system has removed a recent file, which takes
                // a moment too short to do anything in.
                Some("refresh-launcher") => return send(&t, Msg::LauncherRefresh),
                // Every change is drawn at once, until uti ends: a slow machine
                // gives no frames for a while, and a picture taken then shows a
                // color on its way to another one.
                Some("still") => {
                    if let Some(settings) = gtk::Settings::default() {
                        settings.set_gtk_enable_animations(false);
                    }
                    return;
                },
                // The Settings window's close button.
                Some("close-settings") => return send(&t, Msg::DebugSetting("close".into())),
                Some("snap-settings") => return send(&t, Msg::DebugSnapshotSettings),
                Some(key) if key.starts_with("decode:") => return decode(&key["decode:".len()..]),
                // Anything else: `UTI_DEBUG_SNAPSHOT` with open popovers.
                _ => return send(&t, Msg::DebugSnapshot),
            };
            send(&t, Msg::Key(key));
        });
        app.add_action(&action);
        let action = gio::SimpleAction::new("debug-state", Some(glib::VariantTy::STRING));
        let t = tx.clone();
        action.connect_activate(move |_, v| {
            if let Some(path) = v.and_then(|v| v.get::<String>()) {
                send(&t, Msg::DebugState(path));
            }
        });
        app.add_action(&action);
        let action = gio::SimpleAction::new("debug-setting", Some(glib::VariantTy::STRING));
        let t = tx.clone();
        action.connect_activate(move |_, v| {
            if let Some(change) = v.and_then(|v| v.get::<String>()) {
                send(&t, Msg::DebugSetting(change));
            }
        });
        app.add_action(&action);
    }
    if let Some(path) = std::env::var_os("UTI_DEBUG_COMMANDS") {
        watch_commands(app, path.into());
    }
    for (name, make) in actions {
        let action = gio::SimpleAction::new(name, None);
        let t = tx.clone();
        action.connect_activate(move |_, _| send(&t, make()));
        app.add_action(&action);
    }
}
