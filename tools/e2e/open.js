// Opening and closing: what the double Ctrl detection takes for one, the
// command line, screen edges, speed, and the daemon starting later.

import {
    action,
    AT_POINTER,
    check,
    Ctrl,
    DESKTOP,
    feature,
    finish,
    Input,
    Keys,
    MONITOR,
    popupOrigin,
    restart,
    runUti,
    screenshot,
    sleep,
    startTextApp,
    state,
    Triggers,
    waitFor,
    WINDOWS,
} from './lib.js';

const POINTER = [300, 120];
const OUTSIDE = [1300, 500];
const KEY_C = 46;
const KEY_V = 47;
const input = new Input();
const visible = () => state().visible;
const shown = () => waitFor(visible, 3000);
const hidden = () => waitFor(() => !visible(), 3000);

function hide() {
    action('hide');
    hidden();
    sleep(400);
}

feature('double-ctrl');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
const triggers = new Triggers();
const other = startTextApp();
check(waitFor(() => other.text() === ''), 'the other app is shown');
sleep(1000);
input.moveTo(...POINTER);
/** @type {[string, number, number][]} */
const keys = [['left Ctrl', Ctrl.Left, Ctrl.Left], ['right Ctrl', Ctrl.Right, Ctrl.Right], ['one of each', Ctrl.Left, Ctrl.Right]];
for (const [name, first, second] of keys) {
    triggers.doubleCtrl(first, second);
    check(shown(), `${name} opens it`);
    sleep(500);
    triggers.doubleCtrl(first, second);
    check(hidden(), 'and closes it');
    sleep(400);
}

// Only seen by the real daemon, on /dev/uinput.
if (triggers.devices) {
    const {Left: L} = Ctrl;
    feature('not-double-ctrl');
    for (const [name, sequence] of [
        ['one tap', `${L}:1 50 ${L}:0`],
        ['two slow taps', `${L}:1 50 ${L}:0 500 ${L}:1 50 ${L}:0`],
        ['a held Ctrl', `${L}:1 700 ${L}:0 50 ${L}:1 50 ${L}:0`],
        ['Ctrl+C, Ctrl+V', `${L}:1 30 ${KEY_C}:1 30 ${KEY_C}:0 30 ${L}:0 60 ${L}:1 30 ${KEY_V}:1 30 ${KEY_V}:0 30 ${L}:0`],
        ['a key between the taps', `${L}:1 40 ${L}:0 40 ${KEY_C}:1 30 ${KEY_C}:0 40 ${L}:1 40 ${L}:0`],
        ['both Ctrls held together', `${L}:1 40 ${Ctrl.Right}:1 40 ${L}:0 40 ${Ctrl.Right}:0`],
    ]) {
        triggers.play(sequence);
        sleep(600);
        check(!visible(), `${name} does not open it`);
        // So that one test's taps do not count for the next.
        sleep(400);
    }
    feature('triple-ctrl');
    triggers.play(Array(3).fill(`${L}:1 40 ${L}:0`).join(' 60 '));
    waitFor(visible);
    sleep(600);
    check(visible(), 'three quick taps open it once');
    hide();
}

feature('command-line');
check(/^uti \d+\.\d+\.\d+\s*$/.test(runUti('--version')), 'uti --version prints it');
runUti('--toggle');
check(shown(), 'uti --toggle opens the running uti');
sleep(500);
runUti('--toggle');
check(hidden(), 'and closes it');
runUti('--minimized');
sleep(800);
check(!visible(), 'a second start at login shows nothing');
runUti();
check(shown(), 'a second start shows it');
hide();
runUti('--settings');
// GNOME lets a program started in the background open windows, not focus them.
check(
    waitFor(() => (DESKTOP === 'gnome' ? state().settings : state().settings?.active)),
    'uti --settings opens Settings',
);
sleep(800);
input.key(Keys.Escape);

feature('cold-start');
for (const [args, what] of [['', 'shows it'], ['--toggle', 'shows it'], ['--settings', 'opens Settings'], ['--minimized', 'stays hidden']]) {
    restart('uti', args);
    const s = () => state();
    check(
        waitFor(() => s().visible === (what === 'shows it') && Boolean(s().settings) === (what === 'opens Settings'), 3000),
        `uti ${args} without one running ${what}`,
    );
    check(s().clipboard !== null && s().levels[0].texts.length > 0, 'with its contents');
}

// Near each corner the whole popup stays on the screen: its tabs answer.
feature('screen-edges');
restart('uti');
input.moveTo(...OUTSIDE);
sleep(500);
const [W, H] = MONITOR;
/** @type {[string, number, number][]} */
const corners = [
    // Not in GNOME's hot corner, below its panel.
    DESKTOP === 'gnome' ? ['top left', 20, 40] : ['top left', 1, 1],
    ['top right', W - 2, 40],
    ['bottom left', 1, H - 2],
    ['bottom right', W - 2, H - 2],
];
for (const [name, x, y] of corners) {
    input.moveTo(x, y);
    triggers.doubleCtrl();
    check(shown(), `${name}: opens`);
    sleep(700);
    const s = state();
    const expected = AT_POINTER
        ? [Math.min(x, W - s.size[0]), Math.min(y, H - s.size[1])]
        : [(W - s.size[0]) / 2, (H - s.size[1]) / 2];
    const at = popupOrigin(expected);
    check(
        at[0] >= 0 && at[1] >= 0 && at[0] + s.size[0] <= W && at[1] + s.size[1] <= H,
        `${name}: on the screen: ${at} + ${s.size}`,
    );
    const [tx, ty, tw, th] = s.tabs;
    input.glide(at[0] + tx + tw / 2, at[1] + ty + th / 2, 60);
    input.click();
    check(waitFor(() => state().tab === 'snippets'), `${name}: a click on its Snippets tab arrives`);
    screenshot(`open-${name.replace(' ', '-')}`);
    hide();
}

// Many times in a row; the last state is the right one, with the keyboard.
feature('repeatedly');
input.moveTo(...POINTER);
for (let i = 0; i < 10; i++) {
    triggers.doubleCtrl();
    const ok = i % 2 ? hidden() : shown();
    if (!ok) check(false, `toggle ${i + 1} of 10`);
    sleep(400);
}
check(!visible(), 'hidden after 10 toggles');
triggers.doubleCtrl();
shown();
sleep(500);
input.key(Keys.Right);
check(waitFor(() => state().tab === 'snippets'), 'and the keys work');
hide();
triggers.doubleCtrl();
shown();
check(state().tab === 'clipboard', 'it always opens on Clipboard');
hide();

feature('fast');
const times = [];
for (let i = 0; i < 5; i++) {
    const start = Date.now();
    triggers.doubleCtrl();
    waitFor(visible, 3000, 10);
    times.push(Date.now() - start);
    hide();
}
times.sort((a, b) => a - b);
// The taps alone take 250 ms; a debug build drawn by a busy CPU.
check(times[2] < 1000, `open within a second of the first tap: ${times} ms`);

feature('fullscreen');
other.ask({text: '', fullscreen: true});
sleep(1000);
input.moveTo(...POINTER);
triggers.doubleCtrl();
check(shown(), 'opens over a fullscreen app');
sleep(600);
const origin = popupOrigin(POINTER);
const [tx, ty, tw, th] = state().tabs;
input.glide(origin[0] + tx + tw / 2, origin[1] + ty + th / 2, 60);
input.click();
check(waitFor(() => state().tab === 'snippets'), 'in front of it');
screenshot('open-fullscreen');
input.key(Keys.Enter);
check(hidden(), 'a pick hides it');
sleep(300);
input.chord(Keys.Control, 'v'.codePointAt(0));
check(waitFor(() => other.text() === 'Alpha'), `and pastes there: ${other.text()}`);
other.ask({fullscreen: false});

if (triggers.devices && !WINDOWS) {
    feature('daemon-restart');
    restart('daemon');
    triggers.doubleCtrl();
    check(shown(), 'double Ctrl works after uti-daemon restarted');
    hide();
}
feature('uti-restart');
restart('uti');
sleep(500);
triggers.doubleCtrl();
check(shown(), 'and after uti restarted');
hide();
if (DESKTOP === 'gnome') check(popupOrigin(POINTER) !== null, 'GNOME Shell is still there');

other.stop();
finish();
