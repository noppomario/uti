//! Wayland compositors with the layer shell (KDE Plasma, wlroots, Hyprland,
//! COSMIC): what the GNOME extension does there, done with protocols
//!
//! The popup is a layer-shell surface on the overlay layer (gtk4-layer-shell):
//! above other windows, off task lists, and placed by margins from a monitor
//! corner. The clipboard is watched over data control on a connection of its
//! own (`clipboard.rs`), the panel menu is a StatusNotifierItem (`tray.rs`),
//! and double Ctrl and the mouse triggers come from uti-daemon as on GNOME.
//! Wayland has no global pointer position: a [`CursorLocator`] asks the
//! compositor where there is one (KWin, `kwin.rs`; Hyprland, `hyprland.rs`);
//! elsewhere (Sway and other wlroots compositors, COSMIC) the popup opens at
//! the center of the active monitor.

mod catcher;
mod clipboard;
mod hyprland;
mod kwin;
mod omarchy;
mod tray;

use std::cell::Cell;
use std::rc::Rc;

use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use super::daemon::Daemon;
use super::{Desktop, DesktopEvent};
use crate::state::place::{layer_margins, Rect};

/// Where the pointer is, in the compositor's logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
    /// Whether the topmost window under the pointer is the desktop.
    pub on_desktop: bool,
}

/// Receives the pointer, or `None` if the compositor did not tell.
pub type PointerReply = Box<dyn FnOnce(Option<Pointer>)>;

/// A compositor-specific way to find the pointer.
pub trait CursorLocator {
    /// Finds the pointer and calls `reply` on the main thread.
    fn locate(&self, reply: PointerReply);
}

/// Whether to use this desktop: a compositor with the layer shell that is
/// not GNOME (whose extension does more, and Mutter has no layer shell).
pub fn wanted(current_desktop: &str, layer_shell: bool) -> bool {
    layer_shell && !desktops(current_desktop).any(|d| d.eq_ignore_ascii_case("GNOME"))
}

/// Whether KWin runs the session.
fn is_kde(current_desktop: &str) -> bool {
    desktops(current_desktop).any(|d| d.eq_ignore_ascii_case("KDE"))
}

/// The entries of `XDG_CURRENT_DESKTOP` (colon-separated).
fn desktops(current_desktop: &str) -> impl Iterator<Item = &str> {
    current_desktop.split(':').filter(|d| !d.is_empty())
}

/// `XDG_CURRENT_DESKTOP`, empty if unset.
pub fn current_desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
}

/// Keyboard interactivity of the shown popup.
///
/// KWin keeps an on-demand surface focused until a click elsewhere, which
/// hides the popup as on GNOME. Sway (1.11) drops an on-demand surface's
/// focus whenever it rearranges layers, so elsewhere the unpinned popup
/// holds the keyboard exclusively (clicks outside go to `catcher.rs`), and a
/// pinned one lets other windows type.
fn keyboard_when_shown(kwin: bool, pinned: bool) -> KeyboardMode {
    if kwin || pinned {
        KeyboardMode::OnDemand
    } else {
        KeyboardMode::Exclusive
    }
}

/// The layer-shell desktop.
pub struct Wayland {
    daemon: Option<Daemon>,
    locator: Option<Box<dyn CursorLocator>>,
    /// Pointer position of the current show.
    pointer: Rc<Cell<Option<(i32, i32)>>>,
    /// Whether KWin runs the session.
    kwin: bool,
    pinned: Rc<Cell<bool>>,
    /// Reports clicks outside the unpinned popup (not on KWin).
    catcher: Option<catcher::Catcher>,
    _tray: Option<tray::Tray>,
    _theme: Option<omarchy::Theme>,
}

impl Wayland {
    /// Connects to the daemon, serves the tray icon, starts the clipboard
    /// watch, picks the compositor's pointer locator and follows the
    /// Omarchy accent color.
    pub fn connect(
        app: &adw::Application,
        events: impl Fn(DesktopEvent) + Clone + 'static,
    ) -> Self {
        let conn = app.dbus_connection();
        if conn.is_none() {
            eprintln!("No D-Bus connection: double Ctrl, tray icon and pointer position disabled");
        }
        let (tx, rx) = async_channel::unbounded();
        let e = events.clone();
        glib::spawn_future_local(async move {
            while let Ok(event) = rx.recv().await {
                e(event);
            }
        });
        clipboard::watch(move |event| {
            let _ = tx.try_send(event);
        });
        let kwin = is_kde(&current_desktop());
        let locator: Option<Box<dyn CursorLocator>> = match &conn {
            Some(c) if kwin => {
                kwin::KWin::connect(c).map(|k| Box::new(k) as Box<dyn CursorLocator>)
            },
            _ => hyprland::Hyprland::connect().map(|h| Box::new(h) as Box<dyn CursorLocator>),
        };
        Self {
            daemon: conn.as_ref().map(|c| Daemon::connect(c, events.clone())),
            catcher: (!kwin).then(|| {
                let events = events.clone();
                catcher::Catcher::new(move || events(DesktopEvent::ShellPressed))
            }),
            _tray: conn.as_ref().and_then(|c| tray::Tray::start(c, events)),
            locator,
            pointer: Rc::default(),
            kwin,
            pinned: Rc::default(),
            _theme: omarchy::Theme::follow(),
        }
    }
}

/// The monitor under `pointer` and its geometry.
fn monitor_at(window: &gtk::Window, pointer: (i32, i32)) -> Option<(gdk::Monitor, Rect)> {
    let monitors = gtk::prelude::WidgetExt::display(window).monitors();
    (0..monitors.n_items())
        .filter_map(|i| monitors.item(i)?.downcast::<gdk::Monitor>().ok())
        .map(|m| {
            let g = m.geometry();
            let rect = Rect {
                left: g.x(),
                top: g.y(),
                right: g.x() + g.width(),
                bottom: g.y() + g.height(),
            };
            (m, rect)
        })
        .find(|(_, r)| {
            (r.left..r.right).contains(&pointer.0) && (r.top..r.bottom).contains(&pointer.1)
        })
}

/// Anchors `window` so it opens at `pointer`, or centers it on the
/// compositor's choice of monitor without one.
fn place(window: &gtk::Window, pointer: Option<(i32, i32)>) {
    let target = pointer.and_then(|p| Some((p, monitor_at(window, p)?)));
    let Some((pointer, (monitor, area))) = target else {
        for edge in [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom] {
            window.set_anchor(edge, false);
        }
        window.set_monitor(None);
        return;
    };
    let (mut width, mut height) = (window.width(), window.height());
    if width <= 0 || height <= 0 {
        (width, height) = window.default_size();
    }
    let (sx, sy) = window.surface().map_or((0.0, 0.0), |_| window.surface_transform());
    let shadow = (sx.round() as i32, sy.round() as i32);
    let (left, top) = layer_margins(pointer, (width, height), shadow, area);
    window.set_monitor(Some(&monitor));
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Right, false);
    window.set_anchor(Edge::Bottom, false);
    window.set_margin(Edge::Left, left);
    window.set_margin(Edge::Top, top);
}

impl Desktop for Wayland {
    fn init_window(&self, window: &gtk::Window) {
        window.init_layer_shell();
        window.add_css_class("uti-layer");
        window.set_namespace(Some("uti"));
        window.set_layer(Layer::Overlay);
        // Other surfaces' exclusive zones (panels) would shift the margins.
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        if let Some(catcher) = &self.catcher {
            catcher.watch(window);
        }
    }

    fn position_at_pointer(&self, ready: Box<dyn FnOnce()>) {
        let Some(locator) = &self.locator else {
            self.pointer.set(None);
            ready();
            return;
        };
        let pointer = self.pointer.clone();
        locator.locate(Box::new(move |p| {
            pointer.set(p.map(|p| (p.x, p.y)));
            ready();
        }));
    }

    fn present(&self, window: &gtk::Window) {
        place(window, self.pointer.get());
        // Mapped without keyboard interactivity, then with it: KWin focuses a
        // layer surface when it starts accepting focus, Sway when an
        // exclusive one appears. One already shown (left + right click moves
        // it) keeps its focus: losing it would hide the popup.
        if !window.is_visible() {
            window.set_keyboard_mode(KeyboardMode::None);
        }
        if let Some(catcher) = self.catcher.as_ref().filter(|_| !self.pinned.get()) {
            catcher.show(window);
        }
        window.present();
        let (w, pointer) = (window.clone(), self.pointer.get());
        let (kwin, pinned) = (self.kwin, self.pinned.clone());
        glib::idle_add_local_once(move || {
            // Once laid out, the size may differ from the first guess.
            place(&w, pointer);
            // Read now: opening the item palette pins right after showing.
            w.set_keyboard_mode(keyboard_when_shown(kwin, pinned.get()));
        });
    }

    /// Sway takes the focus from an exclusive surface and gives it back on
    /// every click, also on one in the popup's own Launcher levels: only a
    /// click elsewhere leaves uti.
    fn left(&self, window: &gtk::Window) -> bool {
        if keyboard_when_shown(self.kwin, self.pinned.get()) != KeyboardMode::Exclusive {
            return true;
        }
        let pointer = gtk::prelude::WidgetExt::display(window)
            .default_seat()
            .and_then(|seat| seat.pointer());
        pointer.is_none_or(|p| p.surface_at_position().0.is_none())
    }

    fn pointer_on_desktop(&self, reply: Box<dyn FnOnce(bool)>) {
        match &self.locator {
            Some(locator) => {
                locator.locate(Box::new(move |p| reply(p.is_some_and(|p| p.on_desktop))));
            },
            None => reply(false),
        }
    }

    fn hidden(&self, _window: &gtk::Window) {
        if let Some(catcher) = &self.catcher {
            catcher.hide();
        }
    }

    /// The overlay layer is always above other windows; pinning only lets
    /// other windows take the keyboard.
    fn set_above(&self, window: &gtk::Window, above: bool) {
        self.pinned.set(above);
        if window.is_visible() {
            window.set_keyboard_mode(keyboard_when_shown(self.kwin, above));
            match &self.catcher {
                Some(catcher) if above => catcher.hide(),
                Some(catcher) => catcher.show(window),
                None => {},
            }
        }
    }

    /// Desktop double clicks need no setup: the daemon always reports them.
    fn set_mouse_triggers(&self, _desktop_double_click: bool, left_right_click: bool) {
        if let Some(daemon) = &self.daemon {
            daemon.set_mouse_grab(left_right_click);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kde_and_wlroots_desktops_use_the_layer_shell() {
        assert!(wanted("KDE", true));
        assert!(wanted("Hyprland", true));
        assert!(wanted("", true));
    }

    #[test]
    fn gnome_keeps_its_extension() {
        assert!(!wanted("GNOME", true));
        assert!(!wanted("ubuntu:GNOME", true));
    }

    #[test]
    fn without_the_layer_shell_nothing_changes() {
        assert!(!wanted("KDE", false));
    }

    #[test]
    fn kwin_and_pinned_popups_let_clicks_take_the_keyboard() {
        assert_eq!(keyboard_when_shown(true, false), KeyboardMode::OnDemand);
        assert_eq!(keyboard_when_shown(false, true), KeyboardMode::OnDemand);
        assert_eq!(keyboard_when_shown(false, false), KeyboardMode::Exclusive);
    }

    #[test]
    fn kde_is_found_among_several_names() {
        assert!(is_kde("KDE"));
        assert!(is_kde("foo:kde"));
        assert!(!is_kde("Hyprland"));
    }
}
