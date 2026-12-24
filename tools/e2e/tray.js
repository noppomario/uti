// The panel button of uti for GNOME, or the tray icon elsewhere, used through
// what a panel uses (`createTray` of linux.js and windows.js).

import {
    action,
    check,
    createTray,
    DESKTOP,
    enableExtension,
    feature,
    finish,
    history,
    Input,
    Keys,
    running,
    showTrayIcon,
    sleep,
    startTextApp,
    state,
    waitFor,
} from './lib.js';

const POINTER = [300, 120];
const input = new Input();
const visible = () => state().visible;

feature('icon');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
// In front, as something always is.
const other = startTextApp();
check(waitFor(() => other.text() === ''), 'the other app is shown');
sleep(1000);
input.moveTo(1300, 500);
input.click();
input.type('typed');
input.moveTo(...POINTER);
const tray = createTray(input);
check(tray.icon(), 'the icon is in the panel');
if (DESKTOP === 'gnome') {
    showTrayIcon(false);
    check(!tray.icon(), 'the setting of the extension removes it');
    showTrayIcon(true);
    check(tray.icon(), 'and brings it back');
    // As for an update, or a lock screen that turns extensions off.
    enableExtension(false);
    check(!tray.icon(), 'the extension leaves nothing in the panel');
    enableExtension(true);
    check(tray.icon(), 'turned on again, it is back');
    input.chord(Keys.Control, 'a'.codePointAt(0));
    input.chord(Keys.Control, 'c'.codePointAt(0));
    check(waitFor(() => history().includes('typed')), 'and records copies');
}

feature('toggle');
tray.click();
check(waitFor(visible), 'it shows the popup');
sleep(800);
if (DESKTOP === 'gnome') {
    // The menu takes the focus: the popup is gone before one can choose.
    tray.open();
    check(waitFor(() => !visible()), 'opening the menu hides it');
    tray.close();
} else {
    tray.click();
    check(waitFor(() => !visible()), 'and hides it');
}
sleep(400);
check(!visible(), 'it stays hidden');

feature('menu');
const labels = tray.labels();
const expected = DESKTOP === 'gnome' ? ['Show/Hide', 'Settings', 'Check for Updates', 'GitHub', 'Quit'] : ['Show uti', 'Settings…', 'Quit'];
check(labels.join() === expected.join(), `its menu: ${labels}`);
tray.choose(expected[0]);
check(waitFor(visible), `${expected[0]} shows the popup`);
sleep(600);
action('hide');
sleep(400);
tray.choose(expected[1]);
check(waitFor(() => state().settings?.active), 'Settings opens Settings, in front');

feature('quit');
// Settings, just opened, comes to the front once more and closes a menu.
sleep(500);
tray.choose('Quit');
check(waitFor(() => !running()), 'Quit ends uti');

other.stop();
finish();
