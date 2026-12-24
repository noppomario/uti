// The optional mouse triggers: they open the Launcher tab, only when turned on
// and only where they should.

import {
    action,
    AT_POINTER,
    check,
    DESKTOP,
    feature,
    finish,
    Input,
    popupOrigin,
    setting,
    sleep,
    startDesktop,
    startTextApp,
    state,
    Triggers,
    waitFor,
} from './lib.js';

const POINTER = [300, 120];
const input = new Input();
const visible = () => state().visible;

function hide() {
    action('hide');
    waitFor(() => !visible());
    sleep(400);
}

/** Leaves the desktop bare: Settings closed after setting `title`. */
function set(title, value) {
    action('settings');
    waitFor(() => state().settings?.active);
    const ok = setting(title, value);
    action('debug-key', 'close-settings');
    waitFor(() => state().settings === null);
    sleep(1500);
    return ok;
}

feature('left-right');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
const triggers = new Triggers();
input.moveTo(...POINTER);
triggers.leftRightClick();
sleep(700);
check(!visible(), 'off at first');
check(set('Right-Click While Holding Left to Show', 'true'), 'turned on');
input.moveTo(...POINTER);
triggers.leftRightClick();
check(waitFor(visible) && state().tab === 'launcher', `opens the Launcher: ${state().tab}`);
sleep(500);
if (AT_POINTER) check(popupOrigin(POINTER).join() === POINTER.join(), 'at the pointer');
check(visible() && state().focused, 'and stays, with the keyboard');
hide();
check(set('Right-Click While Holding Left to Show', 'false'), 'turned off');
input.moveTo(...POINTER);
triggers.leftRightClick();
sleep(700);
check(!visible(), 'and off again');

if (DESKTOP !== 'sway') {
    feature('desktop-double-click');
    const background = startDesktop();
    triggers.doubleClick();
    sleep(700);
    check(!visible(), 'off at first');
    check(set('Double-Click Desktop to Show', 'true'), 'turned on');
    input.moveTo(...POINTER);
    triggers.doubleClick();
    check(waitFor(visible) && state().tab === 'launcher', `on the background it opens the Launcher: ${state().tab}`);
    sleep(800);
    input.glide(1300, 500);
    input.click();
    check(waitFor(() => !visible()), 'a click on the background hides it');
    sleep(400);
    const other = startTextApp();
    waitFor(() => other.text() === '');
    sleep(1000);
    triggers.doubleClick();
    sleep(1000);
    check(!visible(), 'on an app it does not');
    other.stop();
    background.stop();
}

finish();
