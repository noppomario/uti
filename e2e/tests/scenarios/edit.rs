//! Editing the Launcher from its context menus (ADR-038) and the item editor
//! beside the popup (ADR-043): `launcher.json` and the rows after each edit.
//! Rows as in launcher.rs.

use uti_e2e::picture::near;
use uti_e2e::{children, names, wait_for, Desktop, Key, Point, Uti};

/// Room on the left for the editor.
const POINTER: Point = [600.0, 150.0];
const ADD: [&str; 7] = [
    "add-folder",
    "add-separator",
    "add-command",
    "add-file",
    "add-directory",
    "add-url",
    "all-items",
];

#[test]
#[ignore = "needs a desktop: just e2e edit"]
fn edit() {
    let uti = Uti::start("edit");
    let input = &uti.input;
    let items = || uti.items("launcher.json");
    let kinds = |index: usize| items()[index]["type"].as_str().unwrap_or_default().to_string();
    let menu = |level, index| uti.menu(uti.row(level, index));
    let editor = |name: &str| uti.state().editor.is_some_and(|e| e.name == name);
    let no_editor = || uti.state().editor.is_none();
    let field = |name: &str| {
        uti.settle();
        uti.state().editor.expect("an editor").fields[name].rect
    };

    uti.feature("pinned-rows");
    uti.show_launcher(POINTER);
    uti.settle();
    let rows = || uti.state().levels[0].rows.clone();
    let places = rows();
    uti.snapshot("edit-unpinned");
    let unpinned = uti.snapshot_picture("edit-unpinned");
    uti.toggle_pin();
    uti.expect("every row stays where it was", places.clone(), rows);
    uti.snapshot("edit-pinned");
    let pinned = uti.snapshot_picture("edit-pinned");
    let changed = places.iter().position(|[x, y, width, height]| {
        (*x as u32..(x + width) as u32).any(|px| {
            (*y as u32..(y + height) as u32).any(|py| {
                let at = [f64::from(px), f64::from(py)];
                !near(unpinned.at(at), pinned.at(at), 3)
            })
        })
    });
    uti.expect("and looks the same", None, || changed);

    uti.feature("add-separator");
    let of_node = [&["edit"], &ADD[..], &["move-up", "move-down", "delete"]].concat();
    uti.expect("a node's menu lists the add items", of_node, || menu(0, 4));
    uti.check("All Items... is offered", || {
        uti.state().menu_items.iter().any(|i| i.action == "all-items" && i.sensitive)
    });
    uti.snapshot("edit-menu");
    uti.pick("add-separator");
    uti.expect("a separator is saved before Settings", ["separator", "Settings"], || {
        names(&items())[4..6].to_vec()
    });
    uti.expect("and shown there", ["", "Settings"], || uti.texts(0)[4..6].to_vec());
    uti.check("every item is saved with its id", || {
        items().iter().all(|i| i["id"].as_str().is_some_and(|id| !id.is_empty()))
    });

    uti.feature("move-delete");
    menu(0, 5);
    uti.pick("move-up");
    uti.expect("Move Up swaps Settings and the separator", "Settings", || {
        names(&items())[4].clone()
    });
    uti.expect("and shows it", "Settings", || uti.texts(0)[4].clone());
    uti.check("a separator has no Edit", || !menu(0, 5).iter().any(|a| a == "edit"));
    uti.pick("delete");
    uti.expect("Delete removes the separator", 13, || items().len());

    uti.feature("undo");
    uti.check("it can be undone", || uti.state().undo.is_some());
    // The pointer on it would keep it.
    uti.hover(uti.entry(0, "Files"));
    uti.check("for some seconds", || uti.state().undo.is_none());
    input.ctrl('z');
    uti.stays("then it is gone", || items().len() == 13);

    // The folder stays open after the edit.
    uti.feature("in-folder");
    uti.click(uti.entry(0, "Dev"));
    menu(1, 0);
    uti.snapshot("edit-level-menu");
    uti.pick("move-down");
    uti.expect("Move Down inside Dev is saved", "Terminal", || {
        names(&children(&items(), "Dev"))[1].clone()
    });
    uti.expect("Dev stays open, showing the move", Some("Terminal".into()), || {
        uti.texts(1).into_iter().nth(1)
    });
    uti.check("still beside its row", || {
        (uti.row(1, 0)[1] - uti.entry(0, "Dev")[1]).abs() <= 1.0
    });

    uti.feature("add-app");
    input.key(Key::Escape);
    uti.click(uti.entry(0, "Applications"));
    // The Start menu has no categories.
    let level = if uti.desktop == Desktop::Windows {
        1
    } else {
        uti.click(uti.entry(1, "Programming"));
        2
    };
    // The level with its recent files is about to appear: not over the menu.
    uti.hover(uti.entry(level, "E2E Editor"));
    if uti.desktop != Desktop::Windows {
        uti.expect("its recent files open", level + 2, || uti.state().levels.len());
    }
    input.right_click();
    uti.expect("a generated app offers Add to Launcher", ["add-to-launcher"], || {
        uti.menu_actions()
    });
    uti.pick("add-to-launcher");
    uti.check("the app is saved before Applications", || {
        kinds(6) == "app" && items()[6]["desktopId"] == *uti.editor_app && kinds(7) == "apps"
    });

    uti.feature("delete-folder");
    input.key(Key::Escape);
    input.key(Key::Escape);
    uti.menu(uti.entry(0, "Office"));
    uti.pick("delete");
    uti.check("a folder with items asks first", || uti.state().dialog);
    uti.screenshot("edit-question");
    let has_office = || names(&items()).iter().any(|n| n == "Office");
    uti.stays("the folder stays until confirmed", has_office);
    let with_office = items();
    uti.hide();
    uti.show_launcher(POINTER);
    uti.check("the question is gone with the popup", || !uti.state().dialog && has_office());
    uti.menu(uti.entry(0, "Office"));
    uti.pick("delete");
    wait_for(|| uti.state().dialog);
    input.key(Key::Enter);
    uti.check("Enter alone closes the question", || !uti.state().dialog);
    uti.stays("and keeps the folder", has_office);
    uti.menu(uti.entry(0, "Office"));
    uti.pick("delete");
    uti.check("asked again", || uti.state().dialog);
    uti.settle();
    // From Cancel to Delete.
    input.key(Key::Tab);
    input.key(Key::Enter);
    uti.check("confirming deletes it", || !has_office());
    uti.check("and its row", || !uti.state().levels[0].has("Office") && !uti.state().dialog);

    uti.feature("undo");
    input.ctrl('z');
    uti.check("Ctrl+Z puts the folder back with its items", || items() == with_office);
    uti.check("and its row", || uti.state().levels[0].has("Office"));

    uti.feature("rename");
    uti.select(0, "Files");
    input.key(Key::F2);
    uti.check("F2 opens the command in the editor", || editor("edit-command"));
    let is_text = |name: &str, fits: &dyn Fn(&str) -> bool| {
        uti.state().editor.is_some_and(|e| fits(&e.fields[name].text))
    };
    uti.check("the name has the focus", || {
        is_text("name", &|t| t == "Files")
            && uti.state().editor.is_some_and(|e| e.fields["name"].focus)
    });
    uti.check("the history is shown", || {
        is_text("history", &|t| !t.is_empty())
            && is_text("historyValue", &|t| t.ends_with("files.xbel"))
    });
    uti.check("the popup stays", || uti.visible());
    uti.snapshot("edit-editor");
    // The name is selected.
    input.key(Key::BackSpace);
    input.type_text("Docs");
    input.key(Key::Enter);
    uti.expect("the new name is saved", "Docs", || names(&items())[0].clone());
    uti.check("unchanged fields are kept", || {
        items()[0]["historySource"]["path"]
            .as_str()
            .is_some_and(|p| p.ends_with("files.xbel"))
    });
    uti.expect("shown", "Docs", || uti.texts(0)[0].clone());
    uti.check("and the editor is closed", no_editor);

    uti.feature("invalid-link");
    menu(0, 1);
    uti.pick("add-url");
    uti.check("Add URL... opens a new link editor", || editor("new-url"));
    let invalid = || uti.state().editor.is_some_and(|e| e.name == "new-url" && !e.valid);
    uti.check("an empty link cannot be saved", invalid);
    input.type_text("example");
    input.key(Key::Enter);
    uti.stays("Enter does not save a link without a scheme", invalid);
    uti.snapshot("edit-url-invalid");
    input.key(Key::Escape);
    uti.check("Esc closes the editor", no_editor);
    uti.expect("nothing is saved", 14, || items().len());
    let selected = || uti.state().levels[0].selected;
    let before = selected();
    input.key(Key::Up);
    uti.check("keys are back in the popup", || selected() < before);

    // By mouse; the popup stays without the pin too.
    uti.feature("add-command");
    uti.toggle_pin();
    uti.check("unpinned", || !uti.state().pinned);
    menu(0, 1);
    uti.pick("add-command");
    uti.check("Add Command... opens a new command editor", || editor("new-command"));
    for (name, text) in [("command", "true"), ("name", "Tool")] {
        uti.click(field(name));
        input.type_text(text);
        uti.check(&format!("typed into the clicked field {name}"), || {
            is_text(name, &|t| t == text)
        });
    }
    uti.check("the popup stays", || uti.visible());
    uti.snapshot("edit-new-command");
    uti.click(uti.state().editor.expect("an editor").save);
    uti.check("Save adds the command before Dev", || {
        items()[1]["name"] == "Tool" && items()[1]["command"] == "true"
    });
    uti.check("the editor closes", no_editor);
    uti.check("the popup stays", || uti.visible());

    // In the empty space below the rows.
    uti.feature("add-folder");
    let [x, y, width, height] = uti.row(0, uti.texts(0).len() - 1);
    uti.expect("the empty space offers the add items", ADD, || {
        uti.menu([x, y + height + 14.0, width, 20.0])
    });
    uti.snapshot("edit-empty-menu");
    uti.pick("add-folder");
    uti.check("Add Folder... opens a new folder editor", || editor("new-folder"));
    input.type_text("Web");
    input.key(Key::Enter);
    uti.expect("the folder is saved at the end", Some("Web".into()), || names(&items()).pop());

    uti.feature("broken-file");
    // The error in Settings names the text, which is no markup.
    let broken = r#"{"items": "a & b"}"#;
    uti.write_config("launcher.json", broken);
    uti.expect("a broken file only offers to fix it", ["fix-config"], || menu(0, 0));
    uti.pick("fix-config");
    uti.check("which opens the Launcher page of Settings", || {
        uti.state().settings.is_some_and(|s| s.page == "launcher")
    });
    let file = std::fs::read_to_string(uti.config_path("launcher.json")).expect("the file");
    uti.check("the file is left as it is", || file == broken);
    uti.finish();
}
