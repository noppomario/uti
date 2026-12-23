//! Drags of uti's own rows
//!
//! GDK tells Windows a wrong pointer position while a drag that began on a
//! popover moves: it takes the popover's position, relative to its window,
//! for one on the screen. So nothing under the pointer took the drop. Here
//! every drag begins on the main window's surface instead.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::{gdk, prelude::*};

/// Like `gtk::DragSource` for `widget`: drags what `content` returns.
/// `on_begin` gets the drag and where on the widget it was taken.
pub fn source(
    widget: &gtk::Widget,
    content: impl Fn() -> Option<gdk::ContentProvider> + 'static,
    on_begin: impl Fn(&gdk::Drag, (i32, i32)) + 'static,
    on_end: impl Fn() + 'static,
) {
    let gesture = gtk::GestureDrag::new();
    let on_end = Rc::new(on_end);
    // Keeps the drag alive until it is over.
    let current: Rc<RefCell<Option<gdk::Drag>>> = Rc::default();
    gesture.connect_drag_update(move |gesture, dx, dy| {
        let (Some(widget), Some((x, y))) = (gesture.widget(), gesture.start_point()) else {
            return;
        };
        let (x, y) = (x as i32, y as i32);
        let moved = widget.drag_check_threshold(x, y, x + dx as i32, y + dy as i32);
        if !moved || current.borrow().is_some() {
            return;
        }
        let surface = widget.root().and_then(|root| root.surface());
        let (Some(surface), Some(device), Some(content)) = (surface, gesture.device(), content())
        else {
            return;
        };
        let Some(drag) =
            gdk::Drag::begin(&surface, &device, &content, gdk::DragAction::MOVE, -dx, -dy)
        else {
            return;
        };
        // The release goes to the drag: neither this nor the list's own
        // gestures may wait for it.
        gesture.set_state(gtk::EventSequenceState::Claimed);
        gesture.reset();
        on_begin(&drag, (x, y));
        let (c, e) = (current.clone(), on_end.clone());
        drag.connect_dnd_finished(move |_| end(&c, &*e, true));
        let (c, e) = (current.clone(), on_end.clone());
        drag.connect_cancel(move |_, _| end(&c, &*e, false));
        current.replace(Some(drag));
    });
    widget.add_controller(gesture);
}

/// Ends the drag in `current`, once.
fn end(current: &RefCell<Option<gdk::Drag>>, on_end: &dyn Fn(), success: bool) {
    let drag = current.take();
    if let Some(drag) = drag {
        on_end();
        drag.drop_done(success);
    }
}
