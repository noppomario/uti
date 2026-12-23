// A hotkey in place of double Ctrl (`hotkey` in config.json, Windows).

import {
    action,
    check,
    configDir,
    feature,
    finish,
    Input,
    Keys,
    restart,
    sleep,
    startTextApp,
    state,
    Triggers,
    waitFor,
    writeFile,
} from './lib.js';

const [CTRL, ALT, U] = [29, 56, 22];
const input = new Input();
const visible = () => state().visible;
const use = hotkey => {
    writeFile(`${configDir}/config.json`, JSON.stringify({language: 'en', hotkey}));
    restart('uti');
};

feature('shows');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
const triggers = new Triggers();
const other = startTextApp();
check(waitFor(() => other.text() === ''), 'the other app is shown');
sleep(1000);
use('Ctrl+Alt+U');
input.moveTo(300, 120);
const press = () => triggers.play(`${CTRL}:1 ${ALT}:1 20 ${U}:1 30 ${U}:0 ${ALT}:0 ${CTRL}:0`);
press();
check(waitFor(visible), 'Ctrl+Alt+U shows it');
sleep(500);
input.key(Keys.Right);
check(waitFor(() => state().tab === 'snippets'), 'with the keyboard');
press();
check(waitFor(() => !visible()), 'and hides it');
check(other.text() === '', 'the other app gets nothing of it');

feature('instead');
sleep(500);
triggers.doubleCtrl();
sleep(800);
check(!visible(), 'double Ctrl does nothing then');

feature('invalid');
use('Ctrl+Nonsense');
triggers.doubleCtrl();
check(waitFor(visible), 'with a hotkey that does not exist, double Ctrl works');
action('hide');

other.stop();
finish();
