//! A hotkey in place of double Ctrl (`hotkey` in config.json, Windows).

use uti_e2e::{Key, TextApp, Triggers, Uti, LEFT_CTRL};

/// Evdev codes.
const ALT: u16 = 56;
const U: u16 = 22;

#[test]
#[ignore = "needs a desktop: just e2e hotkey"]
fn hotkey() {
    let uti = Uti::start("hotkey");
    let triggers = Triggers::new();
    let other = TextApp::start(&uti);
    let restart_with = |hotkey: &str| {
        uti.write_config("config.json", &format!(r#"{{"language": "en", "hotkey": "{hotkey}"}}"#));
        uti.restart("--minimized");
    };
    let press = || {
        let (down, up) = ([LEFT_CTRL, ALT, U], [U, ALT, LEFT_CTRL]);
        triggers.play(&[down.map(|c| (c, true, 20)), up.map(|c| (c, false, 20))].concat());
    };

    uti.feature("shows");
    restart_with("Ctrl+Alt+U");
    uti.check("Ctrl+Alt+U shows it", || uti.open([300.0, 120.0], press));
    uti.input.key(Key::Right);
    uti.check("with the keyboard", || uti.on_tab("snippets"));
    press();
    uti.check("and hides it", || !uti.visible());
    uti.expect("the other app gets nothing of it", "", || other.text());

    uti.feature("instead");
    triggers.double_ctrl();
    uti.stays("double Ctrl does nothing then", || !uti.visible());

    uti.feature("invalid");
    restart_with("Ctrl+Nonsense");
    triggers.double_ctrl();
    uti.check("with a hotkey that does not exist, double Ctrl works", || uti.visible());
    uti.finish();
}
