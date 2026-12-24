// What uti is for, against another app and through the real desktop
// integration: double Ctrl opens it at the pointer, copies are recorded, a
// pick can be pasted, clicks outside hide it, and the apps are listed.
// Runs on every desktop of run.sh (E2E_DESKTOP).

import {
    action,
    AT_POINTER,
    check,
    feature,
    finish,
    history,
    Input,
    Keys,
    onTab,
    popupOrigin,
    rowCenter,
    screenshot,
    sleep,
    startTextApp,
    state,
    strangerCan,
    switcher,
    Triggers,
    waitFor,
    WINDOWS,
} from './lib.js';

const POINTER = [300, 120];
/** On the text app, far from the popup. */
const OUTSIDE = [1300, 500];
const input = new Input();

const visible = () => state().visible;
/** Shown, with the keyboard: what is typed before goes to the other app. */
const shown = () => waitFor(() => visible() && state().focused, 5000);
const hidden = () => waitFor(() => !visible(), 3000);
const ctrl = letter => input.chord(Keys.Control, letter.codePointAt(0));

feature('start');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
const triggers = new Triggers();
check(strangerCan().length === 0, `its helpers answer to uti only: ${strangerCan()}`);
const other = startTextApp();
check(waitFor(() => other.text() === ''), 'the other app is shown');
sleep(1000);
input.moveTo(...OUTSIDE);
input.type('first');
check(waitFor(() => other.text() === 'first'), `typing reaches the other app: ${other.text()}`);

feature('record');
// Copies are recorded while uti is hidden.
ctrl('a');
ctrl('c');
check(waitFor(() => history().includes('first')), 'a copy in the other app is recorded');
ctrl('a');
input.type('second');
ctrl('a');
ctrl('c');
check(waitFor(() => history().includes('second')), 'and the next one');

feature('open');
// Double Ctrl shows it at the pointer, with the keyboard.
input.moveTo(...POINTER);
triggers.doubleCtrl();
check(shown(), 'double Ctrl shows the popup');
sleep(800);
screenshot('basics-clipboard');
const origin = popupOrigin(POINTER);
if (AT_POINTER) check(origin.join() === POINTER.join(), `at the pointer: ${origin}`);
const titles = switcher();
if (titles) check(titles.join() === 'text app', `Alt+Tab does not offer it: ${titles}`);

feature('pick-key');
// Pick the older copy with the keyboard and paste it.
input.key(Keys.Down);
input.key(Keys.Enter);
check(hidden(), 'Enter picks and hides');
sleep(400);
ctrl('a');
ctrl('v');
check(waitFor(() => other.text() === 'first'), `the pick is pasted in the other app: ${other.text()}`);

feature('pick-click');
// Pick a snippet with the mouse.
input.moveTo(...POINTER);
triggers.doubleCtrl();
check(shown(), 'it shows again');
sleep(600);
input.key(Keys.Right);
check(onTab('snippets'), 'Right goes to Snippets');
screenshot('basics-snippets');
const [x, y, w, h] = state().snippets.rows[1];
const at = popupOrigin(POINTER);
input.glide(at[0] + x + w / 2, at[1] + y + h / 2);
input.click();
check(hidden(), 'a click picks and hides');
sleep(400);
input.moveTo(...OUTSIDE);
ctrl('a');
ctrl('v');
check(waitFor(() => other.text() === 'Beta'), `the snippet is pasted: ${other.text()}`);

feature('hide');
// Every way to hide.
/** @type {[string, () => void][]} */
const ways = [
    ['a click on another app', () => {
        input.glide(...OUTSIDE);
        sleep(500);
        check(visible(), 'the pointer can leave it');
        input.click();
    }],
    ['double Ctrl', () => triggers.doubleCtrl()],
];
for (const [how, hide] of ways) {
    action('hide');
    hidden();
    input.moveTo(...POINTER);
    triggers.doubleCtrl();
    check(shown(), 'shown');
    sleep(700);
    hide();
    check(hidden(), `${how} hides it`);
    sleep(300);
}

feature('apps');
// Installed apps.
action('hide');
hidden();
input.moveTo(...POINTER);
triggers.doubleCtrl();
shown();
sleep(600);
input.key(Keys.Right);
input.key(Keys.Right);
check(onTab('launcher'), 'Right goes to Launcher');
let s = state();
input.glide(...rowCenter(s, popupOrigin(POINTER), 0, s.levels[0].texts.indexOf('Applications')));
input.click();
check(waitFor(() => state().levels[1]?.texts.length > 0), 'Applications lists something');
s = state();
if (WINDOWS) {
    // The Start menu has no categories: all apps by name.
    check(s.levels[1]?.texts.includes('E2E Editor'), `with the test app: ${s.levels[1]?.texts}`);
} else {
    const programming = s.levels[1].texts.indexOf('Programming');
    check(programming >= 0, `with the test app's: ${s.levels[1].texts}`);
    input.glide(...rowCenter(s, popupOrigin(POINTER), 1, programming));
    input.click();
    check(waitFor(() => state().levels[2]?.texts.includes('E2E Editor')), 'and the app in it');
}
sleep(400);
screenshot('basics-apps');
input.key(Keys.Escape);

feature('type-to-search');
// Typing filters the apps, with the search entry shown or not.
for (let i = 0; i < 3 && state().levels.length > 1; i++) input.key(Keys.Escape);
if (!visible()) triggers.doubleCtrl();
for (let i = 0; i < 3 && state().tab !== 'launcher'; i++) input.key(Keys.Right);
input.type('e2e edito');
check(waitFor(() => state().levels[0].texts.join() === 'E2E Editor', 2000), `typing searches: ${state().levels[0].texts}`);
screenshot('basics-search');

other.stop();
finish();
