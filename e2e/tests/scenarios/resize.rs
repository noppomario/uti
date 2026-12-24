//! The pinned window is resized at its edges; the size is kept until it is
//! reset (ADR-044).

use serde_json::Value;
use uti_e2e::{Desktop, Point, Uti};

/// Below the Shell's notifications, with room to grow.
const POINTER: Point = [20.0, 100.0];

#[test]
#[ignore = "needs a desktop: just e2e resize"]
fn resize() {
    let uti = Uti::start("resize");
    let input = &uti.input;
    let size = || uti.state().size;
    let saved = || uti.config("config.json")["theme"]["windowSizes"].clone();
    // Drags the bottom right corner this far.
    let drag_corner = |by: Point| {
        // GTK's own edges are outside the window, those of a layer surface inside.
        let edge = match uti.desktop {
            Desktop::Gnome | Desktop::Windows => 2.0,
            _ => -3.0,
        };
        let at = [0, 1].map(|i| uti.origin()[i] + size()[i] + edge);
        input.move_to(at);
        input.button(true);
        input.glide([at[0] + by[0], at[1] + by[1]]);
        input.button(false);
        uti.settle();
    };
    // The pin is at the end of the header.
    let click_pin = || uti.click([size()[0] - 32.0, 14.0, 20.0, 20.0]);

    uti.feature("pin");
    uti.show_launcher(POINTER);
    let initial = size();
    click_pin();
    uti.check("a click on the pin pins it", || uti.state().pinned);
    uti.stays("pinning keeps the size", || size() == initial);
    uti.expect("and saves nothing", Value::Null, saved);

    uti.feature("grow");
    drag_corner([150.0, 40.0]);
    let near = |a: f64, b: f64| (a - b).abs() <= 4.0;
    uti.check("grows both ways", || {
        near(size()[0], initial[0] + 150.0) && near(size()[1], initial[1] + 40.0)
    });
    let larger = size();
    uti.check("saved", || {
        let sizes = saved();
        let first = sizes.as_object().and_then(|s| s.values().next().cloned());
        first.and_then(|s| serde_json::from_value::<[f64; 2]>(s).ok()) == Some(larger)
    });
    uti.snapshot("resize-larger");

    uti.feature("no-maximize");
    input.move_to(uti.place([0.0, 0.0, 500.0, 32.0], 0.5));
    input.click();
    input.click();
    // GNOME may maximize it for a moment.
    uti_e2e::poll(uti_e2e::STAYS, || size() != larger);
    uti.check("a double click on the header does not maximize", || size() == larger);

    uti.feature("kept");
    click_pin();
    uti.check("unpinned", || !uti.state().pinned);
    uti.stays("unpinning keeps the size", || size() == larger);
    uti.show_launcher(POINTER);
    uti.expect("so does showing it again", larger, size);

    uti.feature("shrink");
    click_pin();
    uti.check("pinned", || uti.state().pinned);
    drag_corner([-200.0, -250.0]);
    uti.check("shrinks", || size()[0] < larger[0] && size()[1] < larger[1]);
    uti.snapshot("resize-smaller");

    // From Settings, as its button does: while the popup has the focus, GTK
    // keeps it at the dragged size on Mutter 50.1, which does not report the
    // drag's end.
    uti.feature("reset");
    uti.open_settings();
    uti.action("debug-key", "reset-size");
    uti.expect("back to the default", initial, size);
    uti.expect("and forgotten", Value::Null, saved);
    uti.close_settings();

    uti.feature("unpinned");
    click_pin();
    uti.check("unpinned", || !uti.state().pinned);
    drag_corner([100.0, 100.0]);
    uti.expect("not resizable", initial, size);
    uti.finish();
}
