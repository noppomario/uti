// The pin: a pinned popup stays, in front, until it is unpinned.

import {
    action,
    check,
    feature,
    finish,
    Input,
    Keys,
    popupOrigin,
    screenshot,
    sleep,
    startTextApp,
    state,
    Triggers,
    waitFor,
} from './lib.js';

const POINTER = [300, 120];
const OUTSIDE = [1300, 500];
const input = new Input();
const visible = () => state().visible;
let origin = POINTER;

function clickPin() {
    input.glide(origin[0] + state().size[0] - 22, origin[1] + 24, 60);
    input.click();
}

function clickTab(index) {
    const [x, y, w, h] = state().tabs;
    input.glide(origin[0] + x + (w * (2 * index + 1)) / 6, origin[1] + y + h / 2, 60);
    input.click();
}

feature('pin');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
const triggers = new Triggers();
const other = startTextApp();
waitFor(() => other.text() === '');
sleep(1000);
input.moveTo(...POINTER);
triggers.doubleCtrl();
check(waitFor(visible), 'shown');
sleep(600);
origin = popupOrigin(POINTER);
clickPin();
check(waitFor(() => state().pinned), 'a click on the pin pins it');

feature('stays');
input.glide(...OUTSIDE);
input.click();
sleep(800);
check(visible() && state().pinned, 'a click on another app keeps it');
input.type('typed');
check(waitFor(() => other.text() === 'typed'), `which has the keyboard: ${other.text()}`);
triggers.doubleCtrl();
sleep(600);
check(visible(), 'double Ctrl keeps it too');

// The maximized other app was clicked: the popup would be behind it.
feature('above');
screenshot('pin-above');
clickTab(1);
check(waitFor(() => state().tab === 'snippets'), 'it is still in front: a click on its tab arrives');
other.ask({fullscreen: true});
sleep(1000);
input.glide(...OUTSIDE);
input.click();
other.ask({fullscreen: false});
sleep(800);

feature('pick');
input.glide(origin[0] + 100, origin[1] + 12, 60);
input.click();
sleep(300);
input.key(Keys.Enter);
check(waitFor(() => !visible()), 'a pick hides the pinned popup');
sleep(300);
input.moveTo(...POINTER);
triggers.doubleCtrl();
check(waitFor(visible), 'double Ctrl shows it again');

feature('unpin');
sleep(600);
origin = popupOrigin(POINTER);
if (state().pinned) clickPin();
check(waitFor(() => !state().pinned), 'unpinned');
input.glide(...OUTSIDE);
input.click();
check(waitFor(() => !visible()), 'a click on another app hides it again');
action('hide');

other.stop();
finish();
