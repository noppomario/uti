//! The Clipboard tab against another app: what is recorded, in which order,
//! and that each way to pick gives back exactly what was copied.

use serde_json::json;
use uti_e2e::{Key, Point, TextApp, Uti};

const POINTER: Point = [300.0, 120.0];
/// On the text app, far from the popup.
const OUTSIDE: Point = [1300.0, 500.0];

#[test]
#[ignore = "needs a desktop: just e2e clipboard"]
fn clipboard() {
    let uti = Uti::start("clipboard");
    let input = &uti.input;
    let show = || uti.show(POINTER);
    // Windows' own line ends, as `history` gives them.
    let rows = || {
        let texts = uti.state().clipboard.texts;
        texts.iter().map(|t| t.replace("\r\n", "\n")).collect::<Vec<_>>()
    };
    let start = |n: usize| rows().into_iter().take(n).collect::<Vec<_>>();
    let row = |index: usize| {
        uti.settle();
        uti.state().clipboard.rows[index]
    };
    let app = std::cell::RefCell::new(Some(TextApp::start(&uti)));
    let put = |text: &str| app.borrow().as_ref().expect("the app").put(text);
    let ask = |what| app.borrow().as_ref().expect("the app").ask(what);
    let text = || app.borrow().as_ref().expect("the app").text();
    let has_keyboard = || uti_e2e::wait_for(|| app.borrow().as_ref().expect("the app").active());
    // Copies in the other app; whether that is now the newest.
    let copy = |text: &str| {
        has_keyboard();
        put(text);
        input.ctrl('a');
        input.ctrl('c');
        uti_e2e::wait_for(|| uti.history().first().is_some_and(|t| t == text))
    };
    // Checks that Ctrl+V in the other app gives `expected`.
    let pastes = |what: &str, expected: &str| {
        uti.check(&format!("{what}: picked, and hides"), || !uti.visible());
        input.move_to(OUTSIDE);
        has_keyboard();
        put("");
        input.ctrl('v');
        uti.check(&format!("{what}: pasted as it was"), || text() == expected);
    };

    uti.feature("order");
    input.move_to(OUTSIDE);
    for text in ["one", "two", "three", "four"] {
        uti.check(&format!("recorded: {text}"), || copy(text));
    }
    show();
    uti.expect("newest first", ["four", "three", "two", "one"], rows);
    uti.expect("and that is what the rows show", ["four", "three", "two", "one"], || {
        uti.state().clipboard.shown
    });
    uti.expect("the newest is selected", Some(0), || uti.state().clipboard.selected);
    uti.hide();

    uti.feature("duplicate");
    uti.check("copied once more", || copy("two"));
    uti.expect("moves to the top, once", ["two", "four", "three", "one"], || uti.history());

    uti.feature("exact");
    for (kind, text) in [
        ("Japanese", "日本語のテキスト（クリップボード）、カタカナ・ｶﾅ"),
        ("emoji", "👩‍👩‍👧‍👦 🇯🇵 ❤️ 𠮷野家"),
        ("lines", "first line\n\n\tindented\n  日本語の行\nlast line"),
        ("spaces around", "  spaces  "),
        ("markup", r#"<b>not bold</b> &amp; "quotes" \n %s $HOME"#),
        ("a link", "https://example.com/?q=%E3%81%82&b=1#frag"),
    ] {
        copy(text);
        copy("something else");
        show();
        uti.expect(&format!("{kind}: listed"), ["something else", text], || start(2));
        input.key(Key::Down);
        input.key(Key::Enter);
        pastes(kind, text);
    }
    show();
    uti.screenshot("clipboard-kinds");
    uti.hide();

    uti.feature("long");
    let long = (0..4000).map(|i| format!("line {i} 日本語")).collect::<Vec<_>>().join("\n");
    uti.check("a long text is recorded", || copy(&long));
    copy("something else");
    show();
    input.key(Key::Down);
    input.key(Key::Enter);
    pastes("a long text", &long);

    uti.feature("digit");
    ["c", "b", "a"]
        .into_iter()
        .for_each(|text| assert!(copy(text), "recorded: {text}"));
    show();
    input.key('3');
    pastes("the third", "c");

    uti.feature("click");
    ["C", "B", "A"]
        .into_iter()
        .for_each(|text| assert!(copy(text), "recorded: {text}"));
    show();
    uti.hover(row(1));
    uti.stays("the pointer over a row picks nothing", || uti.visible());
    input.click();
    pastes("the row clicked", "B");

    uti.feature("search");
    ["apple pie", "日本語", "Banana split", "cherry"]
        .into_iter()
        .for_each(|text| assert!(copy(text), "recorded: {text}"));
    show();
    input.type_text("BANANA");
    uti.expect("typing filters, in any case", ["Banana split"], rows);
    uti.screenshot("clipboard-search");
    input.key(Key::Enter);
    pastes("the hit", "Banana split");
    show();
    input.type_text("cherr");
    input.key(Key::Enter);
    pastes("the hit, with Enter typed at once", "cherry");
    show();
    input.type_text("e");
    uti.check("several hits", || rows().len() > 1);
    input.key(Key::Down);
    input.key(Key::Escape);
    uti.check("Escape in the list clears the search, too", || {
        uti.visible() && uti.state().query.is_empty()
    });
    show();
    uti.check("shown again, everything is listed", || {
        uti.state().query.is_empty() && rows().len() > 1
    });
    input.ctrl('f');
    uti.check("Ctrl+F goes to the search entry", || {
        let state = uti.state();
        state.focus == "Search" && state.search_shown
    });
    input.type_text("zzzz");
    uti.expect("nothing found lists nothing", 0, || rows().len());
    input.key(Key::Enter);
    uti.stays("and Enter does nothing", || uti.visible());
    input.key(Key::Escape);
    uti.check("Escape clears the search", || uti.state().query.is_empty() && rows().len() > 1);
    uti.stays("and keeps the popup", || uti.visible());
    uti.hide();

    uti.feature("delete");
    ["keep 1", "drop", "keep 2"]
        .into_iter()
        .for_each(|text| assert!(copy(text), "recorded: {text}"));
    show();
    input.key(Key::Down);
    input.key(Key::Delete);
    uti.expect("Delete removes the selected copy", ["keep 2", "keep 1"], || start(2));
    uti.check("also from the file", || !uti.history().iter().any(|t| t == "drop"));
    uti.stays("and keeps the popup", || uti.visible());

    show();
    input.type_text("switch");
    uti.expect("a word with s searches, too", "switch", || uti.state().query);
    uti.hide();
    show();

    uti.feature("undo");
    input.ctrl('z');
    uti.expect("Ctrl+Z puts it back where it was", ["keep 2", "drop", "keep 1"], || start(3));
    uti.expect("also in the file", ["keep 2", "drop", "keep 1"], || {
        uti.history().into_iter().take(3).collect::<Vec<_>>()
    });
    uti.expect("and selects it", Some(1), || uti.state().clipboard.selected);
    input.key(Key::Delete);
    uti.expect("deleted again", ["keep 2", "keep 1"], || start(2));
    uti.hide();
    uti.check("copied again, it is back", || copy("drop"));
    ["keep 1", "keep 2"]
        .into_iter()
        .for_each(|text| assert!(copy(text), "recorded: {text}"));
    show();

    uti.feature("menu");
    uti.expect("right click", ["add-snippet", "delete"], || uti.menu(row(0)));
    uti.pick("delete");
    uti.expect("Delete there removes the row", ["keep 1"], || start(1));
    input.key(Key::Menu);
    uti.check("the Menu key opens it too", || uti.state().menu);
    input.key(Key::Escape);
    uti.check("Escape closes the menu", || !uti.state().menu);
    uti.stays("and only that", || uti.visible());

    uti.feature("add-snippet");
    let is_snippet = |text: &str| uti.items("snippets.json").iter().any(|i| i["value"] == text);
    input.ctrl('d');
    uti.check("Ctrl+D adds the selected copy to the snippets", || is_snippet("keep 1"));
    uti.expect("and says so", Some("Added to Snippets".into()), || uti.state().told);
    uti.snapshot("snippet-added");
    input.ctrl('z');
    uti.check("Ctrl+Z takes it out again", || !is_snippet("keep 1"));
    input.ctrl('d');
    uti.check("Ctrl+D adds it again", || is_snippet("keep 1"));
    uti.expect("it stays in the history", ["keep 1"], || start(1));
    let second = rows()[1].clone();
    uti.menu(row(1));
    uti.pick("add-snippet");
    uti.check("the menu adds the row it was opened on", || is_snippet(&second));
    input.key(Key::Right);
    uti.check("and is on the Snippets tab", || uti.state().snippets.has("keep 1"));
    uti.hide();

    uti.feature("secret");
    let before = uti.history();
    let not_recorded = |when: &str| {
        show();
        uti.stays(when, || uti.history() == before && rows() == before);
        uti.hide();
        has_keyboard();
    };
    input.move_to(OUTSIDE);
    has_keyboard();
    ask(json!({"secret": "hunter2"}));
    put("");
    input.ctrl('v');
    uti.expect("a password manager copies", "hunter2", text);
    not_recorded("it is not recorded, also not when uti is opened");
    // As password managers do after a while.
    ask(json!({"clear": true}));
    not_recorded("nor once the password manager takes it back");
    ask(json!({"secret": "hunter3"}));
    uti.stays("the next one neither", || uti.history() == before);
    // GNOME then offers the text itself, without the mark of a secret.
    app.replace(None);
    show();
    uti.stays("nor once the password manager quits", || {
        uti.history() == before && rows() == before
    });
    uti.hide();
    app.replace(Some(TextApp::start(&uti)));
    uti.check("the next copy is", || copy("after the secret"));

    uti.feature("restart");
    let kept = uti.history();
    uti.restart("--minimized");
    show();
    uti.expect("the history is the same after a restart", kept, rows);
    uti.hide();
    uti.check("and grows", || copy("after the restart"));

    uti.feature("killed");
    uti.check("copied", || copy("before the crash"));
    let kept = uti.history();
    uti.kill();
    show();
    uti.expect("the history is the same after a crash", kept, rows);
    uti.hide();
    uti.check("and grows", || copy("after the crash"));

    uti.feature("limit");
    uti.open_settings();
    uti.check("limited to 10", || uti.set("History Limit", "10"));
    // Closes Settings, and shows that the limit is kept.
    uti.restart("--minimized");
    let copies: Vec<String> = (1..=12).map(|i| format!("copy {i}")).collect();
    uti.check("copied 12", || copies.iter().all(|text| copy(text)));
    let newest: Vec<String> = copies.into_iter().rev().take(10).collect();
    uti.expect("the oldest go", newest, || uti.history());

    uti.feature("whole-rows");
    let height = || uti.state().size[1];
    show();
    uti.settle();
    let whole = height();
    uti.hide();
    uti.write_history(r#"{"items": [], "max_items": 10}"#);
    uti.restart("--minimized");
    show();
    uti.settle();
    let empty = height();
    // On Windows, whole rows fill the usual height.
    let differs = empty != whole || uti.desktop == uti_e2e::Desktop::Windows;
    uti.check("another height without rows", || differs);
    uti.hide();
    uti.check("copied", || copy("a") && copy("b"));
    // Hidden before, while and after the rows are measured.
    for wait in 0..30 {
        uti.action("show", "");
        std::thread::sleep(std::time::Duration::from_millis(wait));
        uti.action("hide", "");
    }
    show();
    uti.expect("rows that came later are not cut either", whole, height);
    uti.finish();
}
