//! uti with a finger instead of a mouse. Only KWin lets a test put one on the
//! screen without a screencast.

use serde_json::json;
use uti_e2e::{Key, Point, Uti};

const POINTER: Point = [500.0, 120.0];

#[test]
#[ignore = "needs a desktop: just e2e touch"]
fn touch() {
    let uti = Uti::start("touch");
    let hold = |ms| {
        let at = uti.place(uti.row(0, 1), 0.5);
        uti.check("a finger on the second row", || uti.input.touch(at, ms));
    };

    uti.feature("menu");
    uti.show_launcher(POINTER);
    uti.settle();
    hold(1000);
    uti.check("its menu opens", || uti.menu_actions().contains(&"edit".into()));
    uti.stays("and stays without the finger", || uti.state().menu);
    uti.expect("the row is selected", Some(1), || uti.state().levels[0].selected);
    uti.snapshot("touch-menu");
    uti.input.key(Key::Escape);
    uti.check("Esc closes it", || !uti.state().menu);

    uti.feature("tap");
    let item = |text| json!({"id": text, "text": text, "timestamp": 1000});
    let copies = json!({"items": (["first", "second"].map(item)), "max_items": 50});
    uti.write_history(&copies.to_string());
    uti.restart("--minimized");
    uti.show(POINTER);
    uti.settle();
    let at = uti.place(uti.state().clipboard.rows[1], 0.5);
    uti.check("a short touch of a copy", || uti.input.touch(at, 50));
    uti.check("hides the popup", || uti.hidden());
    uti.expect("and copies it", Some("second".into()), || uti.history().into_iter().next());
    uti.finish();
}
