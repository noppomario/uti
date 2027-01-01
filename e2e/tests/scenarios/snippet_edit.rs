//! Editing snippets in the editor beside the popup (ADR-043). Snippets: Alpha,
//! Beta, Gamma, Delta.

use uti_e2e::{wait_for, Key, Point, TextApp, Uti};

/// Room on the left for the editor.
const POINTER: Point = [600.0, 150.0];

#[test]
#[ignore = "needs a desktop: just e2e snippet-edit"]
fn snippet_edit() {
    let uti = Uti::start("snippet-edit");
    let input = &uti.input;
    let values = || {
        let value = |i: &serde_json::Value| i["value"].as_str().unwrap_or_default().to_string();
        uti.items("snippets.json").iter().map(value).collect::<Vec<_>>()
    };
    let show = || {
        uti.show(POINTER);
        input.key(Key::Right);
        uti.on_tab("snippets")
    };
    let row = |index: usize| {
        uti.settle();
        uti.state().snippets.rows[index]
    };
    let editor = |name: &str| uti.state().editor.is_some_and(|e| e.name == name);
    let no_editor = || uti.state().editor.is_none();
    let text = || uti.state().editor.map(|e| e.fields["value"].text.clone()).unwrap_or_default();
    let select = |index: usize| {
        for _ in uti.state().snippets.selected.unwrap_or(0)..index {
            input.key(Key::Down);
        }
        wait_for(|| uti.state().snippets.selected == Some(index));
    };
    let f2 = || {
        input.key(Key::F2);
        uti.check("F2 opens the selected snippet", || editor("edit-snippet"));
        uti.settle();
    };

    uti.feature("menu");
    uti.check("the Snippets tab", show);
    let menu = ["edit", "new", "move-up", "move-down", "delete"];
    uti.expect("a snippet's menu", menu, || uti.menu(row(2)));

    uti.feature("new");
    uti.pick("new");
    uti.check("New Snippet... opens the editor", || editor("new-snippet"));
    uti.check("the text has the focus; empty cannot be saved", || {
        uti.state().editor.is_some_and(|e| e.fields["value"].focus && !e.valid)
    });
    input.type_text("One");
    input.key(Key::Enter);
    input.type_text("Two");
    uti.expect("Enter adds a line in the text", "One\nTwo", text);
    uti.snapshot("snippet-new");
    input.ctrl(Key::Enter);
    let saved = ["Alpha", "Beta", "One\nTwo", "Gamma", "Delta"];
    uti.expect("Ctrl+Enter saves it before Gamma", saved, values);
    uti.check("the editor closes", no_editor);
    uti.expect("the new snippet is selected", Some(2), || uti.state().snippets.selected);

    uti.feature("edit");
    select(3);
    f2();
    uti.expect("with its text", "Gamma", text);
    input.type_text("X");
    input.key(Key::Escape);
    uti.check("Esc closes the editor", no_editor);
    uti.expect("and keeps the snippet", saved, values);
    uti.menu(row(1));
    uti.pick("edit");
    uti.check("Edit in the menu opens a snippet", || editor("edit-snippet"));
    uti.expect("the one of the menu", "Beta", text);
    input.key(Key::Escape);
    wait_for(no_editor);
    select(3);
    f2();
    uti.click(uti.state().editor.expect("an editor").fields["label"].rect);
    input.type_text("Greek");
    uti.click(uti.state().editor.expect("an editor").save);
    uti.check("Save saves the label", || {
        let gamma = &uti.items("snippets.json")[3];
        gamma["value"] == "Gamma" && gamma["label"] == "Greek"
    });
    uti.check("the editor closes", no_editor);
    uti.check("the popup stays", || uti.visible());
    let shown = ["Alpha", "Beta", "One", "Greek", "Delta"];
    uti.expect("rows show the label, or the first line", shown, || uti.state().snippets.shown);

    uti.feature("menu");
    let choose = |index, action| {
        uti.menu(row(index));
        uti.pick(action);
    };
    choose(4, "move-up");
    uti.expect("Move Up", ["Alpha", "Beta", "One\nTwo", "Delta", "Gamma"], values);
    choose(3, "move-down");
    uti.expect("Move Down", saved, values);
    choose(0, "delete");
    uti.expect("Delete", saved[1..].to_vec(), values);
    uti.expect("the rows as well", saved[1..].to_vec(), || uti.state().snippets.texts);
    uti.feature("undo");
    // With the key: the menu of a slow machine takes longer than the offer stays.
    uti.check("the list has the keyboard again", || {
        let state = uti.state();
        state.focused && state.focus == "List" && state.snippets.selected == Some(0)
    });
    input.key(Key::Delete);
    uti.expect("two are offered", Some("2 items deleted".into()), || uti.state().told);
    // The pointer on it keeps it.
    uti.hover(uti.state().undo.expect("a button"));
    uti.settle();
    uti.snapshot("snippet-undo");
    input.click();
    uti.expect("Undo puts both back in their places", saved, values);
    uti.expect("the rows as well", saved, || uti.state().snippets.texts);
    uti.check("the popup stays", || uti.visible() && uti.state().undo.is_none());
    choose(0, "delete");
    uti.check("Undo is there", || uti.set("focus-undo", ""));
    uti.check("the keyboard on the button", || uti.state().undo_focus);
    input.key(Key::Enter);
    uti.expect("Enter presses it", saved, values);
    uti.check("and not the row", || uti.visible());

    uti.feature("menu");
    choose(0, "delete");
    uti.expect("deleted again", saved[1..].to_vec(), values);
    // Written by hand while uti runs: an edit keeps it.
    let mut by_hand = uti.config("snippets.json");
    by_hand["items"]
        .as_array_mut()
        .expect("items")
        .insert(0, serde_json::json!({"id": "by-hand", "value": "Alpha"}));
    uti.write_config("snippets.json", &by_hand.to_string());
    choose(2, "move-down");
    uti.expect("an edit after one by hand keeps both", saved.len(), || values().len());
    let mut again = uti.config("snippets.json");
    again["items"] = saved
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let label = if *value == "Gamma" { "Greek" } else { "" };
            serde_json::json!({"id": format!("s{i}"), "value": value, "label": label})
        })
        .collect();
    uti.write_config("snippets.json", &again.to_string());
    uti.hide();
    uti.check("reloaded", || uti.set_once("Reload Configuration", ""));
    uti.expect("as before", saved, || uti.state().snippets.texts);
    show();
    input.type_text("a");
    uti.expect("searched", "a", || uti.state().query);
    uti.settle();
    uti.expect("no moves among the hits of a search", ["edit", "new", "delete"], || {
        uti.menu(row(0))
    });
    input.key(Key::Escape);

    // Also while a field has the focus.
    uti.feature("outside");
    uti.hide();
    let other = TextApp::start(&uti);
    show();
    select(3);
    f2();
    input.type_text("Y");
    input.glide([1200.0, 700.0]);
    input.click();
    uti.check("a click on another app closes the popup", || !uti.visible());
    uti.check("and the editor", no_editor);
    uti.expect("and saves nothing", saved, values);
    show();
    f2();
    let before = text();
    input.type_text("Z");
    uti.check("it opens again, and takes keys", || text() != before);
    input.key(Key::Escape);
    wait_for(no_editor);
    drop(other);

    uti.feature("switch-tab");
    f2();
    uti.click_tab(2);
    uti.check("a click on the Launcher tab arrives", || uti.on_tab("launcher"));
    uti.check("leaving the tab closes the editor", no_editor);
    uti.finish();
}
