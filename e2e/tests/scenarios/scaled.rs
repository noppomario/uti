//! A monitor at 150% (Hyprland: 125%): positions, clicks and drags still match
//! what is shown.

use uti_e2e::{names, Point, Triggers, Uti};

const POINTER: Point = [303.0, 101.0];

#[test]
#[ignore = "needs a desktop: just e2e scaled"]
fn scaled() {
    let uti = Uti::start("scaled");
    let triggers = Triggers::new();

    uti.feature("open");
    uti.check("double Ctrl opens it", || uti.open(POINTER, || triggers.double_ctrl()));
    let (at, expected) = (uti.origin(), uti.expected_origin(POINTER));
    uti.check(&format!("at {at:?}, not further than 1 from {expected:?}"), || {
        (0..2).all(|i| (at[i] - expected[i]).abs() <= 1.0)
    });
    uti.check("really there", || uti.is_there());
    uti.expect("in its size", [320.0, 600.0], || uti.state().size);
    uti.screenshot("scaled");

    uti.feature("click");
    uti.click_tab(1);
    uti.check("a click on the Snippets tab arrives", || uti.on_tab("snippets"));
    uti.click(uti.state().snippets.rows[2]);
    uti.check("a click picks a row", || !uti.visible());
    uti.expect("the one under the pointer", "Gamma", || uti.copied(POINTER));

    uti.feature("levels");
    uti.show_launcher(POINTER);
    uti.hover(uti.entry(0, "Dev"));
    uti.hover(uti.entry(1, "Tools"));
    uti.expect("a folder opens, and the folder in it", ["Calculator"], || uti.texts(2));
    uti.screenshot("scaled-levels");

    uti.feature("drag");
    uti.show_launcher(POINTER);
    uti.toggle_pin();
    let [settings, files] = ["Settings", "Files"].map(|text| uti.entry(0, text));
    uti.drag(uti.place(settings, 0.5), uti.place(files, 0.2), || {
        uti.check("a line shows the spot", || uti.over(|d| d.list == 0 && d.line.is_some()));
    });
    uti.expect("a row moves where it is dropped", ["Settings", "Files"], || {
        names(&uti.items("launcher.json"))[..2].to_vec()
    });
    uti.finish();
}
