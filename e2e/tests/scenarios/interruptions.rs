//! Something happens elsewhere while something is open in uti: what is open
//! stays as it is, and the next key or click still goes to the same item.

use serde_json::Value;
use uti_e2e::{children, names, wait_for, Desktop, Key, Point, Triggers, Uti};

/// Room on the left for the editor and the palette.
const POINTER: Point = [600.0, 150.0];

/// What can be open. Whatever new opens in or beside the popup belongs here.
const SITUATIONS: [&str; 10] = [
    "pinned",
    "copies found",
    "menu of a copy",
    "launcher rows found",
    "open folder",
    "menu of a launcher row",
    "editor",
    "palette",
    "drag",
    "question",
];

/// Opens the popup unpinned, on the tab where `situation` is, and opens that.
fn open(uti: &Uti, situation: &str) {
    let input = &uti.input;
    uti.show(POINTER);
    let pin = || {
        let pinned = uti.state().pinned;
        uti.click([uti.state().size[0] - 32.0, 14.0, 20.0, 20.0]);
        wait_for(|| uti.state().pinned != pinned);
        uti.settle();
    };
    if uti.state().pinned {
        pin();
    }
    if !["pinned", "copies found", "menu of a copy"].contains(&situation) {
        uti.click_tab(2);
        uti.on_tab("launcher");
    }
    let palette = || uti.state().palette.is_some_and(|p| p.visible);
    let second = || {
        // The first key may only come back from the pin or the search.
        let second = || uti.state().clipboard.selected == Some(1);
        (0..2).any(|_| {
            input.key(Key::Down);
            uti.settle();
            second()
        })
    };
    let opened = match situation {
        "pinned" => {
            pin();
            second() && uti.state().pinned
        },
        "copies found" => {
            input.type_text("copy");
            wait_for(|| uti.state().query == "copy") && second()
        },
        "menu of a copy" => {
            uti.settle();
            uti.menu(uti.state().clipboard.rows[1]).iter().any(|a| a == "delete")
        },
        "launcher rows found" => {
            input.type_text("writer");
            wait_for(|| uti.texts(0) == ["Writer"])
        },
        "open folder" => {
            uti.click(uti.entry(0, "Dev"));
            uti.select(1, "Terminal");
            uti.state().levels.len() == 2
        },
        "menu of a launcher row" => {
            uti.menu(uti.entry(0, "Settings")).iter().any(|a| a == "delete")
        },
        "editor" => {
            uti.select(0, "Files");
            input.key(Key::F2);
            wait_for(|| uti.state().editor.is_some_and(|e| e.visible));
            uti.settle();
            input.type_text("My files");
            wait_for(|| uti.state().editor.is_some_and(|e| e.fields["name"].text == "My files"))
        },
        "palette" => {
            uti.menu(uti.entry(0, "Files"));
            uti.pick("all-items");
            wait_for(palette);
            input.key(Key::Down);
            wait_for(|| uti.state().palette.is_some_and(|p| p.selected == Some(1)))
        },
        "drag" => {
            pin();
            let to = uti.place(uti.entry(0, "Dev"), 0.2);
            uti.begin_drag(uti.place(uti.entry(0, "Power"), 0.5));
            input.glide(to);
            wait_for(|| uti.over(|d| d.list == 0 && d.line.is_some()))
        },
        "question" => {
            uti.menu(uti.entry(0, "Office"));
            uti.pick("delete");
            wait_for(|| uti.state().dialog)
        },
        other => panic!("no situation {other}"),
    };
    assert!(opened, "{situation} is open: {:?}", uti.state());
    uti.settle();
}

/// What is open and selected in the tab that is shown. Copies by their text: the
/// rows move down for a new one. No places: new rows get theirs a moment later,
/// and a click then tells whether it is right.
fn look(uti: &Uti) -> Value {
    let mut look = uti.look();
    look["snippets"].take();
    // Told late, and a level may be opened again under the pointer.
    look["hovered"].take();
    // True for a moment after each change of the picture.
    look["drawing"].take();
    // On Windows they arrive some seconds after the start.
    look["icons"].take();
    // The offer to undo what the situation before deleted ends by itself.
    look["told"].take();
    look["undo"].take();
    let clipboard = look["clipboard"].take();
    if look["tab"] == "clipboard" {
        look["levels"].take();
        let selected = clipboard["selected"].as_u64().map(|row| row as usize);
        look["clipboard"] = selected.map_or(Value::Null, |row| clipboard["texts"][row].clone());
    }
    for level in look["levels"].as_array_mut().into_iter().flatten() {
        level["rows"].take();
    }
    look
}

/// What is saved.
fn saved(uti: &Uti) -> [Value; 2] {
    ["launcher.json", "snippets.json"].map(|name| uti.config(name))
}

#[test]
#[ignore = "needs a desktop: just e2e interruptions"]
fn interruptions() {
    let uti = Uti::start("interruptions");
    // Devices for uti-daemon, which opens them again after it was restarted.
    let _triggers = Triggers::new();
    let input = &uti.input;
    let windows = uti.desktop == Desktop::Windows;
    let items = || uti.items("launcher.json");
    let app = format!("{}/applications/uti-e2e-new.desktop", uti.data);
    let mut copies = 0;
    let mut copy = || {
        copies += 1;
        uti.told("ClipboardText", || uti.copy_elsewhere(&format!("copy {copies}")))
    };
    assert!((0..3).all(|_| copy()), "copies of other apps are recorded");

    for situation in SITUATIONS {
        // Windows gives a drag all keys and buttons: nothing can hide uti then.
        if !(windows && situation == "drag") {
            uti.feature("hide");
            let before = saved(&uti);
            open(&uti, situation);
            uti.hide();
            if situation == "drag" {
                input.button(false);
            }
            uti.check(&format!("{situation}: hidden"), || !uti.visible());
            uti.show(POINTER);
            uti.check(&format!("{situation}: nothing is open when shown again"), || {
                let s = uti.state();
                let open =
                    s.menu || s.drag || s.dialog || s.editor.is_some() || s.palette.is_some();
                s.visible && !open && s.levels.len() == 1 && s.query.is_empty()
            });
            uti.expect(&format!("{situation}: nothing is changed"), before, || saved(&uti));
        }

        open(&uti, situation);
        let before = look(&uti);
        // The text that the next key is for.
        let chosen = before["clipboard"].as_str().unwrap_or_default().to_owned();
        let same = |feature: &str, came: bool| {
            uti.feature(feature);
            uti.check(&format!("{situation}: uti is told"), || came);
            uti.settle();
            uti.check(&format!("{situation}: stays as it is"), || look(&uti) == before);
            let now = look(&uti);
            for (key, was) in before.as_object().expect("a state") {
                if now[key] != *was {
                    eprintln!("{key} was {was}, now {}", now[key]);
                }
            }
        };
        same("copy", copy());
        if !windows {
            let entry = "[Desktop Entry]\nType=Application\nName=Just Installed\nExec=true\n";
            same("apps", uti.told("AppsChanged", || std::fs::write(&app, entry).expect("an app")));
        }
        let refresh = || uti.action("debug-key", "refresh-launcher");
        same("recent", uti.told("LauncherRefresh", refresh));
        if !windows {
            let back = || {
                if uti.desktop == Desktop::Gnome {
                    uti.enable_extension(false);
                    uti.enable_extension(true);
                } else {
                    uti.restart_daemon();
                }
            };
            same("reconnect", uti.told("ServicesAppeared", back));
        }

        uti.feature("act");
        uti.stays(&format!("{situation}: nothing changes later"), || {
            let now = look(&uti);
            if now != before {
                eprintln!("was {before}, now {now}");
            }
            now == before
        });
        let does = |what: &str, done: &dyn Fn() -> bool| {
            uti.check(&format!("{situation}: {what}"), done);
        };
        match situation {
            "pinned" | "copies found" => {
                input.key(Key::Enter);
                uti.expect(&format!("{situation}: Enter picks it"), chosen, || uti.copied(POINTER));
            },
            "menu of a copy" => {
                let count = uti.history().len();
                uti.pick("delete");
                does("Delete deletes that one", &|| {
                    let history = uti.history();
                    history.len() + 1 == count && !history.contains(&chosen)
                });
            },
            "launcher rows found" => {
                input.key(Key::Enter);
                does("Enter starts it", &|| uti.started("started writer"));
            },
            "open folder" => {
                input.click();
                does("a click starts it", &|| uti.started("started terminal"));
            },
            "menu of a launcher row" => {
                let mut left = names(&items());
                left.retain(|name| name != "Settings");
                uti.pick("delete");
                does("Delete deletes that one", &|| names(&items()) == left);
            },
            "editor" => {
                input.key(Key::Enter);
                does("Enter saves it", &|| names(&items())[0] == "My files");
                // As it was, for the next.
                uti.select(0, "My files");
                input.key(Key::F2);
                wait_for(|| uti.state().editor.is_some_and(|e| e.visible));
                uti.settle();
                input.type_text("Files");
                input.key(Key::Enter);
                wait_for(|| names(&items())[0] == "Files");
            },
            "palette" => {
                input.key(Key::Enter);
                does("Enter adds it", &|| names(&items())[..2] == ["separator", "Files"]);
            },
            "drag" => {
                uti.end_drag();
                does("it drops where the line was", &|| {
                    names(&items()).windows(2).any(|pair| pair == ["power", "Dev"])
                });
            },
            "question" => {
                // From Cancel to Delete.
                input.key(Key::Tab);
                input.key(Key::Enter);
                does("Enter deletes the folder", &|| children(&items(), "Office").is_empty());
            },
            other => panic!("no situation {other}"),
        }
        uti.hide();
        let _ = std::fs::remove_file(&app);
    }
    uti.finish();
}
