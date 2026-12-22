//! Clicks outside the popup where it holds the keyboard exclusively
//!
//! No other window can take the focus from an exclusive layer surface, so a
//! click elsewhere would go unnoticed. While the unpinned popup is shown, an
//! invisible surface below it covers each monitor and reports the press,
//! which does not reach the window under it. Hyprland instead sends every
//! press to the exclusive surface, also those outside it.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::{gdk, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

/// One invisible surface per monitor while shown.
pub struct Catcher {
    pressed: Rc<dyn Fn()>,
    surfaces: RefCell<Vec<gtk::Window>>,
}

impl Catcher {
    /// Calls `pressed` for each press outside the popup.
    pub fn new(pressed: impl Fn() + 'static) -> Self {
        Self {
            pressed: Rc::new(pressed),
            surfaces: RefCell::default(),
        }
    }

    /// Reports presses `popup` gets though they are outside it.
    pub fn watch(&self, popup: &gtk::Window) {
        let click = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let pressed = self.pressed.clone();
        click.connect_pressed(move |gesture, _, x, y| {
            let Some(window) = gesture.widget().and_downcast::<gtk::Window>() else {
                return;
            };
            // Presses in popovers pass here too, with a surface of their own.
            let own = gesture.current_event().and_then(|e| e.surface()) == window.surface();
            if own && !window.contains(x, y) {
                pressed();
            }
        });
        popup.add_controller(click);
    }

    /// Covers the monitors of `popup`'s display, below `popup`.
    pub fn show(&self, popup: &gtk::Window) {
        if !self.surfaces.borrow().is_empty() {
            return;
        }
        let monitors = gtk::prelude::WidgetExt::display(popup).monitors();
        let surfaces = (0..monitors.n_items())
            .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
            .map(|monitor| self.cover(&monitor))
            .collect();
        self.surfaces.replace(surfaces);
    }

    /// Removes the surfaces.
    pub fn hide(&self) {
        for surface in self.surfaces.take() {
            surface.destroy();
        }
    }

    fn cover(&self, monitor: &gdk::Monitor) -> gtk::Window {
        let window = gtk::Window::builder().decorated(false).css_classes(["uti-catcher"]).build();
        window.init_layer_shell();
        window.set_namespace(Some("uti-catcher"));
        // The popup is on the overlay layer.
        window.set_layer(Layer::Top);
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
