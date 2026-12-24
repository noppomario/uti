//! The optional mouse triggers: they open the Launcher tab, only when turned
//! on and only where they should.

use uti_e2e::{Desktop, Point, TextApp, Triggers, Uti};

const POINTER: Point = [300.0, 120.0];

#[test]
#[ignore = "needs a desktop: just e2e mouse"]
fn mouse() {
    let uti = Uti::start("mouse");
    let input = &uti.input;

    uti.feature("left-right");
    let triggers = Triggers::new();
    let left_right = || {
        input.move_to(POINTER);
        triggers.left_right_click();
    };
    left_right();
    uti.stays("off at first", || !uti.visible());
    uti.check("turned on", || uti.set_once("Right-Click While Holding Left to Show", "true"));
    uti.check("opens the popup", || uti.open(POINTER, || triggers.left_right_click()));
    uti.expect("on the Launcher", "launcher", || uti.state().tab);
    uti.expect("at the pointer, or centered", uti.expected_origin(POINTER), || uti.origin());
    uti.stays("and stays", || uti.visible());
    uti.hide();
    uti.check("turned off", || uti.set_once("Right-Click While Holding Left to Show", "false"));
    left_right();
    uti.stays("and off again", || !uti.visible());

    if uti.desktop != Desktop::Sway {
        uti.feature("desktop-double-click");
        let _background = uti.show_background();
        triggers.double_click();
        uti.stays("off at first", || !uti.visible());
        uti.check("turned on", || uti.set_once("Double-Click Desktop to Show", "true"));
        let open = || uti.open(POINTER, || triggers.double_click());
        uti.check("on the background it opens the popup", open);
        uti.expect("on the Launcher", "launcher", || uti.state().tab);
        // Presses right after it opens may belong to the double click.
        uti.stays("and stays", || uti.visible());
        input.glide([1300.0, 500.0]);
        input.click();
        uti.check("a click on the background hides it", || !uti.visible());
        let _over_it = TextApp::start(&uti);
        triggers.double_click();
        uti.stays("on an app it does not", || !uti.visible());
    }
    uti.finish();
}
