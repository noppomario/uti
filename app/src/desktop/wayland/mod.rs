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

pub mod blur;
mod catcher;
mod clipboard;
mod hyprland;
mod kwin;
mod omarchy;
mod resize;
mod sway;
mod tray;

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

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

/// Compositors that treat the keyboard focus of layer surfaces differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compositor {
    KWin,
    Hyprland,
    /// wlroots compositors, COSMIC.
    Other,
}

impl Compositor {
    fn of(current_desktop: &str) -> Self {
        let runs = |name| desktops(current_desktop).any(|d| d.eq_ignore_ascii_case(name));
        if runs("KDE") {
            Self::KWin
        } else if runs("Hyprland") {
            Self::Hyprland
        } else {
            Self::Other
        }
    }

    /// Keyboard interactivity of the shown popup.
    ///
    /// KWin keeps an on-demand surface focused until a click elsewhere,
    /// which hides the popup as on GNOME. Hyprland does while the pointer is
    /// on no other window, which `catcher.rs` sees to; an exclusive surface
    /// would get every click there, also those outside it. Sway (1.11) drops
    /// an on-demand surface's focus whenever it rearranges layers, so
    /// elsewhere the popup holds the keyboard exclusively. A pinned popup
    /// lets other windows type.
    fn keyboard_when_shown(self, pinned: bool) -> KeyboardMode {
        if pinned || self != Self::Other {
            KeyboardMode::OnDemand
        } else {
            KeyboardMode::Exclusive
        }
    }

    /// Keyboard interactivity to map the popup with: KWin focuses a layer
    /// surface when it starts accepting focus, Sway when an exclusive one
    /// appears, Hyprland one that accepts focus when mapped.
    fn keyboard_when_mapped(self) -> KeyboardMode {
        if self == Self::Hyprland {
            KeyboardMode::OnDemand
        } else {
            KeyboardMode::None
        }
    }
}

/// The entries of `XDG_CURRENT_DESKTOP` (colon-separated).
fn desktops(current_desktop: &str) -> impl Iterator<Item = &str> {
    current_desktop.split(':').filter(|d| !d.is_empty())
}

/// `XDG_CURRENT_DESKTOP`, empty if unset.
pub fn current_desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()
}

/// The layer-shell desktop.
pub struct Wayland {
    daemon: Option<Daemon>,
    locator: Option<Box<dyn CursorLocator>>,
    /// Pointer position of the current show.
    pointer: Rc<Cell<Option<(i32, i32)>>>,
    compositor: Compositor,
    pinned: Rc<Cell<bool>>,
    /// Whether the compositor lets uti watch the clipboard.
    clipboard: bool,
    /// Gives the focus back after the popup (Sway only).
    sway: Option<Rc<sway::Sway>>,
    /// Reports clicks outside the unpinned popup (not on KWin).
    catcher: Option<catcher::Catcher>,
    tray: Option<tray::Tray>,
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
        let clipboard = clipboard::watch(move |event| {
            let _ = tx.try_send(event);
        });
        let compositor = Compositor::of(&current_desktop());
        let kwin = compositor == Compositor::KWin;
        let locator: Option<Box<dyn CursorLocator>> = match &conn {
            Some(c) if kwin => {
                kwin::KWin::connect(c).map(|k| Box::new(k) as Box<dyn CursorLocator>)
            },
            _ => hyprland::Hyprland::connect().map(|h| Box::new(h) as Box<dyn CursorLocator>),
        };
        let sway = sway::Sway::connect().map(Rc::new);
        Self {
            daemon: conn.as_ref().map(|c| Daemon::connect(c, events.clone())),
            catcher: (!kwin).then(|| {
                let events = events.clone();
                catcher::Catcher::new(sway.is_some(), move || events(DesktopEvent::ShellPressed))
            }),
            tray: conn.as_ref().and_then(|c| tray::Tray::start(c, events)),
            locator,
            pointer: Rc::default(),
            compositor,
            pinned: Rc::default(),
            clipboard,
            sway,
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

/// How long `return_keyboard` waits for the keyboard.
const KEYBOARD_TIMEOUT: Duration = Duration::from_secs(1);

thread_local! {
    /// Whether the popup's own surface, not one of its popovers, has the
    /// keyboard (`watch_keyboard`).
    static HAS_KEYBOARD: Cell<bool> = const { Cell::new(false) };
    /// Whether the popup or one of its popovers has it.
    static IN_UTI: Cell<bool> = const { Cell::new(false) };
}

/// Keeps `HAS_KEYBOARD` and `IN_UTI`. `is_active` does not tell: it stays set when a
/// popover that has the keyboard closes. The window also sees the focus events
/// of its popovers.
fn watch_keyboard(window: &gtk::Window) {
    let controller = gtk::EventControllerLegacy::new();
    controller.connect_event(|controller, event| {
        if let Some(focus) = event.downcast_ref::<gdk::FocusEvent>() {
            let window = controller.widget().and_then(|w| w.native()).and_then(|n| n.surface());
            let own = focus.surface() == window;
            IN_UTI.set(focus.is_in());
            if own || focus.is_in() {
                HAS_KEYBOARD.set(own && focus.is_in());
            }
        }
        glib::Propagation::Proceed
    });
    window.add_controller(controller);
}

/// Gives the keyboard back to the window of `popover` when it closes.
///
/// Hyprland moves the keyboard to a popover under the pointer and leaves it
/// there once closed, so keys go nowhere until the pointer is on uti again.
/// A layer surface that turns exclusive gets the keyboard: it stays so until
/// the keyboard is there, or for `KEYBOARD_TIMEOUT` if it never comes.
pub fn return_keyboard(popover: &gtk::Popover) {
    if Compositor::of(&current_desktop()) != Compositor::Hyprland {
        return;
    }
    popover.connect_closed(|popover| {
        let Some(window) = popover.root().and_downcast::<gtk::Window>() else {
            return;
        };
        // It closes because the user went to another window.
        if !popover.is_autohide() && !IN_UTI.get() {
            return;
        }
        // GTK says that the keyboard is back when an autohide popover closes,
        // whether it is or not.
        let known = !popover.is_autohide();
        glib::timeout_add_local_once(Duration::from_millis(30), move || {
            let mode = window.keyboard_mode();
            let shown = window.is_visible() && window.is_layer_window();
            if !shown
                || mode == KeyboardMode::Exclusive
                || (known && HAS_KEYBOARD.get())
                || pointer_on(&window)
            {
                return;
            }
            HAS_KEYBOARD.set(false);
            window.set_keyboard_mode(KeyboardMode::Exclusive);
            window.queue_draw();
            let end = Instant::now() + KEYBOARD_TIMEOUT;
            glib::timeout_add_local(Duration::from_millis(10), move || {
                if !HAS_KEYBOARD.get() && Instant::now() < end {
                    return glib::ControlFlow::Continue;
                }
                // Unless hiding or showing has set another one.
                if window.keyboard_mode() == KeyboardMode::Exclusive {
                    window.set_keyboard_mode(mode);
                    window.queue_draw();
                }
                glib::ControlFlow::Break
            });
        });
    });
}

/// Hyprland never answers a popup whose parent popup has no content yet, and
/// GTK waits for that answer: levels opened at once (after an edit) froze
/// uti. Shows `popover` after the next frame of the popover it lies in.
///
/// # Returns
///
/// `false` if there is nothing to wait for: `popover` is not shown then.
pub fn open_when_parent_is_drawn(popover: &gtk::Popover) -> bool {
    if Compositor::of(&current_desktop()) != Compositor::Hyprland {
        return false;
    }
    let Some(parent) = popover.parent().and_then(|p| p.native()).and_downcast::<gtk::Popover>()
    else {
        return false;
    };
    // The first tick comes before the frame is drawn, the second after.
    let (popover, drawn) = (popover.downgrade(), Cell::new(false));
    parent.add_tick_callback(move |_, _| {
        if !drawn.replace(true) {
            return glib::ControlFlow::Continue;
        }
        // Closed meanwhile: no parent.
        if let Some(popover) = popover.upgrade().filter(|p| p.parent().is_some()) {
            popover.popup();
        }
        glib::ControlFlow::Break
    });
    true
}

/// Whether the pointer is on `window` or an open popover of it.
fn pointer_on(window: &gtk::Window) -> bool {
    gtk::prelude::WidgetExt::display(window)
        .default_seat()
        .and_then(|seat| seat.pointer())
        .and_then(|pointer| pointer.surface_at_position().0)
        .filter(|surface| surface.is_mapped())
        .and_then(|surface| gtk::Native::for_surface(&surface))
        .and_then(|native| native.root())
        .is_some_and(|root| root == *window.upcast_ref::<gtk::Root>())
}

impl Desktop for Wayland {
    fn init_window(&self, window: &gtk::Window) {
        window.init_layer_shell();
        window.add_css_class("uti-layer");
        if self.compositor == Compositor::Hyprland {
            window.add_css_class("uti-opaque-levels");
        }
        window.set_namespace(Some("uti"));
        window.set_layer(Layer::Overlay);
        // Other surfaces' exclusive zones (panels) would shift the margins.
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        resize::watch(window);
        watch_keyboard(window);
    }

    fn blurs(&self) -> bool {
        blur::supported()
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
        // One already shown (left + right click moves it) keeps its focus:
        // losing it would hide the popup.
        if !window.is_visible() {
            window.set_keyboard_mode(self.compositor.keyboard_when_mapped());
            if let Some(sway) = &self.sway {
                sway.remember();
            }
        }
        if let Some(catcher) = self.catcher.as_ref().filter(|_| !self.pinned.get()) {
            catcher.show(window);
        }
        window.present();
        let (w, pointer) = (window.clone(), self.pointer.get());
        let (compositor, pinned) = (self.compositor, self.pinned.clone());
        glib::idle_add_local_once(move || {
            // Once laid out, the size may differ from the first guess.
            place(&w, pointer);
            // Read now: opening the item palette pins right after showing.
            w.set_keyboard_mode(compositor.keyboard_when_shown(pinned.get()));
        });
    }

    /// A popup that holds the keyboard exclusively would keep it.
    fn raise(&self, window: &gtk::Window) {
        self.leaving();
        window.present();
    }

    fn leaving(&self) {
        if let Some(catcher) = &self.catcher {
            catcher.press();
        }
    }

    /// Sway and Hyprland take the focus from the popup for a click in its own
    /// Launcher levels, Sway also gives it back at once when the pointer
    /// leaves the popup: only a click elsewhere leaves uti, pinned or not.
    fn left(&self, window: &gtk::Window) -> bool {
        if self.catcher.is_none() {
            return true;
        }
        if window.is_active() {
            return false;
        }
        let pointer = gtk::prelude::WidgetExt::display(window)
            .default_seat()
            .and_then(|seat| seat.pointer());
        pointer.is_none_or(|p| p.surface_at_position().0.is_none())
    }

    fn watches_clipboard(&self) -> bool {
        self.clipboard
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
        // Once Sway has seen the popup go.
        if let Some(sway) = self.sway.clone() {
            glib::timeout_add_local_once(Duration::from_millis(30), move || sway.restore());
        }
    }

    fn language_changed(&self) {
        if let Some(tray) = &self.tray {
            tray.language_changed();
        }
    }

    /// The overlay layer is always above other windows; pinning only lets
    /// other windows take the keyboard.
    fn set_above(&self, window: &gtk::Window, above: bool) {
        self.pinned.set(above);
        if window.is_visible() {
            window.set_keyboard_mode(self.compositor.keyboard_when_shown(above));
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
    fn only_unpinned_popups_hold_the_keyboard_and_only_where_needed() {
        for compositor in [Compositor::KWin, Compositor::Hyprland, Compositor::Other] {
            assert_eq!(compositor.keyboard_when_shown(true), KeyboardMode::OnDemand);
        }
        assert_eq!(Compositor::KWin.keyboard_when_shown(false), KeyboardMode::OnDemand);
        assert_eq!(Compositor::Hyprland.keyboard_when_shown(false), KeyboardMode::OnDemand);
        assert_eq!(Compositor::Other.keyboard_when_shown(false), KeyboardMode::Exclusive);
    }

    #[test]
    fn hyprland_focuses_the_popup_only_when_mapped_with_the_keyboard() {
        assert_eq!(Compositor::Hyprland.keyboard_when_mapped(), KeyboardMode::OnDemand);
        assert_eq!(Compositor::KWin.keyboard_when_mapped(), KeyboardMode::None);
        assert_eq!(Compositor::Other.keyboard_when_mapped(), KeyboardMode::None);
    }

    #[test]
    fn compositors_are_found_among_several_names() {
        assert_eq!(Compositor::of("KDE"), Compositor::KWin);
        assert_eq!(Compositor::of("foo:kde"), Compositor::KWin);
        assert_eq!(Compositor::of("Hyprland"), Compositor::Hyprland);
        assert_eq!(Compositor::of("sway"), Compositor::Other);
    }
}
