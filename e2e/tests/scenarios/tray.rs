//! The panel button of uti for GNOME, or the tray icon elsewhere, used through
//! what a panel uses.

use uti_e2e::{Desktop, TextApp, Tray, Uti};

#[test]
#[ignore = "needs a desktop: just e2e tray"]
fn tray() {
    let uti = Uti::start("tray");
    let input = &uti.input;
    let gnome = uti.desktop == Desktop::Gnome;

    uti.feature("icon");
    // In front, as something always is.
    let other = TextApp::start(&uti);
    input.type_text("typed");
    uti.expect("the other app is in front", "typed", || other.text());
    let tray = Tray::new(&uti);
    uti.check("the icon is in the panel", || tray.icon());
    if gnome {
        uti.show_tray_icon(false);
        uti.check("the setting of the extension removes it", || !tray.icon());
        uti.show_tray_icon(true);
        uti.check("and brings it back", || tray.icon());
        // As for an update, or a lock screen that turns extensions off.
        uti.enable_extension(false);
        uti.check("the extension leaves nothing in the panel", || !tray.icon());
        uti.enable_extension(true);
        uti.check("turned on again, it is back", || tray.icon());
        input.ctrl('a');
        input.ctrl('c');
        uti.expect("and records copies", ["typed"], || uti.history());
    }

    uti.feature("toggle");
    tray.click();
    uti.check("it shows the popup", || uti.shown());
    if gnome {
        // The menu takes the focus: the popup is gone before one can choose.
        tray.open();
        uti.check("opening the menu hides it", || !uti.visible());
        tray.close();
    } else {
        tray.click();
        uti.check("and hides it", || !uti.visible());
    }
    uti.stays("it stays hidden", || !uti.visible());

    uti.feature("menu");
    let menu: &[&str] = if gnome {
        &["Show/Hide", "Settings", "Check for Updates", "GitHub", "Quit"]
    } else {
        &["Show uti", "Settings\u{2026}", "Quit"]
    };
    uti.expect("its menu", menu, || tray.labels());
    tray.choose(menu[0]);
    uti.check(&format!("{} shows the popup", menu[0]), || uti.shown());
    uti.hide();
    tray.choose(menu[1]);
    uti.check("Settings opens Settings, in front", || {
        uti.state().settings.is_some_and(|s| s.active)
    });

    uti.feature("quit");
    // Settings, just opened, comes to the front once more and closes a menu.
    uti.stays("Settings stays in front", || uti.state().settings.is_some_and(|s| s.active));
    tray.choose("Quit");
    uti.check("Quit ends uti", || !uti.running());
    uti.check("without an error", || uti.ended_well());
    if gnome {
        let file = format!("{}/started by the panel", uti.data);
        uti.stays("and it does not come back", || !std::path::Path::new(&file).exists());
        tray.choose(menu[0]);
        uti.check("the menu starts it", || uti.started("started by the panel"));
    }
    uti.finish();
}
