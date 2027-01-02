//! Development aid: what the checks of `e2e/` see and do (`UTI_DEBUG_*`)

use std::sync::atomic::{AtomicU32, Ordering};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::drag::{DropList, Indicator};
use super::{menu, page_name, rows, undo};
use crate::app::{send, App, Msg, Sender};
use crate::desktop;
use crate::state::list::{Key, Tab};
use crate::state::menu::MenuItem;
use crate::state::scrollbar::Scrollbar;
use crate::state::settings::SettingsPage;
use crate::ui::main_window::item_form::EditorUi;
use crate::ui::{notice, settings};

/// Origin of `popover` in `root` widget coordinates (popup positions are
/// relative to the parent's surface).
pub fn popover_origin(root: &adw::ApplicationWindow, popover: &gtk::Popover) -> (f64, f64) {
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
pub fn debug_snapshot(root: &adw::ApplicationWindow, popovers: &[gtk::Popover]) {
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

/// Whether `color` is nearer to white than to black, for e2e tests.
fn is_light(color: &gtk::gdk::RGBA) -> bool {
    color.red() + color.green() + color.blue() > 1.5
}

/// Development aid: registers the actions of the checks, and reads those of `UTI_DEBUG_COMMANDS`.
pub fn register_debug_actions(app: &adw::Application, tx: &Sender) {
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
}

impl App {
    /// Development aid: a picture of the window with what is open in it.
    pub fn snapshot_popovers(&self) {
        let mut popovers: Vec<gtk::Popover> =
            self.cascade.iter().map(|l| l.popover.clone()).collect();
        if self.ui.menu.is_visible() {
            popovers.push(self.ui.menu.clone().upcast());
        }
        popovers.extend(self.palette.as_ref().map(|p| p.ui.popover.clone()));
        popovers.extend(self.editor.as_ref().map(|e| e.ui.popover.clone()));
        debug_snapshot(&self.ui.root, &popovers);
    }

    /// Development aid: see [`Msg::DebugSetting`].
    pub fn debug_setting(&self, change: &str) {
        if change == "close" {
            if let Some(ui) = &self.settings {
                ui.window.close();
            }
            return;
        }
        let (title, value) = change.split_once('=').unwrap_or((change, ""));
        let undo = || undo::undo_button(&self.ui.root).is_some_and(|b| b.grab_focus());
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
    }

    /// Development aid: writes [`App::debug_state`] to `path`.
    pub fn write_state(&self, path: &str) {
        // Written whole, then renamed: readers poll for the file.
        let tmp = format!("{path}.tmp");
        let written = std::fs::write(&tmp, self.debug_state().to_string())
            .and_then(|()| std::fs::rename(&tmp, path));
        if let Err(e) = written {
            eprintln!("Debug state failed: {e}");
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
                        .map(|i| menu::menu_action(i).0),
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
                    shown.push(rows::shown_text(&row).unwrap_or_default());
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
            "tab": page_name(self.nav.tab()),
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
            "told": notice::told(root),
            "undo": undo::undo_button(root).and_then(|b| b.compute_bounds(root)).map(|b| {
                [b.x(), b.y(), b.width(), b.height()]
            }),
            "undoFocus": undo::undo_button(root).is_some_and(|b| b.has_focus()),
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
                .filter_map(|&t| self.ui.tab_group.toggle_by_name(page_name(t)))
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
            "lightText": is_light(&root.color()),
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
        let shown: Vec<String> = list_rows.iter().filter_map(rows::shown_text).collect();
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
}
