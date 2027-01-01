//! That uti is drawn as it is meant to be: the colors and places of what is in
//! a picture, and on the screen. Unlike `look`, which only finds what differs
//! from main, this knows what is right, on every desktop.

use serde_json::json;
use uti_e2e::picture::{contrast, near, over, Color, Picture};
use uti_e2e::{wait_for, Desktop, Key, Rect, TextApp, Uti};

const POINTER: [f64; 2] = [500.0, 120.0];
const TABS: [&str; 3] = ["clipboard", "snippets", "launcher"];
const BLACK: Color = [0, 0, 0, 255];
const WHITE: Color = [255, 255, 255, 255];
/// How far a color may be off: each layer is rounded.
const ROUNDING: u8 = 3;

/// The background that libadwaita gives a window.
fn background(dark: bool) -> Color {
    if dark {
        [34, 34, 38, 255]
    } else {
        [250, 250, 251, 255]
    }
}

/// The background of the popup, as opaque as it should be.
fn popup(dark: bool, glass: bool) -> Color {
    let opacity = match (glass, dark, cfg!(windows)) {
        (false, ..) => 1.0,
        (true, false, false) => 0.60,
        (true, true, false) => 0.72,
        // Acrylic has a tint, too.
        (true, false, true) => 0.35,
        (true, true, true) => 0.45,
    };
    let [r, g, b, _] = background(dark);
    [r, g, b, (opacity * 255.0_f64).round() as u8]
}

/// What the glass shows of a gray `level` behind it, before uti's color: as it
/// is, or through the tint of acrylic. Without transparency Windows would show
/// 249 in light and 44 in dark, whatever is behind.
fn behind(level: u8, dark: bool) -> Color {
    let level = if cfg!(windows) {
        let tint = if dark { 40.0 } else { 170.0 };
        (tint + f64::from(level) * 0.31) as u8
    } else {
        level
    };
    [level, level, level, 255]
}

/// The list row that is selected on the shown tab.
fn selected(uti: &Uti) -> Rect {
    let state = uti.state();
    let list = match state.tab.as_str() {
        "clipboard" => state.clipboard,
        "snippets" => state.snippets,
        _ => state.levels.into_iter().next().expect("the Launcher"),
    };
    list.rows[list.selected.expect("a selected row")]
}

/// The strongest contrast to `row` that a pixel of its text has.
fn text_contrast(picture: &Picture, [x, y, width, height]: Rect, row: Color, behind: Color) -> f64 {
    let pixels = (x as u32..(x + width) as u32).flat_map(|px| {
        (y as u32..(y + height) as u32).map(move |py| [f64::from(px), f64::from(py)])
    });
    pixels.map(|at| contrast(over(picture.at(at), behind), row)).fold(1.0, f64::max)
}

#[test]
#[ignore = "needs a desktop: just e2e appearance"]
fn appearance() {
    let uti = Uti::start("appearance");
    let blurs = uti.desktop_blurs();
    let copies: Vec<_> = (1..=12)
        .map(|i| json!({"id": format!("c{i}"), "text": format!("Copy number {i}"), "timestamp": 1000 - i}))
        .collect();
    uti.write_history(&json!({"items": copies, "max_items": 50}).to_string());
    uti.restart("--minimized");
    uti.open_settings();
    let theme = || uti.config("config.json")["theme"].clone();
    let schemes = [("Dark", "dark", true), ("Light", "light", false)];
    let to_tab = |tab: &str| {
        for _ in 0..TABS.len() {
            if uti.state().tab == tab {
                break;
            }
            let before = uti.state().tab;
            uti.input.key(Key::Right);
            wait_for(|| uti.state().tab != before);
        }
        uti.on_tab(tab)
    };

    uti.feature("scheme");
    for (label, id, dark) in schemes {
        // What the system says must not matter.
        uti.set_dark(!dark);
        uti.check(&format!("{label} chosen"), || uti.set("Color Scheme", label));
        uti.expect("applied", dark, || uti.state().dark);
        uti.expect("saved", json!(id), || theme()["colorScheme"].clone());
        uti.restart("--minimized");
        uti.expect("also after a restart", dark, || uti.state().dark);
        uti.open_settings();
    }
    uti.check("Follow System chosen", || uti.set("Color Scheme", "Follow System"));
    for dark in [true, false] {
        uti.set_dark(dark);
        uti.expect("as the system is", dark, || uti.state().dark);
    }

    uti.feature("glass");
    let disabled = || {
        uti.state()
            .settings
            .is_some_and(|s| s.disabled.contains(&"Frosted Glass".to_string()))
    };
    uti.expect("on from the start where the desktop blurs", blurs, || uti.state().glass);
    uti.expect("elsewhere the setting cannot be used", !blurs, disabled);
    if blurs {
        uti.check("turned off", || uti.set("Frosted Glass", "false"));
        uti.expect("applied", false, || uti.state().glass);
        uti.expect("saved", json!(false), || theme()["glass"].clone());
        uti.restart("--minimized");
        uti.stays("off after a restart", || !uti.state().glass);
        uti.open_settings();
        uti.check("turned on", || uti.set("Frosted Glass", "true"));
        uti.expect("applied", true, || uti.state().glass);
    }

    if uti.desktop != Desktop::Windows {
        uti.feature("contrast");
        uti.set_high_contrast(true);
        uti.expect("high contrast is opaque", false, || uti.state().glass);
        uti.show(POINTER);
        uti.snapshot("high-contrast");
        let side = uti.snapshot_picture("high-contrast").at([3.0, 300.0]);
        uti.expect("in the picture, too", 255, || side[3]);
        uti.hide();
        uti.set_high_contrast(false);
        uti.expect("and back", blurs, || uti.state().glass);
    }

    uti.feature("shape");
    for (size, gap) in [("Minimal", 4.0), ("Wide", 8.0), ("Normal", 8.0)] {
        uti.check(&format!("{size} chosen"), || uti.set("Window Size", size));
        uti.check("shown", || uti.show(POINTER));
        // Windows trims it to whole rows for the next time only.
        uti.hide();
        uti.check("shown again", || uti.show(POINTER));
        uti.settle();
        let name = format!("shape-{size}");
        uti.snapshot(&name);
        let state = uti.state();
        let [width, height] = state.size;
        let row = state.clipboard.rows[0];
        let above = state.search.unwrap_or(state.tabs);
        let above = row[1] - above[1] - above[3];
        let gaps = [state.tabs[0], state.tabs[1], row[0], width - row[0] - row[2], above];
        uti.expect("the gaps of tabs and rows", [gap; 5], || gaps);
        if let Some([x, y, w, _]) = state.search {
            let gaps = [x, width - x - w, y - state.tabs[1] - state.tabs[3]];
            uti.expect("the gaps of the search entry", [gap; 3], || gaps);
        }
        if size == "Minimal" {
            // No key hints below the list: it ends with a whole row.
            let pitch = state.clipboard.rows[1][1] - row[1];
            let list = height - gap - row[1];
            uti.expect("whole rows and the gap below", 0.0, || list % pitch);
        }
        let picture = uti.snapshot_picture(&name);
        let corners =
            [1.0, width - 2.0].map(|x| [1.0, height - 2.0].map(|y| picture.at([x, y])[3]));
        // A bit of the shadow shows there.
        uti.expect(&format!("round corners, opacity {corners:?}"), true, || {
            corners.iter().flatten().all(|&opacity| opacity < 60)
        });
        let edges = [[width / 2.0, 1.0], [width / 2.0, height - 2.0], [1.0, height / 2.0]];
        uti.expect("and straight edges", true, || edges.iter().all(|&at| picture.at(at)[3] > 100));
        let highlight = selected(&uti);
        let corner = picture.at([highlight[0], highlight[1]]);
        let wanted = popup(false, blurs);
        uti.expect(&format!("the selected row is round, {corner:?}"), true, || {
            near(corner, wanted, 12)
        });
        uti.hide();
    }

    for glass in [false, true].into_iter().filter(|glass| blurs || !glass) {
        uti.feature("colors");
        if blurs {
            uti.set("Frosted Glass", if glass { "true" } else { "false" });
            uti.expect("the glass", glass, || uti.state().glass);
        }
        for (label, id, dark) in schemes {
            uti.feature("colors");
            uti.set("Color Scheme", label);
            uti.expect("the colors", dark, || uti.state().dark);
            let name = format!("{id}-{}", if glass { "glass" } else { "opaque" });
            let plain = popup(dark, glass);
            uti.check(&name, || uti.show(POINTER));
            for tab in TABS {
                uti.check(tab, || to_tab(tab));
                uti.settle();
                let picture = format!("{name}-{tab}");
                uti.snapshot(&picture);
                let picture = uti.snapshot_picture(&picture);
                let row = selected(&uti);
                let middle = row[1] + row[3] / 2.0;
                let side = picture.at([3.0, middle]);
                uti.expect(&format!("{tab}: background {side:?}"), true, || {
                    near(side, plain, ROUNDING)
                });
                // Where the row shows neither text nor its button.
                let drawn = picture.at([row[0] + row[2] - 5.0, middle]);
                let [r, g, b] = uti.state().accent;
                let tint = [r, g, b, if glass { 107 } else { 64 }];
                for behind in [BLACK, WHITE] {
                    let wanted = over(tint, over(plain, behind));
                    uti.expect(&format!("{tab}: selected row {drawn:?}"), true, || {
                        near(over(drawn, behind), wanted, ROUNDING)
                    });
                }
                // The worst that can be behind it.
                let behind = behind(if dark { 255 } else { 0 }, dark);
                let contrast = text_contrast(&picture, row, over(drawn, behind), behind);
                uti.expect(&format!("{tab}: text, contrast {contrast:.1}"), true, || {
                    contrast >= 4.5
                });
            }
            uti.hide();
        }
    }

    if uti.desktop != Desktop::Kwin {
        uti.feature("screen");
        let app = TextApp::start(&uti);
        app.ask(json!({"stripes": true}));
        for glass in [false, true].into_iter().filter(|glass| blurs || !glass) {
            if blurs {
                uti.set("Frosted Glass", if glass { "true" } else { "false" });
                uti.expect("the glass", glass, || uti.state().glass);
            }
            for (label, id, dark) in schemes {
                uti.set("Color Scheme", label);
                uti.expect("the colors", dark, || uti.state().dark);
                let name = format!("screen-{id}-{}", if glass { "glass" } else { "opaque" });
                uti.check(&name, || uti.show(POINTER));
                uti.settle();
                // Gray is what is left of the stripes.
                let wanted = over(popup(dark, glass), behind(128, dark));
                let tolerance = if glass { 15 } else { ROUNDING };
                let height = uti.state().size[1];
                let mut sides = Vec::new();
                // The first picture of a slow machine may be from before.
                let right = wait_for(|| {
                    uti.screenshot(&name);
                    let picture = uti.screen_picture(&name);
                    sides = (80..height as u32 - 40)
                        .step_by(5)
                        .map(|y| picture.at(uti.place([3.0, f64::from(y), 0.0, 0.0], 0.0)))
                        .collect();
                    sides.iter().all(|&side| near(side, wanted, tolerance))
                });
                let darkest = sides.iter().min().expect("a side");
                let lightest = sides.iter().max().expect("a side");
                let what = format!("{darkest:?} to {lightest:?} at the side, {wanted:?} wanted");
                uti.expect(&what, true, || right);
                uti.hide();
            }
        }
    }
    {
        let app = (uti.desktop != Desktop::Kwin).then(|| TextApp::start(&uti));
        if let Some(app) = &app {
            app.ask(json!({"stripes": true, "show": true}));
        }
        uti.set("Frosted Glass", "true");
        for (label, id, dark) in schemes {
            uti.set("Color Scheme", label);
            wait_for(|| uti.state().dark == dark);
            uti.show(POINTER);
            uti.settle();
            if dark {
                to_tab("launcher");
                uti.input.key('2');
                uti_e2e::poll(std::time::Duration::from_millis(1200), || false);
            }
            uti_e2e::poll(std::time::Duration::from_millis(1500), || false);
            uti.screenshot(&format!("show-{id}"));
            uti.hide();
        }
    }
    uti.finish();
}
