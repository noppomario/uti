//! From the uti of a release to this one: what the user made with the old one
//! is there. The old one is used through its actions: it does not tell all
//! that `State` has.

use serde_json::{json, Value};
use uti_e2e::{names, wait_for, Point, Uti};

const POINTER: Point = [300.0, 120.0];
const COPIES: [&str; 3] = ["日本語\n\t二行目", "  spaces  ", "https://example.com/?q=1&b=2"];
/// As Settings shows them.
const CHANGED: [(&str, &str); 4] = [
    ("Window Size", "Wide"),
    ("Scrollbar", "Always"),
    ("History Limit", "40"),
    ("Launch at Login", "true"),
];

#[test]
#[ignore = "needs an old uti: E2E_OLD=PROGRAM just e2e upgrade"]
fn upgrade() {
    let uti = Uti::start("upgrade");
    let input = &uti.input;
    let key = |name: &str| uti.action("debug-key", name);
    let shown = |test: &dyn Fn(&Value) -> bool| wait_for(|| test(&uti.look()));

    uti.replace(true);
    assert!(
        uti.look()["told"].is_null() && uti.look().get("told").is_none(),
        "the old uti runs"
    );
    uti.action("settings", "");
    assert!(shown(&|s| s["settings"]["active"] == true), "Settings of the old uti");
    for (row, value) in CHANGED {
        assert!(uti.set(row, value), "{row} is changed");
    }
    key("close-settings");
    for text in COPIES {
        uti.copy_elsewhere(text);
        assert!(wait_for(|| uti.history().first().is_some_and(|t| t == text)), "copied");
    }
    uti.action("show", "");
    assert!(shown(&|s| s["focused"] == true), "the old popup");
    key("down");
    key("s");
    assert!(wait_for(|| uti.items("snippets.json").len() == 5), "a snippet is added");
    key("right");
    key("right");
    assert!(shown(&|s| s["tab"] == "launcher"), "the Launcher of the old uti");
    // "Files" goes: the old uti writes the file.
    key("delete");
    assert!(
        wait_for(|| names(&uti.items("launcher.json"))[0] == "Dev"),
        "an item is deleted"
    );
    let rows = uti.look()["levels"][0]["texts"].clone();
    let history = uti.history();
    let snippets = uti.items("snippets.json");
    let items = uti.items("launcher.json");
    uti.action("hide", "");

    uti.replace(false);
    uti.feature("settings");
    uti.check("Settings opens", || uti.open_settings());
    for (row, value) in CHANGED {
        let value = match value {
            "true" => json!(true),
            "40" => json!(40.0),
            text => json!(text),
        };
        uti.expect(&format!("{row} is as it was"), Some(value), || {
            uti.state().settings.and_then(|s| s.rows.get(row).cloned())
        });
    }
    uti.close_settings();
    uti.show(POINTER);
    uti.expect("and in use", 500.0, || uti.state().size[0]);

    uti.feature("history");
    let copies: Vec<String> = COPIES.iter().rev().map(|text| (*text).to_string()).collect();
    uti.expect("the newest first", copies.clone(), || uti.state().clipboard.texts);

    uti.feature("snippets");
    let values: Vec<Value> = snippets.iter().map(|s| s["value"].clone()).collect();
    uti.expect("all of them, in their order", values, || uti.state().snippets.texts);

    uti.feature("launcher");
    uti.show_launcher(POINTER);
    uti.expect("the same rows", rows, || json!(uti.texts(0)));
    uti.click(uti.entry(0, "Dev"));
    uti.check("a folder has its items", || {
        uti.state().levels.get(1).is_some_and(|l| l.has("Tools"))
    });
    uti.hide();

    uti.feature("autostart");
    uti.check("the session starts uti", || {
        uti.autostart().is_some_and(|line| line.contains("uti --minimized"))
    });

    uti.feature("save");
    uti.set_once("Scrollbar", "Hidden");
    uti.check("a setting changes only itself", || {
        let theme = uti.config("config.json")["theme"].clone();
        theme["scrollbar"] == "hidden" && theme["size"] == "wide"
    });
    uti.copy_elsewhere("new");
    uti.expect(
        "a new copy comes before the others",
        [&["new".into()], &history[..]].concat(),
        || uti.history(),
    );
    uti.show(POINTER);
    input.ctrl('d');
    uti.expect("a snippet is added to the others", snippets.len() + 1, || {
        uti.items("snippets.json").len()
    });
    uti.show_launcher(POINTER);
    uti.menu(uti.entry(0, "Settings"));
    uti.pick("delete");
    let mut left = names(&items);
    left.retain(|name| name != "Settings");
    uti.expect("an item is deleted, the others stay", left, || {
        names(&uti.items("launcher.json"))
    });
    uti.finish();
}
