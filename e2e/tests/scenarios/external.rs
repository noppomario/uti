//! Files and links dropped from another app onto the pinned popup (ADR-041),
//! offered as file managers and browsers do. Rows: 0 Docs/ (directory), 1
//! Big/, 2 b.txt, 3 example.com, 4 Recent Files, 5 ---, 6 Drop/ (empty
//! folder), 7 Settings.

use serde_json::{json, Value};
use uti_e2e::{children, Desktop, DragSource, Uti};

/// The rows to drag, as given to the other app.
const FILE: u8 = 0;
const FOLDER: u8 = 1;
const APP: u8 = 2;
const LINK: u8 = 3;
const TWO_FILES: u8 = 4;
const TEXT: u8 = 5;

#[test]
#[ignore = "needs a desktop: just e2e external"]
fn external() {
    let uti = Uti::start("external");
    let items = || uti.items("launcher.json");
    // Whether `node` is of this type, for a path with this end.
    let is = |node: &Value, kind: &str, path: &str| {
        node["type"] == kind && node["path"].as_str().is_some_and(|p| p.ends_with(path))
    };
    let at = |level, text: &str, down| uti.place(uti.entry(level, text), down);
    let line = || {
        uti.check("a line shows the spot", || uti.over(|d| d.list == 0 && d.line.is_some()));
    };

    uti.feature("unpinned");
    let offer = |label: &str, paths: &[&str]| {
        let links = paths.iter().map(|p| uti.uri(&format!("{}/{p}\r\n", uti.data)));
        json!({"label": label, "formats": {"text/uri-list": links.collect::<String>()}})
    };
    let (link, text) = ("https://example.org/page", "text/plain;charset=utf-8");
    let source = DragSource::start(
        &uti,
        &json!([
            offer("file", &["tree/Docs/a.pdf"]),
            offer("folder", &["tree/Docs/Sub"]),
            offer("app", &["applications/uti-e2e-editor.desktop"]),
            {"label": "link", "formats": {"text/uri-list": format!("{link}\r\n"), text: link}},
            offer("two files", &["tree/Docs/b.txt", "tree/Docs/Sub/c.txt"]),
            {"label": "text", "formats": {text: "just some words"}},
        ]),
    );
    // Beside the other app's window.
    let x = source.origin()[0];
    let pointer = [if x > 520.0 { 100.0 } else { x + 300.0 }, 150.0];
    uti.show_launcher(pointer);
    let before = items();
    // Pressing in the other app hides the popup.
    uti.drag(source.row(FILE), at(0, "Docs", 0.2), || ());
    uti.stays("nothing is added", || items() == before);

    uti.feature("file");
    uti.show_launcher(pointer);
    uti.toggle_pin();
    source.drag(&uti, FILE, at(0, "Docs", 0.2), || {
        line();
        uti.snapshot("external-line");
    });
    uti.check("a file becomes a file node", || is(&items()[0], "file", "/tree/Docs/a.pdf"));
    uti.expect("and is shown", "a.pdf", || uti.texts(0)[0].clone());
    uti.check("it is copied, never moved", || {
        source.log().contains("delete=false") && !source.log().contains("delete=true")
    });

    // Onto the middle of a folder: into it.
    uti.feature("folder");
    let dropped = || children(&items(), "Drop");
    source.drag(&uti, FOLDER, at(0, "Drop", 0.5), || {
        uti.check("the folder is highlighted", || uti.over(|d| d.into.is_some()));
    });
    uti.check("a folder becomes a directory node in Drop", || {
        dropped().len() == 1 && is(&dropped()[0], "directory", "/Docs/Sub")
    });

    if uti.desktop != Desktop::Windows {
        uti.feature("app");
        source.drag(&uti, APP, at(0, "Settings", 0.2), line);
        uti.check("a desktop file becomes an app node before Settings", || {
            let items = items();
            let settings = items.iter().position(|i| i["name"] == "Settings");
            settings.is_some_and(|i| items[i - 1]["desktopId"] == *uti.editor_app)
        });
    }

    uti.feature("link");
    let [x, y, width, height] = uti.row(0, uti.texts(0).len() - 1);
    let below = uti.place([x, y + height + 10.0, width, 20.0], 0.5);
    source.drag(&uti, LINK, below, line);
    uti.check("a link below the rows becomes a url node at the end", || {
        items().last().is_some_and(|i| i["type"] == "url" && i["url"] == link)
    });
    uti.expect("and is shown", Some("example.org".into()), || uti.texts(0).pop());

    uti.feature("several");
    let count = items().len();
    source.drag(&uti, TWO_FILES, at(0, "Drop", 0.5), || {
        uti.expect("resting on Drop opens it", 2, || {
            // Windows tells of a drag that began late only with a motion.
            uti.input.nudge();
            uti.state().levels.len()
        });
        uti.input.glide_around(at(1, "Sub", 0.2));
        uti.check("a line shows the spot in it", || uti.over(|d| d.list == 1 && d.line.is_some()));
    });
    uti.check("both files go before Sub in Drop", || {
        let dropped = dropped();
        let paths = ["/b.txt", "/c.txt", "/Sub"];
        dropped.len() == 3
            && (dropped.iter().zip(paths))
                .all(|(i, end)| i["path"].as_str().is_some_and(|p| p.ends_with(end)))
    });
    uti.expect("nothing else changes", count, || items().len());

    uti.feature("text");
    let before = items();
    source.drag(&uti, TEXT, at(0, "a.pdf", 0.2), || ());
    uti.stays("plain text is not added", || items() == before);
    uti.check("and the drag is over", || !uti.state().drag);
    uti.finish();
}
