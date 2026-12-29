//! The item palette "Add Items" (ADR-040, ADR-043): opened from All Items...
//! and from Settings, adds by drag and Enter (a click only selects), keeps its
//! width across categories, and pins the popup only while open. Rows as in
//! launcher.rs.

use serde_json::Value;
use uti_e2e::{children, wait_for, Desktop, Key, Palette, Point, Uti};

/// Room on the left for the palette.
const POINTER: Point = [600.0, 150.0];

/// Name of an item, or its type and action.
fn label(item: &Value) -> String {
    let text = |key: &str| item[key].as_str().unwrap_or_default();
    if let Some(name) = item["name"].as_str() {
        return name.into();
    }
    [text("type"), text("action")].join(":").trim_end_matches(':').into()
}

#[test]
#[ignore = "needs a desktop: just e2e palette"]
fn palette() {
    let uti = Uti::start("palette");
    let input = &uti.input;
    let items = || uti.items("launcher.json");
    let labels = || items().iter().map(label).collect::<Vec<_>>();
    let open = || uti.state().palette.is_some_and(|p| p.visible);
    let palette = || -> Palette {
        uti.settle();
        uti.state().palette.expect("the palette")
    };
    let texts = || uti.state().palette.map(|p| p.texts).unwrap_or_default();
    let category = || uti.state().palette.map(|p| p.category);
    let selected = || uti.state().palette.and_then(|p| p.selected);
    let open_from_menu = |index| {
        uti.menu(uti.row(0, index));
        uti.pick("all-items");
        wait_for(open)
    };

    uti.feature("open");
    uti.show_launcher(POINTER);
    uti.check("unpinned, no palette", || !uti.state().pinned && uti.state().palette.is_none());
    uti.check("All Items... opens the palette", || open_from_menu(4));
    uti.check("the popup is pinned", || uti.state().pinned);
    uti.expect("the palette has the keys", "Palette", || uti.state().focus);
    uti.expect("Basic comes first", ["New Folder", "Separator"], texts);
    let [x, _, width, _] = palette().rows[0];
    uti.check("left of the popup", || x + width <= 2.0);
    uti.snapshot("palette-open");

    uti.feature("categories");
    input.key(Key::Right);
    input.key(Key::Right);
    uti.expect("Right switches categories", Some(2), category);
    let places = texts();
    uti.check(&format!("home, then recent files last: {places:?}"), || {
        places[0] == "Home" && places.last().is_some_and(|t| t == "Recent Files")
    });
    uti.check("the trash, not on Windows", || {
        places.iter().any(|t| t == "Trash") != (uti.desktop == Desktop::Windows)
    });
    uti.expect("the width stays", width, || palette().rows[0][2]);
    uti.snapshot("palette-places");

    uti.feature("add-key");
    input.key(Key::Right);
    uti.check("Power and Session", || texts().iter().any(|t| t == "Lock"));
    input.key(Key::Down);
    uti.expect("Down selects Lock", Some(1), selected);
    input.key(Key::Enter);
    input.key(Key::Down);
    // Not a row of the Launcher, where GTK has the focus.
    input.type_text(" ");
    let added = ["power:lock", "power:suspend", "Settings"];
    uti.expect("Enter and Space add before the row it was opened on", added, || {
        labels()[4..7].to_vec()
    });
    let shown = ["Lock", "Suspend", "Settings"];
    uti.expect("and shows them", shown, || uti.texts(0)[4..7].to_vec());
    uti.stays("the palette stays open", || open() && uti.state().focus == "Palette");

    // GNOME Settings panels are commands.
    uti.feature("panels");
    let panels = uti.has_gnome_settings();
    let tabs = if panels { 5 } else { 4 };
    uti.expect("a tab for them only where they are", tabs, || palette().tabs.len());
    if panels {
        input.key(Key::Right);
        uti.check("GNOME Settings lists panels", || category() == Some(4) && !texts().is_empty());
        input.key(Key::Enter);
        uti.check("a panel is added as a command", || {
            let panel = &items()[6];
            panel["command"] == "gnome-control-center" && panel["args"][0].is_string()
        });
        uti.snapshot("palette-settings");
    }

    uti.feature("click");
    // First to a row that opens nothing: a level opened under the resting
    // pointer may flip left over the palette (wide).
    uti.hover(uti.entry(0, "Settings"));
    uti.click(palette().tabs[0]);
    uti.expect("a click on a tab shows Basic", Some(0), category);
    let count = items().len();
    uti.click(palette().rows[1]);
    uti.expect("a click selects the separator", Some(1), selected);
    uti.stays("without adding", || items().len() == count);
    input.click();
    input.click();
    uti.stays("a double click adds nothing either", || items().len() == count);
    input.key(Key::Enter);
    uti.expect("Enter adds it", count + 1, || items().len());
    uti.expect("before the same row", "separator", || labels()[tabs + 2].clone());

    uti.feature("drag");
    let files = uti.place(uti.entry(0, "Files"), 0.2);
    uti.drag(uti.place(palette().rows[0], 0.5), files, || {
        uti.check("a line shows the spot", || uti.over(|d| d.list == 0 && d.line.is_some()));
        uti.snapshot("palette-drag");
    });
    uti.expect("New Folder is dropped before Files", ["New Folder", "Files"], || {
        labels()[..2].to_vec()
    });
    uti.click(palette().tabs[3]);
    uti.check("the power actions again", || texts().len() == 6);
    let office = uti.place(uti.entry(0, "Office"), 0.5);
    uti.drag(uti.place(palette().rows[5], 0.5), office, || {
        uti.check("the folder is highlighted", || uti.over(|d| d.into.is_some()));
    });
    uti.expect("Power Off is dropped into Office", ["Writer", "power:powerOff"], || {
        children(&items(), "Office").iter().map(label).collect::<Vec<_>>()
    });
    uti.check("the palette stays open", open);

    uti.feature("close");
    input.key(Key::Escape);
    uti.check("Esc closes it", || uti.state().palette.is_none());
    uti.check("and unpins, as before", || !uti.state().pinned && uti.visible());
    uti.show_launcher(POINTER);
    uti.toggle_pin();
    uti.check("opens again", || open_from_menu(0));
    uti.click(palette().close);
    uti.check("the close button closes it", || uti.state().palette.is_none());
    uti.stays("and keeps a pin set before", || uti.state().pinned);
    uti.toggle_pin();

    uti.feature("from-settings");
    uti.hide();
    uti.open_settings();
    uti.check("Settings opens the popup with the palette", || {
        uti.open(POINTER, || assert!(uti.set("Add Items", ""), "the row")) && open()
    });
    uti.check("on the Launcher, pinned", || {
        uti.state().tab == "launcher" && uti.state().pinned
    });
    uti.expect("on the last category", Some(3), category);
    if uti.desktop == Desktop::Sway {
        // Sway keeps the keyboard with Settings while it is open (README.md).
        uti.close_settings();
        uti.click(palette().tabs[3]);
    }
    [Key::Left, Key::Left, Key::Left, Key::Enter]
        .into_iter()
        .for_each(|key| input.key(key));
    uti.expect("adds at the end", Some("New Folder".into()), || labels().pop());
    uti.hide();
    uti.check("hiding closes the palette and unpins", || {
        uti.state().palette.is_none() && !uti.state().pinned
    });
    uti.finish();
}
