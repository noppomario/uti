// Two monitors: the popup opens on the one with the pointer, all of it.

import {
    action,
    AT_POINTER,
    centerOf,
    check,
    feature,
    finish,
    Input,
    MONITOR,
    popupOrigin,
    screenshot,
    sleep,
    state,
    Triggers,
    waitFor,
} from './lib.js';

const [W, H] = MONITOR;
const input = new Input();
const visible = () => state().visible;

feature('at-pointer');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
const triggers = new Triggers();
/** Up to the few pixels GNOME keeps to a screen edge. */
const near = (a, b) => a.every((v, i) => v <= b[i] + 1 && v >= b[i] - 8);
/** Opens at (x, y) of monitor `index`; checks where, and that clicks arrive. */
function opensAt(index, name, x, y) {
    const left = index * W;
    input.moveTo(left + x, y);
    triggers.doubleCtrl();
    check(waitFor(visible, 3000), `${name}: opens`);
    sleep(700);
    const [w, h] = state().size;
    const expected = AT_POINTER
        ? [left + Math.min(x, W - w), Math.min(y, H - h)]
        : [left + Math.round((W - w) / 2), Math.round((H - h) / 2)];
    const at = popupOrigin(expected);
    check(near(at, expected), `${name}: at ${at}, expected ${expected}`);
    const [tx, ty, tw, th] = state().tabs;
    input.glide(...centerOf(expected, [tx, ty, tw, th]), 60);
    input.click();
    check(waitFor(() => state().tab === 'snippets'), `${name}: a click on its Snippets tab arrives`);
    screenshot(`screens-${name.replaceAll(' ', '-')}`);
    action('hide');
    waitFor(() => !visible());
    sleep(400);
}
opensAt(0, 'first monitor', 200, 150);
opensAt(1, 'second monitor', 200, 150);

feature('edges');
opensAt(0, 'right edge of the first', W - 5, 300);
opensAt(1, 'left edge of the second', 3, 300);
opensAt(1, 'bottom right of the second', W - 5, H - 5);

finish();
