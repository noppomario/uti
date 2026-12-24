//! The optional mouse triggers: they open the Launcher tab, only when turned
//! on and only where they should.

use uti_e2e::{Desktop, Point, Triggers, Uti};

const POINTER: Point = [300.0, 120.0];

#[test]
#[ignore = "needs a desktop: just e2e mouse"]
fn mouse() {
    let uti = Uti::start("mouse");
    let input = &uti.input;

    uti.feature("left-right");
    uti.check("app answers debug-state", || uti.answers());
    let triggers = Triggers::new();
    let left_right = || {
        input.move_to(POINTER);
        triggers.left_right_click();
    };
    let on_launcher = || {
        let state = uti.state();
        state.visible && state.tab == "launcher"
    };
    left_right();
    uti.stays("off at first", || !uti.visible());
    uti.check("turned on", || uti.set("Right-Click While Holding Left to Show", "true"));
    left_right();
    uti.check("opens the Launcher", on_launcher);
    if uti.at_pointer() {
        uti.expect("at the pointer", POINTER, || uti.origin(POINTER));
    }
    uti.check("with the keyboard", || uti.shown());
    uti.stays("and stays", || uti.visible());
    uti.hide();
    uti.check("turned off", || uti.set("Right-Click While Holding Left to Show", "false"));
    left_right();
    uti.stays("and off again", || !uti.visible());

    if uti.desktop != Desktop::Sway {
        uti.feature("desktop-double-click");
        let _background = uti.show_background();
        triggers.double_click();
        uti.stays("off at first", || !uti.visible());
        uti.check("turned on", || uti.set("Double-Click Desktop to Show", "true"));
        input.move_to(POINTER);
        triggers.double_click();
        uti.check("on the background it opens the Launcher", on_launcher);
        uti.shown();
        // Presses right after it opens may belong to the double click.
        uti.stays("and stays", || uti.visible());
        input.glide([1300.0, 500.0]);
        input.click();
        uti.check("a click on the background hides it", || !uti.visible());
        let other = uti.start_text_app();
        uti.check("another app is over it", || other.shown());
        triggers.double_click();
        uti.stays("on an app it does not", || !uti.visible());
    }
    uti.finish();
}
