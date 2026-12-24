// The Settings window: every row does what it says at once, and is kept.

import {
    action,
    autostart,
    check,
    config,
    configDir,
    feature,
    finish,
    historyFile,
    Input,
    Keys,
    log,
    popupOrigin,
    readFile,
    remove,
    restart,
    screenshot,
    setDark,
    setting,
    settled,
    sleep,
    state,
    waitFor,
    work,
    writeFile,
} from './lib.js';

const POINTER = [100, 60];
const input = new Input();
const settings = () => state().settings;

function open() {
    action('settings');
    waitFor(() => settings()?.active);
    sleep(400);
}

/** Shows the popup at POINTER, over the Settings window. */
function showPopup() {
    action('hide');
    waitFor(() => !state().visible);
    input.moveTo(...POINTER);
    action('show');
    waitFor(() => state().visible);
    sleep(600);
}

feature('open');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
open();
check(settings()?.active, 'Settings opens in front');
const rows = Object.keys(settings().rows);
for (const row of [
    'Launch at Login', 'Display Language', 'Double-Click Desktop to Show', 'Right-Click While Holding Left to Show',
    'History Limit', 'Open Config Folder', 'Reload Configuration', 'Window Size', 'Custom Size', 'Scrollbar',
    'Edit snippets.json', 'Add Items', 'Edit launcher.json', 'Reset to Default', 'Version', 'Check for Updates', 'GitHub',
])
    check(rows.includes(row), `has "${row}"`);
screenshot('settings-general', true);

feature('autostart');
check(settings().rows['Launch at Login'] === false && !autostart(), 'off at first');
check(setting('Launch at Login', 'true') && autostart() !== null, 'on: the session starts uti');
check(/uti(\.exe")? --minimized/.test(autostart()), `hidden: ${autostart()}`);
check(setting('Launch at Login', 'false') && autostart() === null, 'off again');

feature('size');
/** @type {[string, string, number][]} */
const sizes = [['Minimal', 'minimal', 300], ['Wide', 'wide', 500], ['Normal', 'normal', 320]];
for (const [label, id, width] of sizes) {
    check(setting('Window Size', label), `${label} chosen`);
    showPopup();
    check(waitFor(() => state().size[0] === width), `${label}: ${state().size}`);
    check(config('config.json').theme.size === id, 'saved');
    check(state().searchShown === (id !== 'minimal'), `search entry ${id === 'minimal' ? 'hidden' : 'shown'}`);
    // Tabs, search and a snippet's row work in each.
    input.key(Keys.Right);
    check(waitFor(() => state().tab === 'snippets'), 'the arrow keys change tabs');
    input.type('gam');
    check(waitFor(() => state().snippets.texts.join() === 'Gamma'), `typing searches: ${state().snippets.texts}`);
    screenshot(`settings-size-${id}`);
    input.key(Keys.Escape);
    waitFor(() => state().snippets.texts.length === 4);
    // Without the search entry the rows move up again.
    waitFor(() => state().searchShown === (id !== 'minimal'));
    const [x, y, w, h] = settled(() => state().snippets.rows)[2];
    const at = popupOrigin(POINTER);
    input.glide(at[0] + x + w / 2, at[1] + y + h / 2, 60);
    input.click();
    check(waitFor(() => !state().visible), 'a click picks');
}

feature('scrollbar');
for (const [label, id] of [['Always', 'always'], ['Hidden', 'hidden'], ['Overlay', 'overlay']])
    check(setting('Scrollbar', label) && state().scrollbar === id && config('config.json').theme.scrollbar === id, `${label}: ${state().scrollbar}`);

feature('color');
for (const dark of [true, false]) {
    setDark(dark);
    check(waitFor(() => state().dark === dark), `${dark ? 'dark' : 'light'} as soon as the system is`);
    screenshot(`settings-${dark ? 'dark' : 'light'}`, true);
}

feature('language');
open();
check(setting('Display Language', 'Japanese'), 'Japanese chosen');
check(waitFor(() => settings().title === 'uti 設定' && 'ウィンドウサイズ' in settings().rows), `Settings is in Japanese: ${settings().title}`);
check(state().tabTips.join() === 'クリップボード,スニペット,ランチャー', `and the popup: ${state().tabTips}`);
screenshot('settings-japanese', true);
restart('uti');
check(state().tabTips[0] === 'クリップボード', 'also after a restart');
open();
check(setting('表示言語', 'English') && waitFor(() => settings().title === 'uti Settings'), 'and back');

feature('open-files');
for (const [row, opened] of [
    ['Edit snippets.json', `${configDir}/snippets.json`],
    ['Edit launcher.json', `${configDir}/launcher.json`],
    ['Open Config Folder', configDir],
    ['GitHub', 'https://github.com/noppomario/uti'],
])
    check(setting(row) && log().includes(`open: ${opened}\n`), `${row} opens ${opened.replace(work, '')}`);

feature('updates');
const updates = /DEBUG spawn \["gnome-software", "--mode=updates"\]\n(?!Failed)|open: .*\/uti\/releases\n/g;
const opened = () => log().match(updates)?.length ?? 0;
check(setting('Check for Updates') && opened() === 1, 'from Settings');
// The panel menu of the extension sends this.
action('check-updates');
check(waitFor(() => opened() === 2), 'from the panel');

feature('reload');
const changed = config('config.json');
changed.theme.size = 'wide';
writeFile(`${configDir}/config.json`, JSON.stringify(changed));
writeFile(`${configDir}/snippets.json`, '{"items": [{"id": "x", "label": "By hand", "value": "edited"}]}');
check(setting('Reload Configuration'), 'pressed after editing the files');
check(waitFor(() => state().snippets.texts.join() === 'edited'), `snippets.json is read: ${state().snippets.texts}`);
check(settings().rows['Window Size'] === 'Wide', `config.json is read: ${settings().rows['Window Size']}`);
showPopup();
check(waitFor(() => state().size[0] === 500), `and applied: ${state().size}`);
action('hide');

feature('reset-launcher');
const items = () => config('launcher.json').items;
const before = JSON.stringify(items());
open();
setting('Reset to Default');
sleep(600);
screenshot('settings-reset', true);
check(JSON.stringify(items()) === before, 'asks first');
input.key(Keys.Escape);
sleep(600);
check(JSON.stringify(items()) === before && settings() !== null, 'Escape keeps the items');
const mine = '{"items": [{"type": "command", "name": "Mine", "command": "true"}]}';
writeFile(`${configDir}/launcher.json`, mine);
setting('Reload Configuration');
check(waitFor(() => state().levels[0].texts.join() === 'Mine'), `items of my own: ${state().levels[0].texts}`);
setting('Reset to Default');
sleep(600);
// From Cancel to Reset.
input.key(Keys.Tab);
input.key(Keys.Enter);
check(waitFor(() => items().length > 3 && !items().some(i => i.name === 'Mine')), `confirmed, the defaults are back: ${items().length}`);

// Files broken by hand: uti works, and nothing written there is lost.
feature('broken-files');
for (const name of ['config.json', 'snippets.json', 'launcher.json'])
    writeFile(`${configDir}/${name}`, `{ "broken ${name}`);
writeFile(historyFile, '{ "broken history');
restart('uti');
showPopup();
check(state().visible && state().size[0] === 320, `starts with the defaults: ${state().size}`);
check(state().clipboard.texts.length === 0 && state().snippets.texts.length === 0, 'without the broken contents');
action('hide');
open();
check(setting('Window Size', 'Wide') && config('config.json').theme.size === 'wide', 'settings can be changed');
check(readFile(`${configDir}/config.json.broken`) === '{ "broken config.json', 'the broken config.json is kept beside');
check(readFile(`${configDir}/snippets.json.broken`) === '{ "broken snippets.json', 'and snippets.json');
check(readFile(`${configDir}/launcher.json`) === '{ "broken launcher.json', 'launcher.json is left alone');
check('launcher.json has errors, so items cannot be edited' in settings().rows, 'and Settings says so');

feature('first-start');
for (const path of [`${configDir}/config.json`, `${configDir}/snippets.json`, `${configDir}/launcher.json`, historyFile])
    remove(path);
restart('uti');
showPopup();
check(state().visible && state().size[0] === 320, 'starts without any files');
check(state().levels[0].texts.length > 3, `the Launcher has its default items: ${state().levels[0].texts}`);
screenshot('settings-first-start');

finish();
