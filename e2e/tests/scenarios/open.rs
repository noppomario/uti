//! Opening and closing: what counts as double Ctrl, the command line, screen
//! edges, speed, and the daemon starting later.

use std::time::Instant;
use uti_e2e::{
    wait_for, Desktop, Key, Point, TextApp, Triggers, Uti, LEFT_CTRL as L, RIGHT_CTRL as R,
};

const POINTER: Point = [300.0, 120.0];
/// Evdev codes.
const C: u16 = 46;
const V: u16 = 47;

#[test]
#[ignore = "needs a desktop: just e2e open"]
fn open() {
    let uti = Uti::start("open");
    let input = &uti.input;
    let triggers = Triggers::new();
    let other = TextApp::start(&uti);
    let toggle = || triggers.double_ctrl();
    let open = |pointer| uti.open(pointer, toggle);

    uti.feature("double-ctrl");
    for (name, first, second) in [("left", L, L), ("right", R, R), ("one of each", L, R)] {
        uti.check(&format!("{name} Ctrl opens it"), || {
            uti.open(POINTER, || triggers.ctrls(first, second))
        });
        triggers.ctrls(first, second);
        uti.check("and closes it", || !uti.visible());
    }

    // Only the real daemon sees keys.
    if triggers.are_devices() {
        uti.feature("not-double-ctrl");
        let tap = |wait| [(L, true, 50), (L, false, wait)];
        let with = |key| [(L, true, 30), (key, true, 30), (key, false, 30), (L, false, 60)];
        for (name, steps) in [
            ("one tap", tap(0).to_vec()),
            ("two slow taps", [tap(500), tap(0)].concat()),
            ("a held Ctrl", [[(L, true, 700), (L, false, 50)], tap(0)].concat()),
            ("Ctrl+C, Ctrl+V", [with(C), with(V)].concat()),
            (
                "a key between the taps",
                [&tap(40)[..], &[(C, true, 30), (C, false, 40)], &tap(0)].concat(),
            ),
            (
                "both Ctrls held together",
                vec![(L, true, 40), (R, true, 40), (L, false, 40), (R, false, 0)],
            ),
            (
                "two taps while another key is held",
                [&[(C, true, 60)], &tap(60)[..], &tap(60), &[(C, false, 0)]].concat(),
            ),
        ] {
            triggers.play(&steps);
            // Also long enough that its taps do not count for the next.
            uti.stays(&format!("{name} does not open it"), || !uti.visible());
        }
        uti.feature("triple-ctrl");
        triggers.play(&[(L, true, 40), (L, false, 60)].repeat(3));
        uti.check("three quick taps open it", || uti.shown());
        uti.stays("once", || uti.visible());
        uti.hide();
    }

    uti.feature("command-line");
    let version = uti.run("--version");
    uti.check(&format!("uti --version prints it: {}", version.trim()), || {
        let number = version.trim().strip_prefix("uti ").unwrap_or_default();
        number.split('.').filter(|n| n.parse::<u32>().is_ok()).count() == 3
    });
    uti.run("--toggle");
    uti.check("uti --toggle opens the running uti", || uti.shown());
    uti.run("--toggle");
    uti.check("and closes it", || !uti.visible());
    uti.run("--minimized");
    uti.stays("a second start at login shows nothing", || !uti.visible());
    uti.run("");
    uti.check("a second start shows it", || uti.visible());
    uti.hide();
    uti.run("--settings");
    // GNOME lets a program started in the background open windows, not focus them.
    uti.check("uti --settings opens Settings", || {
        uti.state().settings.is_some_and(|s| s.active || uti.desktop == Desktop::Gnome)
    });

    uti.feature("cold-start");
    for (args, visible, settings) in [
        ("", true, false),
        ("--toggle", true, false),
        ("--settings", false, true),
        ("--minimized", false, false),
    ] {
        uti.restart(args);
        uti.expect(
            &format!("uti {args} without one running (popup, Settings)"),
            (visible, settings),
            || (uti.visible(), uti.state().settings.is_some()),
        );
        uti.check("with its contents", || !uti.texts(0).is_empty());
    }

    // All of it stays on the screen: its tabs answer.
    uti.feature("screen-edges");
    let [width, height] = uti.monitor;
    // Not in GNOME's hot corner, below its panel.
    let top_left = if uti.desktop == Desktop::Gnome {
        [20.0, 40.0]
    } else {
        [1.0, 1.0]
    };
    for (name, pointer) in [
        ("top left", top_left),
        ("top right", [width - 2.0, 40.0]),
        ("bottom left", [1.0, height - 2.0]),
        ("bottom right", [width - 2.0, height - 2.0]),
    ] {
        uti.check(&format!("{name}: opens"), || open(pointer));
        let ([x, y], [w, h]) = (uti.origin(), uti.state().size);
        uti.check(&format!("{name}: on the screen: {x}, {y}"), || {
            x >= 0.0 && y >= 0.0 && x + w <= width && y + h <= height
        });
        uti.click_tab(1);
        uti.check(&format!("{name}: a click on its Snippets tab arrives"), || {
            uti.on_tab("snippets")
        });
        uti.screenshot(&format!("open-{}", name.replace(' ', "-")));
        uti.hide();
    }

    uti.feature("repeatedly");
    input.move_to(POINTER);
    uti.check("toggles ten times", || {
        (0..10).all(|i| {
            toggle();
            wait_for(|| uti.visible() == (i % 2 == 0))
        })
    });
    uti.stays("hidden after them", || !uti.visible());
    open(POINTER);
    input.key(Key::Right);
    uti.check("and the keys work", || uti.on_tab("snippets"));
    uti.hide();
    open(POINTER);
    uti.expect("it always opens on Clipboard", "clipboard", || uti.state().tab);
    uti.hide();

    uti.feature("fast");
    let mut times: Vec<u128> = (0..5)
        .map(|_| {
            let start = Instant::now();
            toggle();
            assert!(wait_for(|| uti.visible()), "opens each time");
            let time = start.elapsed().as_millis();
            uti.hide();
            time
        })
        .collect();
    times.sort_unstable();
    // The taps alone take 200 ms; a debug build drawn by a busy CPU.
    uti.check(&format!("open within a second of the first tap: {times:?} ms"), || {
        times[2] < 1000
    });

    uti.feature("fullscreen");
    other.put("");
    other.fullscreen(true);
    uti.check("opens over a fullscreen app", || open(POINTER));
    uti.click_tab(1);
    uti.check("in front of it", || uti.on_tab("snippets"));
    uti.screenshot("open-fullscreen");
    input.key(Key::Enter);
    uti.check("a pick hides it", || !uti.visible());
    uti.check("the app has the keyboard back", || other.active());
    input.ctrl('v');
    uti.expect("and gets the pick", "Alpha", || other.text());
    open(POINTER);
    // Presses right after it opens may belong to the double click.
    uti.stays("it opens over it again", || uti.visible());
    input.glide([1300.0, 500.0]);
    input.click();
    uti.check("a click on the app hides it", || !uti.visible());
    other.fullscreen(false);

    if triggers.are_devices() && uti.desktop != Desktop::Windows {
        uti.feature("daemon-restart");
        uti.restart_daemon();
        uti.check("double Ctrl works after uti-daemon restarted", || open(POINTER));
        uti.hide();
    }
    uti.feature("uti-restart");
    uti.restart("--minimized");
    uti.check("and after uti restarted", || open(POINTER));
    uti.finish();
}
