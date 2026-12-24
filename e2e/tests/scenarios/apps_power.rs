//! Generated rows: installed apps by category, one category, one app, the
//! power menu and single power actions (ADR-037), which only log their call
//! here (`UTI_DRY_POWER`).

use uti_e2e::{Desktop, Point, Uti};

const POINTER: Point = [200.0, 150.0];

#[test]
#[ignore = "needs a desktop: just e2e apps-power"]
fn apps_power() {
    let uti = Uti::start("apps-power");
    let input = &uti.input;
    let windows = uti.desktop == Desktop::Windows;
    let click = |level, text: &str| uti.click(uti.entry(level, text));
    let launched =
        |file: &str| uti.logged(&format!("DEBUG launch Some(\"{}\") {file}", uti.editor_app));
    let hidden = |what: &str| uti.check(what, || !uti.visible());

    uti.feature("rows");
    uti.show_launcher(POINTER);
    let root = uti.texts(0);
    uti.check("apps and app nodes are rows", || {
        ["Applications", "E2E Editor"].iter().all(|text| root.iter().any(|t| t == text))
    });
    uti.expect(
        "category and action nodes are rows of their own",
        ["Programming", "Power", "Lock", "Suspend", "Shut Down"],
        || root[root.len() - 5..].to_vec(),
    );

    uti.feature("browse");
    click(0, "Applications");
    if windows {
        // The Start menu has neither categories nor each app's recent files.
        click(1, "E2E Editor");
        uti.check("a click on an app launches it", || launched("None"));
    } else {
        click(1, "Programming");
        uti.hover(uti.entry(2, "E2E Editor"));
        uti.expect("the app opens its recent files on hover", Some("draft.txt".into()), || {
            uti.texts(3).into_iter().next()
        });
        uti.snapshot("apps-open");
        click(3, "draft.txt");
        let file = r#"Some("/tmp/e2e/draft.txt")"#;
        uti.check("a recent file opens with the app", || launched(file));
    }
    hidden("launching hides the popup");

    if !windows {
        uti.feature("category");
        uti.show_launcher(POINTER);
        click(0, "Programming");
        uti.check("the category node lists its apps", || {
            uti.state().levels.get(1).is_some_and(|l| l.has("E2E Editor"))
        });
    }

    uti.feature("power-list");
    uti.show_launcher(POINTER);
    click(0, "Power");
    uti.expect(
        "the power node lists every action",
        ["Lock", "Suspend", "Log Out", "Restart", "Power Off"],
        || uti.texts(1),
    );
    click(1, "Restart");
    let restart = if windows {
        "power: Restart"
    } else {
        "power: Reboot via org.gnome.SessionManager"
    };
    uti.check("Restart restarts", || uti.logged(restart));

    uti.feature("app");
    uti.show_launcher(POINTER);
    let before = uti.log().matches("DEBUG launch").count();
    click(0, "E2E Editor");
    uti.check("a click on the app node launches it", || {
        uti.log().matches("DEBUG launch").count() > before && launched("None")
    });

    if !windows {
        uti.feature("installed");
        let entry = "[Desktop Entry]\nType=Application\nName=Just Installed\nExec=true\n";
        std::fs::write(format!("{}/applications/uti-e2e-new.desktop", uti.data), entry)
            .expect("a desktop file");
        uti.show_launcher(POINTER);
        input.type_text("just inst");
        uti.expect("a new app is found", ["Just Installed"], || uti.texts(0));
    }

    // Windows' own calls have no names worth checking.
    uti.feature("power");
    for (label, line, on_windows) in [
        ("Lock", "power: Lock via org.gnome.ScreenSaver", "power: Lock"),
        ("Suspend", "power: Suspend via org.freedesktop.login1", "power: Suspend"),
        ("Shut Down", "power: Shutdown via org.gnome.SessionManager", "power: PowerOff"),
    ] {
        uti.show_launcher(POINTER);
        click(0, label);
        let line = if windows { on_windows } else { line };
        uti.check(&format!("{label}: {line}"), || uti.logged(line));
        hidden("and hides the popup");
    }

    // It is both in the tree and installed.
    uti.feature("search-once");
    uti.show_launcher(POINTER);
    input.type_text("e2e editor");
    uti.expect("search lists the app once", ["E2E Editor"], || uti.texts(0));
    uti.snapshot("apps-search");
    uti.finish();
}
