//! Pictures of what the other scenarios do not show: every tab in each window
//! size, light and dark, in both languages, with short and long texts and with
//! none; and the pages of Settings. uti-tools compares them with those of main.

use serde_json::json;
use std::cell::Cell;
use std::time::Duration;
use uti_e2e::{poll, wait_for, Key, Uti};

const COPIES: [&str; 5] = [
    "short",
    "A long line that does not fit into any of the window sizes, not even into the wide one, however small the text is",
    "ウィンドウのどの大きさにも収まらない、とても長い日本語の文章です。ワイドでも、文字をどれだけ小さくしても収まりません。",
    "first line\nsecond line\n\nlast line",
    "<b>not bold</b> &amp; 👩‍👩‍👧‍👦 🇯🇵",
];
/// Each language with its row for reading the files again.
const LANGUAGES: [(&str, &str); 2] = [("en", "Reload Configuration"), ("ja", "設定を再読み込み")];
const COLORS: [(&str, bool); 2] = [("light", false), ("dark", true)];

#[test]
#[ignore = "needs a desktop: just e2e look"]
fn look() {
    let uti = Uti::start("look");
    let input = &uti.input;
    let reload = Cell::new(LANGUAGES[0].1);
    // Starts uti again, and waits until nothing changes by itself in a picture.
    let restart = || {
        uti.restart("--minimized");
        uti.action("debug-key", "still");
        uti.check("the icons are there", || poll(Duration::from_secs(30), || uti.state().icons));
    };
    // Uses this size and language from now on.
    let switch = |size: &str, (language, title): (&str, &'static str)| {
        let config = json!({"theme": {"size": size}, "language": language});
        uti.write_config("config.json", &config.to_string());
        let done = uti.set(reload.replace(title), "");
        done && wait_for(|| uti.state().settings.is_some_and(|s| s.rows.contains_key(title)))
    };
    let set_dark = |dark| {
        uti.set_dark(dark);
        wait_for(|| uti.state().dark == dark)
    };
    let show = || uti.show([600.0, 100.0]) && uti.state().tab == "clipboard";
    // Pictures of the three tabs.
    let tabs = |name: &str| {
        uti.snapshot(&format!("{name}-clipboard"));
        ["snippets", "launcher"].iter().all(|tab| {
            input.key(Key::Right);
            let there = wait_for(|| uti.state().tab == *tab);
            uti.snapshot(&format!("{name}-{tab}"));
            there
        })
    };

    uti.feature("popup");
    let texts = COPIES
        .iter()
        .map(ToString::to_string)
        .chain((1..=15).map(|i| format!("copy {i}")));
    let copy = |(i, text)| json!({"id": format!("c{i}"), "text": text, "timestamp": 1000 - i});
    let copies: Vec<_> = texts.enumerate().map(copy).collect();
    uti.write_history(&json!({"items": copies, "max_items": 50}).to_string());
    restart();
    uti.expect("the copies are listed", 20, || uti.state().clipboard.texts.len());
    uti.open_settings();
    for language in LANGUAGES {
        for size in ["minimal", "normal", "wide"] {
            uti.check(&format!("{size}, {}", language.0), || switch(size, language));
            for (color, dark) in COLORS {
                let name = format!("{}-{size}-{color}", language.0);
                uti.check(color, || set_dark(dark) && show());
                uti.check("every tab", || tabs(&name));
                input.key('2');
                uti.expect("a folder opens", 2, || uti.state().levels.len());
                uti.snapshot(&format!("{name}-folder"));
            }
        }
    }

    uti.feature("menus");
    set_dark(false);
    for language in LANGUAGES {
        let name = language.0;
        uti.check(name, || switch("normal", language) && show());
        input.key(Key::Right);
        input.key(Key::Right);
        wait_for(|| uti.state().tab == "launcher");
        input.key(Key::Menu);
        uti.check("the menu of an item", || uti.state().menu);
        uti.snapshot(&format!("{name}-menu"));
        input.key(Key::Escape);
        wait_for(|| !uti.state().menu);
        input.key(Key::F2);
        uti.check("its editor", || uti.state().editor.is_some());
        uti.snapshot(&format!("{name}-editor"));
        input.key(Key::Escape);
        wait_for(|| uti.state().editor.is_none());
    }
    uti.hide();

    uti.feature("settings");
    for language in LANGUAGES {
        uti.check(language.0, || switch("normal", language));
        for (color, dark) in COLORS {
            set_dark(dark);
            for page in ["general", "appearance", "snippets", "launcher", "about"] {
                uti.check(&format!("{page}, {color}"), || {
                    uti.set("page", page) && uti.state().settings.is_some_and(|s| s.page == page)
                });
                uti.snapshot_settings(&format!("{}-settings-{page}-{color}", language.0));
            }
        }
    }
    set_dark(false);

    uti.feature("empty");
    uti.write_history(r#"{"items": [], "max_items": 50}"#);
    for file in ["snippets.json", "launcher.json"] {
        uti.write_config(file, r#"{"items": []}"#);
    }
    restart();
    uti.open_settings();
    for (language, messages) in LANGUAGES.into_iter().zip([
        ["No Clipboard History", "No Apps", "No Results"],
        ["クリップボードの履歴はありません", "アプリはありません", "見つかりません"],
    ]) {
        let name = language.0;
        let says = |what: &str, message: &str| {
            uti.expect(what, Some(message.into()), || uti.state().message);
        };
        uti.check(name, || switch("normal", language) && show());
        says("without copies", messages[0]);
        uti.check("every tab", || tabs(&format!("{name}-empty")));
        says("without items", messages[1]);
        input.type_text("nothing");
        says("nothing found", messages[2]);
        uti.snapshot(&format!("{name}-no-match"));
    }
    uti.finish();
}
