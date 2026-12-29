//! Clicks outside the popup on compositors that do not tell of them
//!
//! No other window can take the focus from an exclusive layer surface, so a
//! click elsewhere would go unnoticed; Hyprland's focus follows the pointer
//! to any window. While the unpinned popup is shown, an invisible surface
//! below it covers each monitor: it reports the press, which does not reach
//! the window under it, and never takes the keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::{gdk, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

/// One invisible surface per monitor while shown.
pub struct Catcher {
    pressed: Rc<dyn Fn()>,
    surfaces: RefCell<Vec<gtk::Window>>,
    /// Whether a surface shown earlier is below one of the same layer (Sway).
    stacked: bool,
}

impl Catcher {
    /// Calls `pressed` for each press outside the popup.
    pub fn new(stacked: bool, pressed: impl Fn() + 'static) -> Self {
        Self {
            pressed: Rc::new(pressed),
            surfaces: RefCell::default(),
            stacked,
        }
    }

    /// Covers the monitors of `popup`'s display, below `popup`.
    pub fn show(&self, popup: &gtk::Window) {
        if !self.surfaces.borrow().is_empty() {
            return;
        }
        // Over a full screen window too, but never over the popup, which is
        // on the overlay layer.
        let layer = if self.stacked && !popup.is_visible() {
            Layer::Overlay
        } else {
            Layer::Top
        };
        let monitors = gtk::prelude::WidgetExt::display(popup).monitors();
        let surfaces = (0..monitors.n_items())
            .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
            .map(|monitor| self.cover(&monitor, layer))
            .collect();
        self.surfaces.replace(surfaces);
    }

    /// Removes the surfaces.
    pub fn hide(&self) {
        for surface in self.surfaces.take() {
            surface.destroy();
        }
    }

    /// Acts as a press outside the popup, if one would be reported.
    pub fn press(&self) {
        if !self.surfaces.borrow().is_empty() {
            (self.pressed)();
        }
    }

    fn cover(&self, monitor: &gdk::Monitor, layer: Layer) -> gtk::Window {
        let window = gtk::Window::builder().decorated(false).css_classes(["uti-catcher"]).build();
        window.init_layer_shell();
        window.set_namespace(Some("uti-catcher"));
        window.set_layer(layer);
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_monitor(Some(monitor));
        for edge in [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom] {
            window.set_anchor(edge, true);
        }
        let click = gtk::GestureClick::builder().button(0).build();
        let pressed = self.pressed.clone();
        click.connect_pressed(move |_, _, _, _| pressed());
        window.add_controller(click);
        window.present();
        window
    }
}
