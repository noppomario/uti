//! What uti is for, against another app and through the real desktop
//! integration.

use uti_e2e::{Desktop, Key, Point, Triggers, Uti};

const POINTER: Point = [300.0, 120.0];
/// On the text app, far from the popup.
const OUTSIDE: Point = [1300.0, 500.0];

#[test]
#[ignore = "needs a desktop: just e2e basics"]
fn basics() {
    let uti = Uti::start("basics");
    let input = &uti.input;

    uti.feature("start");
    uti.check("app answers debug-state", || uti.answers());
    let triggers = Triggers::new();
    uti.expect("its helpers answer to uti only", Vec::<&str>::new(), || uti.stranger_can());
    let other = uti.start_text_app();
    uti.check("the other app is shown", || other.shown());
    input.move_to(OUTSIDE);
    input.type_text("first");
    uti.expect("typing reaches the other app", "first", || other.text());

    // Copies are recorded while uti is hidden.
    uti.feature("record");
    let copy = || {
        input.ctrl('a');
        input.ctrl('c');
    };
    copy();
    uti.expect("a copy in the other app is recorded", ["first"], || uti.history());
    input.type_text("second");
    uti.expect("typed over it", "second", || other.text());
    copy();
    uti.expect("and the next one", ["second", "first"], || uti.history());

    uti.feature("open");
    let open = || {
        input.move_to(POINTER);
        triggers.double_ctrl();
        uti.shown()
    };
    uti.check("double Ctrl shows the popup", open);
    uti.screenshot("basics-clipboard");
    if uti.at_pointer() {
        uti.expect("at the pointer", POINTER, || uti.origin(POINTER));
    }
    if uti.switcher().is_some() {
        uti.expect("Alt+Tab does not offer it", Some(vec!["text app".into()]), || uti.switcher());
    }

    uti.feature("pick-key");
    let paste = || {
        input.move_to(OUTSIDE);
        uti.check("the other app has the keyboard back", || other.active());
        input.ctrl('a');
        input.ctrl('v');
    };
    input.key(Key::Down);
    input.key(Key::Enter);
    uti.check("Enter picks and hides", || !uti.visible());
    paste();
    uti.expect("the pick is pasted in the other app", "first", || other.text());

    uti.feature("pick-click");
    uti.check("it shows again", open);
    input.key(Key::Right);
    uti.check("Right goes to Snippets", || uti.on_tab("snippets"));
    uti.screenshot("basics-snippets");
    uti.click_row(POINTER, uti.state().snippets.rows[1]);
    uti.check("a click picks and hides", || !uti.visible());
    paste();
    uti.expect("the snippet is pasted", "Beta", || other.text());

    uti.feature("hide");
    uti.check("shown", open);
    input.glide(OUTSIDE);
    uti.stays("the pointer can leave it", || uti.visible());
    input.click();
    uti.check("a click on another app hides it", || !uti.visible());
    uti.check("shown", open);
    triggers.double_ctrl();
    uti.check("double Ctrl hides it", || !uti.visible());

    uti.feature("apps");
    let open_launcher = || {
        open();
        input.key(Key::Right);
        input.key(Key::Right);
        uti.on_tab("launcher")
    };
    uti.check("Right goes to Launcher", open_launcher);
    let lists = |level, text: &str| uti.entries(level).iter().any(|t| t == text);
    uti.check("Applications is there", || uti.click_entry(POINTER, 0, "Applications"));
    if uti.desktop == Desktop::Windows {
        // The Start menu has no categories: all apps by name.
        uti.check("Applications has the test app", || lists(1, "E2E Editor"));
    } else {
        let category = || uti.click_entry(POINTER, 1, "Programming");
        uti.check("Applications has the test app's", category);
        uti.check("and the app in it", || lists(2, "E2E Editor"));
    }
    uti.settle();
    uti.screenshot("basics-apps");

    uti.feature("type-to-search");
    uti.hide();
    open_launcher();
    input.type_text("e2e edito");
    uti.expect("typing searches", ["E2E Editor"], || uti.entries(0));
    uti.screenshot("basics-search");
    uti.finish();
}
