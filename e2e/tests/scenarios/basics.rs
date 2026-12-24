//! What uti is for, against another app and through the real desktop
//! integration.

use uti_e2e::{sleep, wait_for, Desktop, Key, Point, Triggers, Uti};

const POINTER: Point = [300.0, 120.0];
/// On the text app, far from the popup.
const OUTSIDE: Point = [1300.0, 500.0];

#[test]
#[ignore = "needs a desktop: just e2e basics"]
fn basics() {
    let uti = Uti::start("basics");
    let input = &uti.input;

    uti.feature("start");
    uti.check(uti.answers(), "app answers debug-state");
    let triggers = Triggers::new();
    let strangers = uti.stranger_can();
    uti.check(strangers.is_empty(), &format!("its helpers answer to uti only: {strangers:?}"));
    let other = uti.start_text_app();
    uti.check(other.has(""), "the other app is shown");
    sleep(1000);
    input.move_to(OUTSIDE);
    input.type_text("first");
    uti.check(other.has("first"), &format!("typing reaches the other app: {:?}", other.text()));

    // Copies are recorded while uti is hidden.
    uti.feature("record");
    input.ctrl('a');
    input.ctrl('c');
    uti.check(
        wait_for(5000, || uti.history().contains(&"first".into())),
        "a copy in the other app is recorded",
    );
    input.ctrl('a');
    input.type_text("second");
    input.ctrl('a');
    input.ctrl('c');
    uti.check(wait_for(5000, || uti.history().contains(&"second".into())), "and the next one");

    uti.feature("open");
    let open = || {
        input.move_to(POINTER);
        triggers.double_ctrl();
        let shown = uti.shown();
        sleep(800);
        shown
    };
    uti.check(open(), "double Ctrl shows the popup");
    uti.screenshot("basics-clipboard");
    if uti.at_pointer() {
        let origin = uti.origin(POINTER);
        uti.check(origin == POINTER, &format!("at the pointer: {origin:?}"));
    }
    if let Some(titles) = uti.switcher() {
        uti.check(titles == ["text app"], &format!("Alt+Tab does not offer it: {titles:?}"));
    }

    uti.feature("pick-key");
    let paste = || {
        sleep(400);
        input.move_to(OUTSIDE);
        input.ctrl('a');
        input.ctrl('v');
    };
    input.key(Key::Down);
    input.key(Key::Enter);
    uti.check(uti.hidden(), "Enter picks and hides");
    paste();
    uti.check(
        other.has("first"),
        &format!("the pick is pasted in the other app: {:?}", other.text()),
    );

    uti.feature("pick-click");
    uti.check(open(), "it shows again");
    input.key(Key::Right);
    uti.check(uti.on_tab("snippets"), "Right goes to Snippets");
    uti.screenshot("basics-snippets");
    uti.click_row(POINTER, uti.state().snippets.rows[1]);
    uti.check(uti.hidden(), "a click picks and hides");
    paste();
    uti.check(other.has("Beta"), &format!("the snippet is pasted: {:?}", other.text()));

    uti.feature("hide");
    uti.check(open(), "shown");
    input.glide(OUTSIDE);
    sleep(500);
    uti.check(uti.visible(), "the pointer can leave it");
    input.click();
    uti.check(uti.hidden(), "a click on another app hides it");
    sleep(300);
    uti.check(open(), "shown");
    triggers.double_ctrl();
    uti.check(uti.hidden(), "double Ctrl hides it");
    sleep(300);

    uti.feature("apps");
    let open_launcher = || {
        open();
        input.key(Key::Right);
        input.key(Key::Right);
        uti.on_tab("launcher")
    };
    uti.check(open_launcher(), "Right goes to Launcher");
    let lists = |level, text: &str| wait_for(5000, || uti.entries(level).iter().any(|t| t == text));
    uti.click_entry(POINTER, 0, "Applications");
    if uti.desktop == Desktop::Windows {
        // The Start menu has no categories: all apps by name.
        uti.check(
            lists(1, "E2E Editor"),
            &format!("Applications has the test app: {:?}", uti.entries(1)),
        );
    } else {
        uti.check(
            lists(1, "Programming"),
            &format!("Applications has the test app's: {:?}", uti.entries(1)),
        );
        uti.click_entry(POINTER, 1, "Programming");
        uti.check(lists(2, "E2E Editor"), "and the app in it");
    }
    sleep(400);
    uti.screenshot("basics-apps");

    uti.feature("type-to-search");
    triggers.double_ctrl();
    uti.hidden();
    open_launcher();
    input.type_text("e2e edito");
    uti.check(
        wait_for(2000, || uti.entries(0) == ["E2E Editor"]),
        &format!("typing searches: {:?}", uti.entries(0)),
    );
    uti.screenshot("basics-search");
    uti.finish();
}
