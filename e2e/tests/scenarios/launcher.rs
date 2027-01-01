//! The tree of the Launcher: hover delays, the diagonal grace, keys and clicks
//! (ADR-037). Rows: 0 Files (recent files), 1 Dev/, 2 Office/, 3 ---, 4
//! Settings (then apps and power, see apps_power.rs); in Dev: 0 Terminal, 1
//! ---, 2 Tools/ (Calculator).

use uti_e2e::{wait_for, Key, Point, Uti};

const POINTER: Point = [200.0, 150.0];

#[test]
#[ignore = "needs a desktop: just e2e launcher"]
fn launcher() {
    let uti = Uti::start("launcher");
    let input = &uti.input;
    let levels = || uti.state().levels.len();
    let selected = |level: usize| uti.state().levels[level].selected;

    uti.feature("tab");
    uti.check("Right reaches the Launcher tab", || uti.show_launcher(POINTER));

    uti.feature("hover");
    uti.hover(uti.row(0, 1));
    uti.expect("hover selects Dev", Some(1), || selected(0));
    uti.expect("without opening yet", 1, levels);
    uti.expect("Dev opens after the delay", 2, levels);
    uti.expect("it is the one", Some(1), || uti.state().levels[1].owner);
    // Read again: on Windows the icons of the apps arrive about now.
    uti.check("its first row lines up with it", || {
        (uti.row(1, 0)[1] - uti.row(0, 1)[1]).abs() <= 1.0
    });
    uti.snapshot("dev-open");

    // Into Dev's level, crossing Office.
    uti.feature("diagonal");
    input.glide(uti.place(uti.row(1, 2), 0.5));
    uti.expect("Tools opens on hover", 3, levels);
    uti.expect("Dev stays open", Some(1), || uti.state().levels[1].owner);
    uti.expect("Tools is the one", Some(2), || uti.state().levels[2].owner);
    uti.snapshot("tools-open");

    uti.feature("hover-sibling");
    input.move_to(uti.place(uti.row(0, 4), 0.5));
    uti.expect("resting on Settings keeps the open level during the delay", 3, levels);
    uti.expect("and closes it after", 1, levels);

    // The pointer stays away.
    uti.feature("keys");
    input.move_to([1200.0, 800.0]);
    let at = || {
        let state = uti.state();
        (state.levels.len(), state.active, state.levels[state.active].selected)
    };
    input.key('2');
    uti.expect("2 opens Dev and enters it", (2, 1, Some(0)), at);
    input.key(Key::Down);
    uti.expect("Down skips the separator", (2, 1, Some(2)), at);
    input.key(Key::Right);
    uti.expect("Right opens and enters Tools", (3, 2, Some(0)), at);
    input.key(Key::Left);
    uti.expect("Left closes one level", (2, 1, Some(2)), at);
    input.key(Key::Escape);
    uti.expect("Esc returns to the Dev row", (1, 0, Some(1)), at);

    uti.feature("recent");
    input.key(Key::Up);
    input.key(Key::Right);
    uti.expect("Right on Files lists its two recent files, not the deleted one", 2, || {
        uti.texts(1).len()
    });
    uti.snapshot("recent-files");
    input.key(Key::Enter);
    let opened = r#"/started files", "/tmp/e2e/notes.txt""#;
    uti.check("Enter opens the newest file with the command", || uti.logged(opened));
    uti.check("which runs", || uti.started("started files"));
    uti.check("launching hides the popup", || !uti.visible());

    uti.feature("click");
    uti.show_launcher(POINTER);
    uti.click(uti.entry(0, "Office"));
    uti.expect("a click opens Office", ["Writer"], || uti.texts(1));
    uti.click(uti.entry(1, "Writer"));
    uti.check("a click on Writer runs it", || uti.started("started writer"));
    uti.check("and hides the popup", || !uti.visible());

    // GTK has the focus on the first list, whose row it would start.
    uti.feature("space");
    uti.show_launcher(POINTER);
    input.key('2');
    uti.expect("Terminal is selected in Dev", (2, 1, Some(0)), at);
    input.type_text(" ");
    uti.check("Space runs it", || uti.started("started terminal"));
    uti.check("and hides the popup", || !uti.visible());

    // Levels do not grab.
    uti.feature("click-level");
    for pinned in [false, true] {
        uti.show_launcher(POINTER);
        if pinned {
            uti.toggle_pin();
            uti.check("Enter on the pin pins the popup", || uti.state().pinned);
        }
        uti.hover(uti.entry(0, "Dev"));
        uti.click(uti.entry(1, "Tools"));
        uti.expect("a click on Tools inside Dev opens it", ["Calculator"], || uti.texts(2));
        uti.stays("and keeps everything", || uti.visible() && levels() == 3);
        input.key(Key::Escape);
        input.key(Key::Escape);
        wait_for(|| levels() == 1);
    }

    uti.feature("search");
    uti.show_launcher(POINTER);
    input.type_text("calc");
    uti.check("typing searches the tree and apps", || {
        uti.texts(0).first().is_some_and(|t| t.starts_with("Calc"))
    });
    uti.snapshot("search");
    uti.hide();

    uti.feature("failed");
    let missing =
        r#"{"items": [{"type": "command", "name": "Typo", "command": "uti-e2e-missing"}]}"#;
    uti.write_config("launcher.json", missing);
    uti.restart("--minimized");
    uti.show_launcher(POINTER);
    uti.click(uti.entry(0, "Typo"));
    uti.expect("a missing program is named", Some("Could not start Typo".into()), || {
        uti.state().told
    });
    uti.stays("and the popup stays", || uti.visible());
    uti.snapshot("launcher-failed");
    uti.finish();
}
