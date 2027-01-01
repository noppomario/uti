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
/// What a blur leaves of the black and white stripes.
const GRAY: Color = [128, 128, 128, 255];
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
    let opacity = match (glass, dark) {
        (false, _) => 1.0,
        (true, false) => 0.60,
        (true, true) => 0.72,
    };
    let [r, g, b, _] = background(dark);
    [r, g, b, (opacity * 255.0_f64).round() as u8]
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
    let at_first = uti.config("config.json");
    uti.restart("--minimized");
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

    uti.feature("icons");
    // A picture fails if an icon in it is missing.
    uti.check("shown", || uti.show(POINTER));
    for tab in TABS {
        uti.check(tab, || to_tab(tab));
        uti.snapshot(&format!("icons-{tab}"));
    }
    if uti.desktop == Desktop::Kwin {
        uti.expect("also with the icon theme of KDE", "breeze", || uti.state().icon_theme);
    }

    uti.feature("hints");
    let texts = || uti.state().hints.into_iter().map(|hint| hint.text).collect::<Vec<_>>();
    let hints = [
        ("en", ["1–9 Choose", "Right-click Menu", "Ctrl+?", "Keys"]),
        ("ja", ["1–9 選択", "右クリック メニュー", "Ctrl+?", "キー一覧"]),
    ];
    // The container of Hyprland has no Japanese font: boxes instead, which are wider.
    let fonts = if uti.desktop == Desktop::Hyprland {
        1
    } else {
        2
    };
    for (language, all) in hints.into_iter().take(fonts) {
        // The narrowest that the edges can be dragged to.
        for (width, shown) in [(200, &all[1..3]), (320, &all[..])] {
            let mut config = at_first.clone();
            config["language"] = json!(language);
            config["theme"]["windowSizes"] = json!({"normal": [width, 580]});
            uti.write_config("config.json", &config.to_string());
            uti.restart("--minimized");
            uti.check(&format!("{language}, {width} wide"), || uti.show(POINTER));
            for tab in TABS {
                uti.check(tab, || to_tab(tab));
                uti.expect("the hints, not cut", shown, texts);
            }
            uti.expect("side by side inside the popup", true, || {
                let state = uti.state();
                let ends = state.hints.iter().map(|hint| hint.rect[0] + hint.rect[2]);
                let next = state.hints.iter().skip(1).map(|hint| hint.rect[0]);
                ends.zip(next.chain([state.size[0]])).all(|(end, next)| end < next)
            });
            uti.snapshot(&format!("hints-{language}-{width}"));
        }
    }
    uti.write_config("config.json", &at_first.to_string());
    uti.restart("--minimized");
    uti.check("shown again", || uti.show(POINTER));
    uti.settle();
    uti.click(uti.state().hints.pop().expect("a hint").rect);
    uti.check("a click on the last one lists the keys", || {
        uti.state().settings.is_some_and(|s| s.active && s.shortcuts)
    });
    uti.close_settings();
    uti.open_settings();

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
        let focus = || uti.state().settings.and_then(|s| s.focus);
        uti.check("its page", || uti.set("page", "appearance"));
        uti.check("its row", || uti.set("focus", "Frosted Glass"));
        uti.expect("with the keyboard on it", Some("Frosted Glass".into()), focus);
        for on in [false, true] {
            uti.input.key(' ');
            uti.expect("Space changes it each time", on, || uti.state().glass);
        }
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
    for (size, gap, wide) in [("Minimal", 4.0, 300.0), ("Wide", 8.0, 500.0), ("Normal", 8.0, 320.0)]
    {
        uti.check(&format!("{size} chosen"), || uti.set("Window Size", size));
        uti.check("shown", || uti.show(POINTER));
        uti.expect("as wide as chosen", wide, || uti.state().size[0]);
        uti.settle();
        uti.expect("key hints, except in Minimal", size != "Minimal", || {
            !uti.state().hints.is_empty()
        });
        if size == "Minimal" {
            // No key hints below the list: it ends with a whole row.
            uti.expect("whole rows and the gap below", 0.0, || {
                let state = uti.state();
                let rows = state.clipboard.rows;
                (state.size[1] - gap - rows[0][1]) % (rows[1][1] - rows[0][1])
            });
        }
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
                let behind = if dark { WHITE } else { BLACK };
                let contrast = text_contrast(&picture, row, over(drawn, behind), behind);
                uti.expect(&format!("{tab}: text, contrast {contrast:.1}"), true, || {
                    contrast >= 4.5
                });
            }
            // Selected by the pointer, which opens it but stays in this list.
            uti.hover(uti.entry(0, "Dev"));
            uti.expect("a folder opens", 2, || uti.state().levels.len());
            uti.settle();
            let picture = format!("{name}-open");
            uti.snapshot(&picture);
            let [x, y, width, height] = selected(&uti);
            let drawn = uti.snapshot_picture(&picture).at([x + width - 5.0, y + height / 2.0]);
            let [r, g, b] = uti.state().accent;
            let wanted = over([r, g, b, if glass { 107 } else { 64 }], over(plain, BLACK));
            uti.expect(&format!("its row stays selected, {drawn:?}"), true, || {
                near(over(drawn, BLACK), wanted, ROUNDING)
            });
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
                let wanted = over(popup(dark, glass), GRAY);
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
                // A folder opens in a window of its own, which has to be blurred, too.
                let opaque = !glass || uti.desktop == Desktop::Hyprland;
                let [r, g, b, _] = background(dark);
                let opacity = if opaque {
                    255
                } else if dark {
                    194
                } else {
                    168
                };
                let wanted = over([r, g, b, opacity], GRAY);
                uti.check("a folder", || to_tab("launcher"));
                uti.input.key('2');
                uti.expect("opens", 2, || uti.state().levels.len());
                uti.settle();
                if glass {
                    // Only what changed is drawn again. Above and below a separator, where
                    // the last tab had texts, nothing of them may be left.
                    // The stripes are not all gone in the blur of Hyprland, but far from a text.
                    let mut left = None;
                    let clean = wait_for(|| {
                        let level = &uti.state().levels[0];
                        let gaps =
                            level.texts.iter().zip(&level.rows).filter(|(t, _)| t.is_empty());
                        uti.screenshot(&format!("{name}-gaps"));
                        let picture = uti.screen_picture(&format!("{name}-gaps"));
                        left = gaps
                            .flat_map(|(_, &[x, y, width, height])| {
                                let lines = [y, y + 1.0, y + height - 2.0, y + height - 1.0];
                                lines.into_iter().flat_map(move |y| {
                                    (10..width as u32 - 10).map(move |dx| [x + f64::from(dx), y])
                                })
                            })
                            .map(|[x, y]| picture.at(uti.place([x, y, 0.0, 0.0], 0.0)))
                            .find(|&color| !near(color, over(popup(dark, glass), GRAY), 60));
                        left.is_none()
                    });
                    uti.expect(&format!("nothing left of the last tab, {left:?}"), true, || clean);
                }
                let mut side = BLACK;
                let right = wait_for(|| {
                    let rows = &uti.state().levels[1].rows;
                    let (first, last) = (rows[0], rows[rows.len() - 1]);
                    uti.screenshot(&format!("{name}-folder"));
                    let picture = uti.screen_picture(&format!("{name}-folder"));
                    (first[1] as u32..(last[1] + last[3]) as u32).step_by(3).all(|y| {
                        side = picture.at(uti.place([first[0] - 4.0, f64::from(y), 0.0, 0.0], 0.0));
                        near(side, wanted, tolerance)
                    })
                });
                uti.expect(&format!("drawn as {side:?}, {wanted:?} wanted"), true, || right);
                uti.hide();
            }
        }
    }
    uti.finish();
}
