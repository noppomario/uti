// The Clipboard tab against another app: what is recorded, in which order,
// and that each way to pick gives back exactly what was copied.

import {
    action,
    centerOf,
    check,
    config,
    feature,
    finish,
    history,
    Input,
    Keys,
    menuActions,
    pick,
    popupOrigin,
    restart,
    screenshot,
    setting,
    sleep,
    startTextApp,
    state,
    waitFor,
} from './lib.js';

const POINTER = [300, 120];
/** On the text app, far from the popup. */
const OUTSIDE = [1300, 500];
const input = new Input();
// Windows' own line ends, as `history` gives them.
const rows = () => state().clipboard.texts.map(t => t.replaceAll('\r\n', '\n'));
const ctrl = letter => input.chord(Keys.Control, letter.codePointAt(0));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const short = text => JSON.stringify(text.length > 60 ? `${text.slice(0, 60)}... (${text.length})` : text);

/** Copies `text` in the other app with Ctrl+C; whether it is now the newest. */
function copy(text) {
    other.ask({text});
    ctrl('a');
    ctrl('c');
    return waitFor(() => history()[0] === text);
}

/** Shows the popup at POINTER, on the Clipboard tab. */
function show() {
    input.moveTo(...POINTER);
    action('show');
    waitFor(() => state().visible);
    sleep(500);
}

function hide() {
    action('hide');
    waitFor(() => !state().visible);
    // Until the other app has the keyboard back.
    sleep(400);
}

/** The text the other app gets with Ctrl+V. */
function paste(expected) {
    waitFor(() => !state().visible);
    sleep(300);
    input.moveTo(...OUTSIDE);
    other.ask({text: ''});
    ctrl('v');
    waitFor(() => other.text() === expected);
    return other.text();
}

const rowAt = index => centerOf(popupOrigin(POINTER), state().clipboard.rows[index]);

feature('order');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
let other = startTextApp();
check(waitFor(() => other.text() === ''), 'the other app is shown');
sleep(1000);
input.moveTo(...OUTSIDE);
input.click();
for (const text of ['one', 'two', 'three', 'four']) check(copy(text), `recorded: ${text}`);
show();
check(rows().join() === 'four,three,two,one', `newest first: ${rows()}`);
check(state().clipboard.selected === 0, 'the newest is selected');
hide();

feature('duplicate');
check(copy('two'), 'copied once more');
check(history().join() === 'two,four,three,one', `moves to the top, once: ${history()}`);

// Text of every kind comes back as it was.
feature('exact');
for (const [kind, text] of [
    ['Japanese', '日本語のテキスト（クリップボード）、カタカナ・ｶﾅ'],
    ['emoji', '👩‍👩‍👧‍👦 🇯🇵 ❤️ 𠮷野家'],
    ['lines', 'first line\n\n\tindented\n  日本語の行\nlast line'],
    ['spaces around', '  spaces  '],
    ['markup', '<b>not bold</b> &amp; "quotes" \\n %s $HOME'],
    ['a link', 'https://example.com/?q=%E3%81%82&b=1#frag'],
]) {
    copy(text);
    copy('something else');
    show();
    check(rows()[1] === text, `${kind}: listed ${short(rows()[1])}`);
    input.key(Keys.Down);
    input.key(Keys.Enter);
    const pasted = paste(text);
    check(pasted === text, `${kind}: pasted ${short(pasted)}`);
}
show();
screenshot('clipboard-kinds');
hide();

feature('long');
const long = Array.from({length: 4000}, (_, i) => `line ${i} 日本語`).join('\n');
check(copy(long), `${long.length} characters are recorded`);
copy('something else');
show();
input.key(Keys.Down);
input.key(Keys.Enter);
check(paste(long) === long, 'and pasted whole');

feature('digit');
for (const text of ['c', 'b', 'a']) copy(text);
show();
input.key('3'.codePointAt(0));
check(waitFor(() => !state().visible), '3 picks and hides');
check(paste('c') === 'c', `the third: ${other.text()}`);

feature('click');
for (const text of ['C', 'B', 'A']) copy(text);
show();
input.glide(...rowAt(1));
check(state().visible, 'the pointer over a row picks nothing');
input.click();
check(waitFor(() => !state().visible), 'a click picks and hides');
check(paste('B') === 'B', `the row clicked: ${other.text()}`);

// Typing searches; Enter picks the first hit, Escape shows all again.
feature('search');
for (const text of ['apple pie', '日本語', 'Banana split', 'cherry']) copy(text);
show();
input.type('BANANA');
check(waitFor(() => rows().join() === 'Banana split'), `typing filters, in any case: ${rows()}`);
screenshot('clipboard-search');
input.key(Keys.Enter);
check(paste('Banana split') === 'Banana split', `Enter picks the hit: ${other.text()}`);
show();
check(state().query === '' && rows().length > 1, 'shown again, everything is listed');
ctrl('f');
check(waitFor(() => state().focus === 'Search' && state().searchShown), 'Ctrl+F goes to the search entry');
input.type('zzzz');
check(waitFor(() => rows().length === 0), 'nothing found lists nothing');
input.key(Keys.Enter);
check(state().visible, 'and Enter does nothing');
input.key(Keys.Escape);
check(waitFor(() => state().query === '' && rows().length > 1), 'Escape clears the search');
check(state().visible, 'and keeps the popup');
hide();

feature('delete');
for (const text of ['keep 1', 'drop', 'keep 2']) copy(text);
show();
input.key(Keys.Down);
input.key(Keys.Delete);
check(waitFor(() => rows().slice(0, 2).join() === 'keep 2,keep 1'), `Delete removes the selected copy: ${rows().slice(0, 3)}`);
check(waitFor(() => !history().includes('drop')), 'also from the file');
check(state().visible, 'and keeps the popup');
hide();
check(copy('drop') && history()[0] === 'drop', 'copied again, it is back');
for (const text of ['keep 1', 'keep 2']) check(copy(text), 'and the next ones');
show();

feature('menu');
input.glide(...rowAt(0));
input.rightClick();
waitFor(() => state().menu);
check(menuActions().join() === 'add-snippet,delete', `right click: ${menuActions()}`);
pick(input, popupOrigin(POINTER), 'delete');
check(waitFor(() => rows()[0] === 'keep 1'), `Delete there removes the row: ${rows().slice(0, 2)}`);
input.key(Keys.Menu);
check(waitFor(() => state().menu), 'the Menu key opens it too');
input.key(Keys.Escape);
check(waitFor(() => !state().menu) && state().visible, 'Escape closes only the menu');

feature('add-snippet');
const snippets = () => config('snippets.json').items.map(i => i.value);
input.key('s'.codePointAt(0));
check(waitFor(() => snippets().includes('keep 1')), `S adds the selected copy to the snippets: ${snippets()}`);
check(rows()[0] === 'keep 1', 'it stays in the history');
const second = rows()[1];
input.glide(...rowAt(1));
input.rightClick();
waitFor(() => state().menu);
pick(input, popupOrigin(POINTER), 'add-snippet');
check(waitFor(() => snippets().includes(second)), `the menu adds the row it was opened on: ${short(second)}`);
input.key(Keys.Right);
check(waitFor(() => state().snippets.texts.includes('keep 1')), 'and is on the Snippets tab');
hide();

feature('secret');
const before = history();
input.moveTo(...OUTSIDE);
other.ask({text: 'not a secret'});
ctrl('a');
other.ask({secret: 'hunter2'});
other.ask({text: ''});
ctrl('v');
check(waitFor(() => other.text() === 'hunter2'), 'a password manager copies');
show();
check(same(history(), before) && same(rows(), before), 'it is not recorded, also not when uti is opened');
hide();
// As password managers do after a while.
other.ask({clear: true});
sleep(1000);
show();
check(same(history(), before) && same(rows(), before), 'nor once the password manager takes it back');
hide();
other.ask({secret: 'hunter3'});
sleep(1000);
// GNOME then offers the text itself, without the mark of a secret.
other.stop();
sleep(1000);
show();
check(same(history(), before) && same(rows(), before), 'nor once the password manager quits');
hide();
other = startTextApp();
check(waitFor(() => other.text() === ''), 'the other app is back');
check(copy('after the secret'), 'the next copy is');

feature('restart');
const kept = history();
restart('uti');
show();
check(kept.length > 5 && same(rows(), kept), `the history is the same after a restart: ${rows().length} of ${kept.length}`);
hide();
check(copy('after the restart'), 'and grows');

feature('limit');
action('settings');
check(waitFor(() => state().settings !== null), 'Settings opens');
check(setting('History Limit', '10'), 'limited to 10');
// Closes Settings, and shows that the limit is kept.
restart('uti');
sleep(500);
input.moveTo(...OUTSIDE);
input.click();
for (let i = 1; i <= 12; i++) copy(`copy ${i}`);
check(history().length === 10 && history()[0] === 'copy 12', `the oldest go: ${history()}`);

other.stop();
finish();
