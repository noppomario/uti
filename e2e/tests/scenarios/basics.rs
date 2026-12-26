//! What uti is for, against another app and through the real desktop
//! integration.

use uti_e2e::{Desktop, Key, Point, TextApp, Triggers, Uti};

const POINTER: Point = [300.0, 120.0];
/// On the text app, far from the popup.
const OUTSIDE: Point = [1300.0, 500.0];

#[test]
#[ignore = "needs a desktop: just e2e basics"]
fn basics() {
    let uti = Uti::start("basics");
    let input = &uti.input;

    uti.feature("start");
    uti.stays("hidden", || !uti.visible());
    let triggers = Triggers::new();
    uti.expect("its helpers answer to uti only", Vec::<&str>::new(), || uti.stranger_can());
    let other = TextApp::start(&uti);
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
    let open = || uti.open(POINTER, || triggers.double_ctrl());
    uti.check("double Ctrl shows the popup", open);
    uti.screenshot("basics-clipboard");
    uti.expect("at the pointer, or centered", uti.expected_origin(POINTER), || uti.origin());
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
    uti.click(uti.state().snippets.rows[1]);
    uti.check("a click picks and hides", || !uti.visible());
    paste();
    uti.expect("the snippet is pasted", "Beta", || other.text());

    uti.feature("hide");
    uti.check("shown", open);
    uti.check("it has the pointer inside its corners, and only there", || uti.is_there());
    input.glide(OUTSIDE);
    uti.stays("the pointer can leave it", || uti.visible());
    input.click();
    uti.check("a click on another app hides it", || !uti.visible());
    uti.check("shown", open);
    triggers.double_ctrl();
    uti.check("double Ctrl hides it", || !uti.visible());

    uti.feature("apps");
    uti.check("Right goes to Launcher", || uti.show_launcher(POINTER));
    uti.click(uti.entry(0, "Applications"));
    let lists = |level, text: &str| uti.texts(level).iter().any(|t| t == text);
    // The Start menu has no categories: all apps by name.
    let level = if uti.desktop == Desktop::Windows {
        1
    } else {
        uti.click(uti.entry(1, "Programming"));
        2
    };
    uti.check("Applications has the test app", || lists(level, "E2E Editor"));
    uti.settle();
    uti.screenshot("basics-apps");

    uti.feature("type-to-search");
    uti.show_launcher(POINTER);
    input.type_text("e2e edito");
    uti.expect("typing searches", ["E2E Editor"], || uti.texts(0));
    uti.screenshot("basics-search");
    uti.finish();
}
