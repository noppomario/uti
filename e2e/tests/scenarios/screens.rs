//! Two monitors: the popup opens on the one with the pointer, all of it.

use uti_e2e::{Triggers, Uti};

#[test]
#[ignore = "needs a desktop: just e2e screens"]
fn screens() {
    let uti = Uti::start("screens");
    let triggers = Triggers::new();
    let [width, height] = uti.monitor;
    // Opens at `x`, `y` of monitor `index`; checks where, and that clicks arrive.
    let opens_at = |index: u8, name: &str, x: f64, y: f64| {
        let pointer = [f64::from(index) * width + x, y];
        uti.check(&format!("{name}: opens"), || uti.open(pointer, || triggers.double_ctrl()));
        let (at, expected) = (uti.origin(), uti.expected_origin(pointer));
        // GNOME keeps a few pixels to the edge of a screen.
        uti.check(&format!("{name}: at {at:?}, expected {expected:?}"), || {
            (0..2).all(|i| (-8.0..=1.0).contains(&(at[i] - expected[i])))
        });
        uti.click_tab(1);
        uti.check(&format!("{name}: a click on its Snippets tab arrives"), || {
            uti.on_tab("snippets")
        });
        uti.screenshot(&format!("screens-{}", name.replace(' ', "-")));
        uti.hide();
    };

    uti.feature("at-pointer");
    opens_at(0, "first monitor", 200.0, 150.0);
    opens_at(1, "second monitor", 200.0, 150.0);

    uti.feature("edges");
    opens_at(0, "right edge of the first", width - 5.0, 300.0);
    opens_at(1, "left edge of the second", 3.0, 300.0);
    opens_at(1, "bottom right of the second", width - 5.0, height - 5.0);
    uti.finish();
}
