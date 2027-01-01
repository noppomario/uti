//! The Settings window: every row does what it says at once, and is kept.

use serde_json::{json, Value};
use std::fs;
use uti_e2e::{names, Desktop, Key, Point, Uti};

const POINTER: Point = [100.0, 60.0];
const FILES: [&str; 3] = ["config.json", "snippets.json", "launcher.json"];

#[test]
#[ignore = "needs a desktop: just e2e settings"]
fn settings() {
    let uti = Uti::start("settings");
    let input = &uti.input;
    let theme = || uti.config("config.json")["theme"].clone();
    let width = || uti.state().size[0];
    let title = || uti.state().settings.map(|s| s.title).unwrap_or_default();
    let value = |row: &str| -> Option<Value> { uti.state().settings?.rows.get(row).cloned() };

    uti.feature("open");
    uti.check("Settings opens in front", || uti.open_settings());
    for row in [
        "Launch at Login",
        "Display Language",
        "Keyboard Shortcuts",
        "Double-Click Desktop to Show",
        "Right-Click While Holding Left to Show",
        "History Limit",
        "Open Config Folder",
        "Reload Configuration",
        "Window Size",
        "Custom Size",
        "Scrollbar",
        "Edit snippets.json",
        "Add Items",
        "Edit launcher.json",
        "Reset to Default",
        "Version",
        "Check for Updates",
        "GitHub",
    ] {
        uti.check(&format!("has \"{row}\""), || value(row).is_some());
    }
    uti.screenshot("settings-general");

    uti.feature("keys");
    input.ctrl('w');
    uti.check("Ctrl+W closes Settings", || uti.state().settings.is_none());
    uti.show(POINTER);
    input.ctrl(',');
    uti.check("Ctrl+, in the popup opens it", || {
        uti.state().settings.is_some_and(|s| s.active)
    });
    uti.check("and the popup goes", || !uti.visible());
    uti.close_settings();
    uti.show(POINTER);
    input.ctrl('w');
    uti.check("Ctrl+W hides the popup", || !uti.visible());
    uti.open_settings();

    uti.feature("shortcuts");
    let listed = || uti.state().settings.is_some_and(|s| s.active && s.shortcuts);
    uti.check("pressed", || uti.set("Keyboard Shortcuts", ""));
    uti.check("the keys are listed", listed);
    uti.snapshot_settings("settings-shortcuts");
    input.key(Key::Escape);
    uti.check("Esc closes the list", || !listed());
    uti.close_settings();
    uti.check("the popup is shown", || uti.show(POINTER));
    input.ctrl('?');
    uti.check("Ctrl+? lists them from there, too", listed);
    input.key(Key::Escape);
    uti.check("Settings stays", || uti.state().settings.is_some_and(|s| !s.shortcuts));

    uti.feature("autostart");
    uti.expect("off at first", Some(json!(false)), || value("Launch at Login"));
    uti.expect("nothing starts uti", None::<String>, || uti.autostart());
    uti.check("turned on", || uti.set("Launch at Login", "true"));
    uti.check("the session starts uti hidden", || {
        uti.autostart()
            .is_some_and(|line| line.replace(".exe\"", "").contains("uti --minimized"))
    });
    uti.check("turned off", || uti.set("Launch at Login", "false"));
    uti.expect("nothing starts uti", None::<String>, || uti.autostart());
    if uti.desktop != Desktop::Windows {
        // A file where the folder has to be.
        let folder = uti.config_path("../autostart");
        fs::remove_dir(&folder).expect("the empty folder");
        fs::write(&folder, "").expect("a file");
        uti.set("Launch at Login", "true");
        uti.expect("a failure is told", Some("Could not change Launch at Login".into()), || {
            uti.state().settings.and_then(|s| s.told)
        });
        uti.expect("and the switch goes back", Some(json!(false)), || value("Launch at Login"));
        fs::remove_file(&folder).expect("removed");
    }

    uti.feature("size");
    for (label, id, wide) in [
        ("Minimal", "minimal", 300.0),
        ("Wide", "wide", 500.0),
        ("Normal", "normal", 320.0),
    ] {
        uti.check(&format!("{label} chosen"), || uti.set("Window Size", label));
        uti.check("the popup opens over Settings", || uti.show(POINTER));
        uti.expect(&format!("{label}: its width"), wide, width);
        uti.expect("saved", json!(id), || theme()["size"].clone());
        let search_shown = id != "minimal";
        uti.expect("the search entry, unless minimal", search_shown, || uti.state().search_shown);
        input.key(Key::Right);
        uti.check("the arrow keys change tabs", || uti.on_tab("snippets"));
        input.type_text("gam");
        uti.expect("typing arrives", "gam", || uti.state().query);
        uti.expect("and searches", ["Gamma"], || uti.state().snippets.texts);
        uti.screenshot(&format!("settings-size-{id}"));
        input.key(Key::Escape);
        uti.expect("Escape shows all again", 4, || uti.state().snippets.texts.len());
        if !search_shown {
            for pinned in [true, false] {
                uti.click([uti.state().size[0] - 32.0, 14.0, 20.0, 20.0]);
                uti.expect("a click on the pin", pinned, || uti.state().pinned);
            }
            uti.expect("the pin has the focus", "Pin", || uti.state().focus);
            input.type_text("gam");
            uti.expect("typing arrives from there, too", "gam", || uti.state().query);
            input.key(Key::Escape);
            uti.expect("Escape empties it", "", || uti.state().query);
        }
        // Without the search entry the rows move up again.
        uti.expect("and the search entry as before", search_shown, || uti.state().search_shown);
        uti.settle();
        uti.click(uti.state().snippets.rows[2]);
        uti.check("a click picks", || !uti.visible());
        uti.expect("the row under the pointer", "Gamma", || uti.copied(POINTER));
    }

    uti.feature("scrollbar");
    for (label, id) in [("Always", "always"), ("Hidden", "hidden"), ("Overlay", "overlay")] {
        uti.check(&format!("{label} chosen"), || uti.set("Scrollbar", label));
        uti.expect("shown", Some(id.into()), || uti.state().scrollbar);
        uti.expect("saved", json!(id), || theme()["scrollbar"].clone());
    }

    uti.feature("color");
    for (dark, name) in [(true, "dark"), (false, "light")] {
        uti.set_dark(dark);
        uti.expect(&format!("{name} as soon as the system is"), dark, || uti.state().dark);
        uti.expect("with text to match", dark, || uti.state().light_text);
        uti.screenshot(&format!("settings-{name}"));
    }

    uti.feature("language");
    uti.open_settings();
    uti.check("Japanese chosen", || uti.set("Display Language", "Japanese"));
    uti.expect("Settings is in Japanese", "uti 設定", title);
    uti.check("its rows too", || value("ウィンドウサイズ").is_some());
    let tips = ["クリップボード", "スニペット", "ランチャー"];
    uti.expect("and the popup", tips, || uti.state().tab_tips);
    uti.screenshot("settings-japanese");
    uti.check("the popup opens over Settings", || uti.show(POINTER));
    uti.expect("its hints are Japanese, too", Some("キー一覧".into()), || {
        uti.state().hints.pop().map(|hint| hint.text)
    });
    uti.restart("--minimized");
    uti.expect("also after a restart", tips, || uti.state().tab_tips);
    uti.open_settings();
    uti.check("English chosen", || uti.set("表示言語", "English"));
    uti.expect("and back", "uti Settings", title);

    uti.feature("open-files");
    let folder = uti.config_path("");
    for (row, opened) in [
        ("Edit snippets.json", uti.config_path("snippets.json")),
        ("Edit launcher.json", uti.config_path("launcher.json")),
        ("Open Config Folder", folder.trim_end_matches('/').into()),
        ("GitHub", "https://github.com/noppomario/uti".into()),
    ] {
        uti.check(&format!("{row} opens it"), || {
            uti.set(row, "") && uti.logged(&format!("open: {opened}\n"))
        });
    }

    uti.feature("updates");
    let updates = || {
        let log = uti.log();
        let software = log.matches("DEBUG spawn [\"gnome-software\", \"--mode=updates\"]\n");
        let failed = log.matches("DEBUG spawn [\"gnome-software\", \"--mode=updates\"]\nFailed");
        software.count() - failed.count()
            + log.lines().filter(|l| l.ends_with("/uti/releases")).count()
    };
    uti.set("Check for Updates", "");
    uti.expect("from Settings", 1, updates);
    // The panel menu of the extension sends this.
    uti.action("check-updates", "");
    uti.expect("from the panel", 2, updates);

    uti.feature("reload");
    // By hand, and not told uti yet: a change in Settings keeps it.
    let mut by_hand = uti.config("config.json");
    by_hand["clipboardHistoryLimit"] = json!(70);
    uti.write_config("config.json", &by_hand.to_string());
    uti.check("a setting is changed", || uti.set("Scrollbar", "Always"));
    uti.expect("saved with what was written by hand", (json!("always"), json!(70)), || {
        (
            theme()["scrollbar"].clone(),
            uti.config("config.json")["clipboardHistoryLimit"].clone(),
        )
    });
    let mut changed = uti.config("config.json");
    changed["theme"]["size"] = json!("wide");
    uti.write_config("config.json", &changed.to_string());
    let snippets = r#"{"items": [{"id": "x", "label": "By hand", "value": "edited"}]}"#;
    uti.write_config("snippets.json", snippets);
    uti.check("pressed after editing the files", || uti.set("Reload Configuration", ""));
    uti.expect("snippets.json is read", ["edited"], || uti.state().snippets.texts);
    uti.expect("config.json is read", Some(json!("Wide")), || value("Window Size"));
    uti.show(POINTER);
    uti.expect("and applied", 500.0, width);
    uti.hide();
    let told = || uti.state().settings.and_then(|s| s.told);
    let rows = uti.texts(0);
    let launcher = fs::read_to_string(uti.config_path("launcher.json")).expect("the items");
    uti.write_config("launcher.json", &launcher.replacen("\"Files\"", "\"My own\"", 1));
    uti.set("Reload Configuration", "");
    let own = || uti.texts(0).first().is_some_and(|text| text == "My own");
    uti.check("launcher.json is read", own);
    for name in FILES {
        uti.write_config(name, "{ \"items\": [], }");
    }
    uti.set("Reload Configuration", "");
    let not_loaded = "Not loaded because of errors: config.json, snippets.json, launcher.json";
    uti.expect("files with errors are named", Some(not_loaded.into()), told);
    uti.expect("the settings stay", Some(json!("Wide")), || value("Window Size"));
    uti.expect("the snippets, too", ["edited"], || uti.state().snippets.texts);
    uti.check("and the items of the Launcher", own);
    uti.write_config("launcher.json", &launcher);
    uti.set("Reload Configuration", "");
    uti.expect("corrected, it is read again", rows, || uti.texts(0));
    uti.write_config("config.json", &changed.to_string());
    uti.write_config("snippets.json", snippets);

    uti.feature("reset-launcher");
    let items = || uti.items("launcher.json");
    let asks = || uti.state().settings.is_some_and(|s| s.dialog);
    let before = items();
    uti.open_settings();
    uti.set("Reset to Default", "");
    uti.check("asks first", asks);
    uti.snapshot_settings("settings-reset");
    input.key(Key::Escape);
    uti.check("Escape closes the question", || uti.state().settings.is_some() && !asks());
    uti.stays("and keeps the items", || items() == before);
    let mine = r#"{"items": [{"type": "command", "name": "Mine", "command": "true"}]}"#;
    uti.write_config("launcher.json", mine);
    uti.set("Reload Configuration", "");
    uti.expect("items of my own", ["Mine"], || uti.texts(0));
    uti.set("Reset to Default", "");
    uti.check("asks again", asks);
    // Until it has come in, and takes keys.
    uti.snapshot_settings("settings-reset-again");
    // From Cancel to Reset.
    input.key(Key::Tab);
    input.key(Key::Enter);
    uti.check("confirmed, the defaults are back", || {
        items().len() > 3 && !names(&items()).iter().any(|n| n == "Mine")
    });

    // Broken by hand: uti works, and nothing written there is lost.
    uti.feature("broken-files");
    let read = |name: &str| fs::read_to_string(uti.config_path(name)).unwrap_or_default();
    for name in FILES {
        uti.write_config(name, &format!("{{ \"broken {name}"));
    }
    uti.write_history("{ \"broken history");
    uti.restart("--minimized");
    uti.check("starts", || uti.show(POINTER));
    uti.expect("with the default size", 320.0, width);
    uti.check("without the broken contents", || {
        let state = uti.state();
        state.clipboard.texts.is_empty() && state.snippets.texts.is_empty()
    });
    uti.hide();
    uti.open_settings();
    uti.check("settings can be changed", || uti.set("Window Size", "Wide"));
    uti.expect("and are saved", json!("wide"), || theme()["size"].clone());
    for name in ["config.json", "snippets.json"] {
        uti.expect(
            &format!("the broken {name} is kept beside"),
            format!("{{ \"broken {name}"),
            || read(&format!("{name}.broken")),
        );
    }
    uti.expect("the broken history, too", "{ \"broken history", || {
        fs::read_to_string(uti.history_path() + ".broken").unwrap_or_default()
    });
    uti.expect("launcher.json is left alone", "{ \"broken launcher.json", || {
        read("launcher.json")
    });
    uti.check("and Settings says so", || {
        value("launcher.json has errors, so items cannot be edited").is_some()
    });

    // A folder can be neither read nor copied.
    let file = uti.config_path("snippets.json");
    uti_e2e::wait_for(|| fs::remove_file(&file).is_ok());
    fs::create_dir(&file).expect("a folder in its place");
    fs::write(format!("{file}/inside"), "mine").expect("a file in it");
    uti.restart("--minimized");
    uti.check("starts with a file it cannot read", || uti.show(POINTER));
    uti.hide();
    uti.expect("and leaves that alone", "mine", || read("snippets.json/inside"));
    fs::remove_dir_all(&file).expect("the folder goes");

    uti.feature("first-start");
    for path in FILES.map(|name| uti.config_path(name)).into_iter().chain([uti.history_path()]) {
        // Windows may still hold one for a moment.
        uti_e2e::wait_for(|| fs::remove_file(&path).is_ok() || !fs::exists(&path).unwrap_or(true));
    }
    uti.restart("--minimized");
    uti.check("starts without any files", || uti.show(POINTER));
    uti.expect("with the default size", 320.0, width);
    uti.check("the Launcher has its default items", || uti.texts(0).len() > 3);
    uti.screenshot("settings-first-start");
    assert!(
        uti.desktop != Desktop::Windows || uti.autostart().is_none(),
        "nothing left behind"
    );
    uti.finish();
}
