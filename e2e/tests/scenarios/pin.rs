//! The pin: a pinned popup stays, in front, until it is unpinned.

use uti_e2e::{Desktop, Key, Point, TextApp, Triggers, Uti};

const POINTER: Point = [300.0, 120.0];
/// On the text app, far from the popup.
const OUTSIDE: Point = [1300.0, 500.0];

#[test]
#[ignore = "needs a desktop: just e2e pin"]
fn pin() {
    let uti = Uti::start("pin");
    let input = &uti.input;
    let triggers = Triggers::new();
    let other = TextApp::start(&uti);
    let open = || uti.open(POINTER, || triggers.double_ctrl());
    let click_pin = || uti.click([uti.state().size[0] - 32.0, 14.0, 20.0, 20.0]);
    let click_outside = || {
        input.glide(OUTSIDE);
        input.click();
    };

    uti.feature("pin");
    open();
    click_pin();
    uti.check("a click on the pin pins it", || uti.state().pinned);

    uti.feature("stays");
    click_outside();
    uti.check("another app that is clicked has the keyboard", || other.active());
    uti.stays("the popup stays", || uti.visible() && uti.state().pinned);
    input.type_text("typed");
    uti.expect("typing reaches the other app", "typed", || other.text());
    triggers.double_ctrl();
    uti.stays("double Ctrl keeps the popup too", || uti.visible());

    // The maximized other app was clicked: the popup would be behind it.
    // Levels that close must not take the keyboard back.
    // By mouse: a pinned popup does not take the keyboard when it is shown.
    uti.show(POINTER);
    uti.click_tab(2);
    uti.on_tab("launcher");
    uti.click(uti.entry(0, "Dev"));
    uti.expect("a folder is open", 2, || uti.state().levels.len());
    click_outside();
    uti.stays("the popup stays also with a folder open", || uti.visible());
    other.put("");
    input.type_text("again");
    uti.expect("and typing reaches the other app", "again", || other.text());

    uti.feature("above");
    if uti.desktop == Desktop::Gnome {
        // As the lock screen does.
        uti.enable_extension(false);
        uti.enable_extension(true);
        click_outside();
        uti.stays("it stays pinned", || uti.visible() && uti.state().pinned);
    }
    uti.screenshot("pin-above");
    uti.click_tab(1);
    uti.check("it is still in front: a click on its tab arrives", || uti.on_tab("snippets"));
    other.fullscreen(true);
    click_outside();
    uti.check("a fullscreen app has the keyboard", || other.active());
    other.fullscreen(false);

    uti.feature("pick");
    // Beside the tabs.
    uti.click([180.0, 0.0, 60.0, 24.0]);
    uti.shown();
    input.key(Key::Enter);
    uti.check("a pick hides the pinned popup", || !uti.visible());
    uti.check("double Ctrl shows it again", open);

    uti.feature("unpin");
    if uti.state().pinned {
        click_pin();
    }
    uti.check("unpinned", || !uti.state().pinned);
    // Presses right after it opens may belong to the double click.
    uti.stays("and stays", || uti.visible());
    click_outside();
    uti.check("a click on another app hides it again", || !uti.visible());
    uti.finish();
}
