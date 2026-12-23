//! Resizing the pinned popup at its right and bottom edges
//!
//! Layer surfaces have no interactive resize in the protocol: the popup sets
//! its own size while an edge is dragged.

use std::cell::Cell;
use std::rc::Rc;

use gtk::{gdk, prelude::*};
use gtk4_layer_shell::{Edge, LayerShell};

use crate::state::place::{dragged_size, grip};

/// A drag of the popup's edges.
#[derive(Clone, Copy)]
struct Drag {
    edges: (bool, bool),
    size: (i32, i32),
    max: (i32, i32),
}

/// Lets the edges of `window` be dragged while it is resizable.
pub fn watch(window: &gtk::Window) {
    let current: Rc<Cell<Option<Drag>>> = Rc::default();

    let gesture = gtk::GestureDrag::new();
    gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
    let drag = current.clone();
    gesture.connect_drag_begin(move |gesture, x, y| {
        let window = window_of(gesture);
        let own = gesture.current_event().and_then(|e| e.surface()) == window.surface();
        let size = (window.width(), window.height());
        let edges = grip((x, y), size);
        if !own || !window.is_resizable() || edges == (false, false) {
            gesture.set_state(gtk::EventSequenceState::Denied);
            return;
        }
        gesture.set_state(gtk::EventSequenceState::Claimed);
        drag.set(Some(Drag {
            edges,
            size,
            max: hold_corner(&window),
        }));
    });
    let drag = current.clone();
    gesture.connect_drag_update(move |gesture, x, y| {
        let Some(d) = drag.get() else { return };
        let window = window_of(gesture);
        let min = |orientation| window.measure(orientation, -1).0;
        let min = (min(gtk::Orientation::Horizontal), min(gtk::Orientation::Vertical));
        let (width, height) = dragged_size(d.size, d.edges, (x, y), min, d.max);
        window.set_default_size(width, height);
    });
    let drag = current.clone();
    gesture.connect_drag_end(move |_, _, _| drag.set(None));
    window.add_controller(gesture);

    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    motion.connect_motion(move |motion, x, y| {
        if current.get().is_some() {
            return;
        }
        let window = window_of(motion);
        let cursor = match grip((x, y), (window.width(), window.height())) {
            _ if !window.is_resizable() => None,
            (true, true) => Some("se-resize"),
            (true, false) => Some("e-resize"),
            (false, true) => Some("s-resize"),
            (false, false) => None,
        };
        window.set_cursor_from_name(cursor);
    });
    window.add_controller(motion);
}

fn window_of(controller: &impl IsA<gtk::EventController>) -> gtk::Window {
    controller.widget().and_downcast().expect("added to a window")
}

/// Keeps the top-left corner of `window` in place while it grows (one opened
/// centered would grow both ways); returns the room to grow into.
fn hold_corner(window: &gtk::Window) -> (i32, i32) {
    let monitor = window
        .surface()
        .and_then(|surface| gtk::prelude::WidgetExt::display(window).monitor_at_surface(&surface));
    let Some(area) = monitor.map(|m: gdk::Monitor| m.geometry()) else {
        return (i32::MAX, i32::MAX);
    };
    if !window.is_anchor(Edge::Left) {
        window.set_margin(Edge::Left, (area.width() - window.width()) / 2);
        window.set_margin(Edge::Top, (area.height() - window.height()) / 2);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Top, true);
    }
    (
        area.width() - window.margin(Edge::Left),
        area.height() - window.margin(Edge::Top),
    )
}
