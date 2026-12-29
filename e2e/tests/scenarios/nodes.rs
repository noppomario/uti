//! File, folder, link and recent-files nodes (ADR-041). Rows: 0 Docs/
//! (directory), 1 Big/ (205 files), 2 b.txt, 3 example.com, 4 Recent Files, 5
//! ---, 6 Drop/, 7 Settings, 8 a link of the fixtures' own app.

use uti_e2e::{wait_for, Desktop, Key, Point, Uti};

const POINTER: Point = [200.0, 150.0];

#[test]
#[ignore = "needs a desktop: just e2e nodes"]
fn nodes() {
    let uti = Uti::start("nodes");
    let input = &uti.input;
    let tree = format!("{}/tree", uti.data);
    let show = || uti.show_launcher(POINTER);
    // The first item is of this type, for a path with this end.
    let first = |kind: &str, path: &str| {
        let item = &uti.items("launcher.json")[0];
        item["type"] == kind && item["path"].as_str().is_some_and(|p| p.ends_with(path))
    };
    let editor = |name: &str| uti.state().editor.is_some_and(|e| e.name == name);
    // Clicks a row; whether that opens `uri`.
    let opens = |what: &str, level, text: &str, uri: &str| {
        uti.click(uti.entry(level, text));
        uti.check(what, || uti.logged(&format!("open: {uri}\n")));
    };

    uti.feature("names");
    show();
    uti.expect(
        "names default to the file name and host",
        [
            "Docs",
            "Big",
            "b.txt",
            "example.com",
            "Recent Files",
            "",
            "Drop",
            "Settings",
            "Real Link",
        ],
        || uti.texts(0),
    );

    uti.feature("directory");
    uti.click(uti.entry(0, "Docs"));
    uti.expect(
        "Docs lists folders first, hidden and backup files left out",
        ["Open This Folder", "", "Sub", "a.pdf", "b.txt"],
        || uti.texts(1),
    );
    uti.snapshot("nodes-directory");
    uti.click(uti.entry(1, "Sub"));
    uti.expect("Sub opens as a level", ["Open This Folder", "", "c.txt"], || uti.texts(2));
    let file = uti.uri(&format!("{tree}/Docs/Sub/c.txt"));
    opens("a listed file opens with its app", 2, "c.txt", &file);
    show();
    uti.click(uti.entry(0, "Docs"));
    let folder = uti.uri(&format!("{tree}/Docs"));
    opens("\"Open This Folder\" opens it", 1, "Open This Folder", &folder);

    uti.feature("big-directory");
    show();
    uti.click(uti.entry(0, "Big"));
    uti.expect("Big lists 200 files", 203, || uti.texts(1).len());
    let last = Some("5 More\u{2026}".into());
    uti.expect("and says how many are left out", last, || uti.texts(1).pop());
    uti.snapshot("nodes-more");

    uti.feature("open");
    show();
    let file = uti.uri(&format!("{tree}/Docs/b.txt"));
    opens("a file node opens with its app", 0, "b.txt", &file);
    show();
    let link = "https://example.com/page";
    opens("a link opens with the browser", 0, "example.com", link);
    show();
    uti.click(uti.entry(0, "Real Link"));
    uti.check("the app of a link runs", || uti.started("opened-link"));

    uti.feature("recent");
    show();
    uti.click(uti.entry(0, "Recent Files"));
    let recent = || uti.texts(1).iter().any(|t| t == "draft.txt");
    let open = || uti.state().levels.len() == 2;
    uti.check("Recent Files lists the history", recent);
    uti.check("a recent file can be removed", || {
        uti.menu(uti.entry(1, "draft.txt")).iter().any(|a| a == "remove-recent")
    });
    uti.pick("remove-recent");
    uti.check("and is gone then", || open() && !recent());

    uti.feature("listed-file");
    let menu = || {
        show();
        uti.click(uti.entry(0, "Docs"));
        uti.menu(uti.entry(1, "a.pdf"))
    };
    uti.expect("a listed file's menu", ["open-folder", "copy-path", "add-to-launcher"], menu);
    uti.pick("open-folder");
    uti.check("Open Folder opens the folder of the file", || {
        let log = uti.log();
        let mut opened = log.lines().filter(|l| l.contains("open: folder of "));
        opened.any(|l| l.ends_with("/tree/Docs/a.pdf"))
    });
    if matches!(uti.desktop, Desktop::Sway | Desktop::Hyprland) {
        uti.check("the popup leaves it the keyboard", || !uti.visible());
    }
    menu();
    uti.pick("copy-path");
    input.ctrl('f');
    wait_for(|| uti.state().focus == "Search");
    input.ctrl('v');
    uti.check("Copy Path copies it", || {
        uti.state().query.replace('\\', "/").ends_with("/tree/Docs/a.pdf")
    });
    menu();
    uti.pick("add-to-launcher");
    uti.check("it is added before the folder", || first("file", "/tree/Docs/a.pdf"));
    uti.expect("and shown", "a.pdf", || uti.texts(0)[0].clone());

    uti.feature("search");
    show();
    input.type_text("exam");
    uti.expect("search finds the link", Some("example.com".into()), || {
        uti.texts(0).into_iter().next()
    });

    // One per kind, beside the popup.
    uti.feature("editors");
    show();
    uti.select(0, "example.com");
    input.key(Key::F2);
    uti.check("F2 edits the link", || editor("edit-url"));
    uti.check("the link is shown", || {
        uti.state().editor.is_some_and(|e| e.fields["url"].text == link)
    });
    uti.snapshot("nodes-edit-url");
    input.key(Key::Escape);
    wait_for(|| uti.state().editor.is_none());
    uti.check("the menu offers the link kinds", || {
        let menu = uti.menu(uti.row(0, 0));
        ["add-file", "add-directory", "add-url"]
            .iter()
            .all(|kind| menu.iter().any(|a| a == kind))
    });
    uti.pick("add-file");
    uti.check("Add File... opens its editor", || editor("new-file"));
    input.type_text(&format!("{tree}/Docs/b.txt"));
    input.key(Key::Enter);
    uti.check("the file is saved", || first("file", "/Docs/b.txt"));
    uti.menu(uti.row(0, 0));
    uti.pick("add-directory");
    uti.check("Add Folder Link... opens its editor", || editor("new-directory"));

    // It does not hide the unpinned popup or the editor.
    uti.feature("chooser");
    uti.check("unpinned", || !uti.state().pinned);
    uti.settle();
    let browse = uti.state().editor.and_then(|e| e.browse);
    uti.click(browse.expect("a file chooser button"));
    uti.check("the button opens a file chooser", || uti.logged("Editor(Dialog(true))"));
    uti.stays("popup and editor stay while choosing", || {
        let state = uti.state();
        state.visible && state.editor.is_some_and(|e| e.visible)
    });
    uti.snapshot("nodes-chooser");
    // Opens late on a slow machine, and is not ready for keys at once.
    let mut tries = 0;
    uti.check("Escape closes it", || {
        if tries % 100 == 0 {
            input.key(Key::Escape);
        }
        tries += 1;
        uti.log().contains("Editor(Dialog(false))")
    });
    uti.check("popup and editor are still there", || uti.shown() && editor("new-directory"));
    input.type_text(&format!("{tree}/Docs"));
    input.key(Key::Enter);
    uti.check("the folder link is saved", || first("directory", "/tree/Docs"));
    uti.snapshot("nodes-new-directory");
    uti.select(0, "Big");
    input.key(Key::F2);
    uti.check("F2 edits the folder", || editor("edit-directory"));
    uti.snapshot("nodes-edit-directory");
    uti.finish();
}
