//! What cannot be done: uti says so, nothing is lost, and it works once it can.

use uti_e2e::{names, wait_for, Key, Point, Uti};

/// Room on the left for the editor.
const POINTER: Point = [600.0, 150.0];

#[test]
#[ignore = "needs a desktop: just e2e failures"]
fn failures() {
    let uti = Uti::start("failures");
    let input = &uti.input;
    let told = |text: &str| {
        uti.expect("it is told", Some(text.into()), || uti.state().told);
    };
    let copy = |text: &str| uti.told("ClipboardText", || uti.copy_elsewhere(text));

    uti.feature("settings");
    uti.set_once("Scrollbar", "Hidden");
    let saved = uti.config("config.json");
    uti.fail("config.json");
    uti.open_settings();
    uti.set("Window Size", "Wide");
    uti.expect("it is told", Some("Could not save config.json".into()), || {
        uti.state().settings.and_then(|s| s.told)
    });
    uti.expect("the file stays as it is", saved, || uti.config("config.json"));
    uti.fail("");
    uti.set("Scrollbar", "Always");
    uti.check("the next change saves both", || {
        let theme = uti.config("config.json")["theme"].clone();
        theme["size"] == "wide" && theme["scrollbar"] == "always"
    });
    uti.set("Window Size", "Normal");
    uti.close_settings();

    uti.feature("snippet");
    let saved = uti.config("snippets.json");
    uti.fail("snippets.json");
    uti.show(POINTER);
    input.key(Key::Right);
    uti.on_tab("snippets");
    let editor = || uti.state().editor.is_some_and(|e| e.visible);
    input.key(Key::F2);
    wait_for(editor);
    uti.settle();
    input.ctrl('a');
    input.type_text("New");
    input.ctrl(Key::Enter);
    told("Could not save snippets.json");
    uti.stays("the editor keeps the text", || {
        uti.state().editor.is_some_and(|e| e.visible && e.fields["value"].text == "New")
    });
    uti.snapshot("failures-snippet");
    uti.expect("the file stays as it is", saved, || uti.config("snippets.json"));
    uti.fail("");
    input.ctrl(Key::Enter);
    uti.check("saved again it is there", || {
        !editor() && uti.items("snippets.json")[0]["value"] == "New"
    });
    let saved = uti.config("snippets.json");
    uti.check("the list has the keyboard again", || {
        let state = uti.state();
        state.focused && state.focus == "List"
    });
    uti.settle();
    input.key(Key::Delete);
    uti.check("deleted", || uti.config("snippets.json") != saved);
    uti.fail("snippets.json");
    input.ctrl('z');
    told("Could not save snippets.json");
    uti.fail("");
    input.ctrl('z');
    uti.expect("undone once it can be saved", saved, || uti.config("snippets.json"));

    uti.feature("launcher");
    let saved = uti.config("launcher.json");
    uti.fail("launcher.json");
    uti.show_launcher(POINTER);
    uti.menu(uti.entry(0, "Settings"));
    uti.pick("delete");
    told("Could not save launcher.json");
    uti.check("the item stays", || uti.state().levels[0].has("Settings"));
    uti.expect("and so does the file", saved, || uti.config("launcher.json"));
    uti.fail("");
    uti.menu(uti.entry(0, "Settings"));
    uti.pick("delete");
    uti.check("deleted again it goes", || {
        !uti.state().levels[0].has("Settings")
            && !names(&uti.items("launcher.json")).iter().any(|n| n == "Settings")
    });
    uti.fail("launcher.json");
    input.ctrl('z');
    told("Could not save launcher.json");
    uti.fail("");
    input.ctrl('z');
    uti.check("undone once it can be saved", || {
        uti.state().levels[0].has("Settings")
            && names(&uti.items("launcher.json")).iter().any(|n| n == "Settings")
    });
    uti.hide();

    uti.feature("history");
    uti.check("copied", || copy("one"));
    uti.expect("and saved", ["one"], || uti.history());
    uti.fail("clipboard.json");
    uti.check("copied", || copy("two"));
    uti.show(POINTER);
    uti.expect("both can be picked", ["two", "one"], || uti.state().clipboard.texts);
    uti.expect("the file stays as it is", ["one"], || uti.history());
    input.key(Key::Down);
    input.key(Key::Delete);
    told("Could not save clipboard.json");
    uti.hide();
    uti.fail("");
    uti.check("copied", || copy("three"));
    uti.expect("the next copy saves all of it", ["three", "two"], || uti.history());

    uti.feature("link");
    uti.show_launcher(POINTER);
    uti.click(uti.entry(0, "Nobody's Link"));
    told("Could not start Nobody's Link");
    uti.stays("the popup stays", || uti.visible());
    uti.hide();

    uti.feature("power");
    uti.fail("power");
    uti.open_settings();
    uti.show_launcher(POINTER);
    uti.click(uti.entry(0, "Suspend"));
    told("Suspend failed");
    uti.check("in the popup, also with Settings open", || uti.visible());
    uti.snapshot("failures-power");
    uti.fail("");
    uti.hide();
    uti.close_settings();
    uti.show_launcher(POINTER);
    uti.click(uti.entry(0, "Suspend"));
    uti.check("and works once it can", || uti.logged("power: Suspend") && !uti.visible());
    uti.finish();
}
