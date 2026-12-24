//! The optional mouse triggers: they open the Launcher tab, only when turned
//! on and only where they should.

use uti_e2e::{sleep, wait_for, Desktop, Point, Triggers, Uti};

const POINTER: Point = [300.0, 120.0];

#[test]
#[ignore = "needs a desktop: just e2e mouse"]
fn mouse() {
    let uti = Uti::start("mouse");
    let input = &uti.input;

    uti.feature("left-right");
    uti.check(uti.answers(), "app answers debug-state");
    let triggers = Triggers::new();
    let left_right = || {
        input.move_to(POINTER);
        triggers.left_right_click();
    };
    let opens_launcher = || wait_for(5000, || uti.visible()) && uti.state().tab == "launcher";
    let stays_hidden = || {
        sleep(700);
        !uti.visible()
    };
    left_right();
    uti.check(stays_hidden(), "off at first");
    uti.check(uti.set("Right-Click While Holding Left to Show", "true"), "turned on");
    left_right();
    uti.check(opens_launcher(), "opens the Launcher");
    sleep(500);
    if uti.at_pointer() {
        uti.check(uti.origin(POINTER) == POINTER, "at the pointer");
    }
    uti.check(uti.shown(), "and stays, with the keyboard");
    uti.action("hide", "");
    uti.hidden();
    sleep(400);
    uti.check(uti.set("Right-Click While Holding Left to Show", "false"), "turned off");
    left_right();
    uti.check(stays_hidden(), "and off again");

    if uti.desktop != Desktop::Sway {
        uti.feature("desktop-double-click");
        let _background = uti.show_background();
        triggers.double_click();
        uti.check(stays_hidden(), "off at first");
        uti.check(uti.set("Double-Click Desktop to Show", "true"), "turned on");
        input.move_to(POINTER);
        triggers.double_click();
        uti.check(opens_launcher(), "on the background it opens the Launcher");
        sleep(800);
        input.glide([1300.0, 500.0]);
        input.click();
        uti.check(uti.hidden(), "a click on the background hides it");
        sleep(400);
        let other = uti.start_text_app();
        other.has("");
        sleep(1000);
        triggers.double_click();
        uti.check(stays_hidden(), "on an app it does not");
    }
    uti.finish();
}
