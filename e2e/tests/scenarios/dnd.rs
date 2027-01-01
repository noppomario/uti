//! Organizing by drag and drop while pinned (ADR-039): `launcher.json`,
//! `snippets.json` and the rows after each drop. Rows as in launcher.rs.

use uti_e2e::{children, names, wait_for, Key, Point, Uti};

const POINTER: Point = [200.0, 150.0];

#[test]
#[ignore = "needs a desktop: just e2e dnd"]
fn dnd() {
    let uti = Uti::start("dnd");
    let input = &uti.input;
    let items = || uti.items("launcher.json");
    let levels = || uti.state().levels.len();
    // In the entry `text` of list `level`, `down` of its height down.
    let at = |level, text: &str, down| uti.place(uti.entry(level, text), down);
    // Whether `first` is right before `second`.
    let before = |list: &[String], first: &str, second: &str| {
        list.windows(2).any(|pair| pair == [first, second])
    };

    uti.feature("unpinned");
    uti.show_launcher(POINTER);
    let saved = items();
    uti.drag(at(0, "Settings", 0.5), at(0, "Files", 0.2), || {
        uti.stays("no drag, the popup stays", || uti.visible() && !uti.state().drag);
    });
    uti.expect("nothing is saved", saved, items);

    uti.feature("reorder");
    uti.show_launcher(POINTER);
    uti.toggle_pin();
    uti.drag(at(0, "Settings", 0.5), at(0, "Files", 0.2), || {
        uti.check("a line shows the spot", || uti.over(|d| d.list == 0 && d.line.is_some()));
        uti.snapshot("dnd-line");
    });
    uti.expect("Settings moved first", ["Settings", "Files"], || names(&items())[..2].to_vec());
    uti.expect("and is shown first", ["Settings", "Files"], || uti.texts(0)[..2].to_vec());
    uti.check("nothing is shown after the drop", || uti.state().drop.is_none());

    uti.feature("into-folder");
    uti.drag(at(0, "Files", 0.5), at(0, "Office", 0.5), || {
        let office = uti.state().levels[0].find("Office");
        uti.check("the folder row is highlighted", || uti.over(|d| d.into == office));
        uti.snapshot("dnd-into");
    });
    let office = || names(&children(&items(), "Office"));
    uti.expect("Files went to the end of Office", ["Writer", "Files"], office);
    uti.check("and left the root", || !uti.state().levels[0].has("Files"));

    // Held over Dev, then dropped inside it.
    uti.feature("spring");
    uti.drag(at(0, "Settings", 0.5), at(0, "Dev", 0.5), || {
        uti.expect("holding over Dev opens it", Some("Terminal".into()), || {
            uti.texts(1).into_iter().next()
        });
        uti.snapshot("dnd-spring");
        input.glide_around(at(1, "Terminal", 0.2));
        uti.check("a line shows the spot in it", || uti.over(|d| d.list == 1 && d.line.is_some()));
    });
    let dev = || names(&children(&items(), "Dev"));
    uti.expect("Settings dropped first in Dev", Some("Settings".into()), || {
        dev().into_iter().next()
    });
    uti.stays("Dev stays open after the drop", || levels() == 2);

    // Its level closes while the pointer rests on the root.
    uti.feature("out-of-folder");
    uti.drag(at(1, "Terminal", 0.5), at(0, "Office", 0.1), || {
        uti.check("a line shows the spot in the root", || {
            uti.over(|d| d.list == 0 && d.line.is_some())
        });
        uti.expect("Dev closes", 1, levels);
    });
    uti.check("Terminal is before Office", || before(&names(&items()), "Terminal", "Office"));
    uti.check("and out of Dev", || !dev().iter().any(|n| n == "Terminal"));

    uti.feature("own-child");
    uti.click(uti.entry(0, "Dev"));
    let saved = items();
    uti.drag(at(0, "Dev", 0.5), at(1, "Tools", 0.5), || {
        uti.check("it is dragged", || uti.state().drag);
        uti.stays("no spot inside Dev itself", || !uti.over(|_| true) && levels() == 2);
    });
    uti.expect("launcher.json is unchanged", saved, items);

    uti.feature("copy-generated");
    uti.click(uti.entry(0, "Power"));
    wait_for(|| uti.texts(1).iter().any(|t| t == "Restart"));
    let first = uti.place(uti.row(0, 0), 0.1);
    uti.drag(at(1, "Restart", 0.5), first, || {
        uti.check("a line shows the spot", || uti.over(|d| d.list == 0 && d.line.is_some()));
    });
    uti.check("Restart is added first", || {
        items()[0]["type"] == "power" && items()[0]["action"] == "restart"
    });
    uti.expect("and shown first", "Restart", || uti.texts(0)[0].clone());
    uti.check("Power is still there", || uti.state().levels[0].has("Power"));

    uti.feature("snippets");
    input.key(Key::Escape);
    input.key(Key::Left);
    uti.on_tab("snippets");
    let rows = uti.state().snippets.rows;
    uti.drag(uti.place(rows[3], 0.5), uti.place(rows[0], 0.2), || {
        uti.check("a line shows the spot", || {
            uti.over(|d| d.list == "snippets" && d.line.is_some())
        });
        uti.snapshot("dnd-snippets");
    });
    let moved = ["Delta", "Alpha", "Beta", "Gamma"];
    let values = || {
        let value = |i: &serde_json::Value| i["value"].as_str().unwrap_or_default().to_string();
        uti.items("snippets.json").iter().map(value).collect::<Vec<_>>()
    };
    uti.expect("Delta is saved first", moved, values);
    uti.expect("and shown first", moved, || uti.state().snippets.texts);
    uti.expect("the moved snippet stays selected", Some(0), || uti.state().snippets.selected);
    uti.finish();
}
