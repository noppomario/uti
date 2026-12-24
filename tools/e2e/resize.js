// The pinned window is resized at its edges; the size is kept until it is
// reset (ADR-044).

import {
    action,
    check,
    config,
    DESKTOP,
    feature,
    finish,
    Input,
    showLauncher,
    sleep,
    snapshot,
    state,
    waitFor,
    WINDOWS,
} from './lib.js';

// Below the Shell's notifications, with room to grow.
const ORIGIN = [20, 100];
const input = new Input();

/** `theme.windowSizes` of the saved config. */
function saved() {
    return config('config.json').theme.windowSizes;
}

/** Drags the bottom-right corner by (dx, dy); returns the new size. */
function dragCorner(dx, dy) {
    const [w, h] = state().size;
    // GTK's own resize edges are outside the window, a layer surface's inside.
    const edge = DESKTOP === 'gnome' || WINDOWS ? 2 : -3;
    input.moveTo(ORIGIN[0] + w + edge, ORIGIN[1] + h + edge);
    input.drag(ORIGIN[0] + w + edge + dx, ORIGIN[1] + h + edge + dy);
    return state().size;
}

function setPinned(pinned) {
    if (state().pinned === pinned) return;
    // The pin is at the end of the header.
    input.moveTo(ORIGIN[0] + state().size[0] - 22, ORIGIN[1] + (config('config.json').theme.size === 'minimal' ? 16 : 24));
    input.click();
    waitFor(() => state().pinned === pinned);
    sleep(400);
}

const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= 4);
const same = (a, b) => a.every((v, i) => v === b[i]);

feature('pin');
const initial = showLauncher(input, ORIGIN).size;
setPinned(true);
check(state().pinned && same(state().size, initial), `pinning keeps the size: ${state().size}`);
sleep(600);
check(saved() === undefined, 'and saves nothing');

feature('grow');
const larger = dragCorner(150, 40);
check(near(larger, [initial[0] + 150, initial[1] + 40]), `grows both ways: ${initial} -> ${larger}`);
check(waitFor(() => same(Object.values(saved() ?? {})[0] ?? [0, 0], larger)), `saved: ${JSON.stringify(saved())}`);
snapshot('resize-larger');

feature('no-maximize');
// A double click on the header does not maximize.
input.moveTo(ORIGIN[0] + 250, ORIGIN[1] + 16);
input.click();
input.click();
sleep(1000);
check(same(state().size, larger), `not maximized: ${state().size}`);

feature('kept');
setPinned(false);
check(!state().pinned && same(state().size, larger), `unpinning keeps the size: ${state().size}`);
showLauncher(input, ORIGIN);
check(same(state().size, larger), `so does showing it again: ${state().size}`);

feature('shrink');
setPinned(true);
const smaller = dragCorner(-200, -250);
check(smaller[0] < larger[0] && smaller[1] < larger[1], `shrinks: ${smaller}`);
snapshot('resize-smaller');

feature('reset');
// From Settings, as its button does: while the popup has the focus, GTK keeps
// it at the dragged size on Mutter 50.1, which does not report the drag's end.
action('settings');
waitFor(() => state().settings?.active);
action('debug-key', 'reset-size');
check(waitFor(() => same(state().size, initial)), `reset: ${state().size}`);
check(waitFor(() => saved() === undefined), 'and forgotten');
action('debug-key', 'close-settings');
waitFor(() => !state().settings);
sleep(400);

feature('unpinned');
setPinned(false);
check(same(dragCorner(100, 100), initial), 'not resizable while unpinned');

finish();
