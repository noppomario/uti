// Editing snippets in the editor beside the popup (ADR-043). Fixture
// snippets: Alpha, Beta, Gamma, Delta.

import {
    centerOf,
    check,
    config,
    feature,
    finish,
    Input,
    Keys,
    menuActions,
    onTab,
    pick as pickAt,
    showLauncher,
    sleep,
    snapshot,
    startTextApp,
    state,
    waitFor,
} from './lib.js';

// Room on the left for the editor.
const ORIGIN = [600, 150];
const input = new Input();

function values() {
    return config('snippets.json').items.map(i => i.value);
}

const editor = () => state().editor;
const pick = action => pickAt(input, ORIGIN, action);
const row = index => centerOf(ORIGIN, state().snippets.rows[index]);

feature('menu');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
showLauncher(input, ORIGIN);
input.key(Keys.Left);
check(onTab('snippets'), 'the Snippets tab');

// New Snippet… goes before the right-clicked row; Ctrl+Enter saves.
input.glide(...row(2), 60);
input.rightClick();
waitFor(() => state().menu);
check(
    menuActions().join() === 'edit,new,move-up,move-down,delete',
    `a snippet's menu: ${menuActions()}`,
);
feature('new');
pick('new');
check(waitFor(() => editor()?.name === 'new-snippet'), 'New Snippet… opens the editor');
check(editor().fields.value.focus && !editor().valid, 'the text has the focus; empty cannot be saved');
input.type('One');
input.key(Keys.Enter);
input.type('Two');
check(editor()?.name === 'new-snippet', 'Enter adds a line in the text');
snapshot('snippet-new');
input.chord(Keys.Control, Keys.Enter);
check(waitFor(() => values().join() === 'Alpha,Beta,One\nTwo,Gamma,Delta'), `saved before Gamma: ${values()}`);
check(editor() === null && state().snippets.selected === 2, 'the editor closes, the new snippet is selected');

feature('edit');
// F2 edits the selected snippet; Esc cancels, Save saves.
input.key(Keys.Down);
input.key(Keys.F2);
check(waitFor(() => editor()?.name === 'edit-snippet'), 'F2 opens the selected snippet');
check(editor().fields.value.text === 'Gamma', `with its text: ${editor().fields.value.text}`);
input.type('X');
input.key(Keys.Escape);
check(waitFor(() => editor() === null) && values()[3] === 'Gamma', 'Esc keeps the snippet');
input.glide(...row(1), 60);
input.rightClick();
waitFor(() => state().menu);
pick('edit');
check(waitFor(() => editor()?.name === 'edit-snippet'), 'Edit in the menu opens a snippet');
check(editor().fields.value.text === 'Beta', `the one of the menu: ${editor().fields.value.text}`);
input.key(Keys.Escape);
waitFor(() => editor() === null);
for (let i = 0; i < 10 && state().snippets.selected < 3; i++) input.key(Keys.Down);
input.key(Keys.F2);
waitFor(() => editor()?.name === 'edit-snippet');
input.glide(...centerOf(ORIGIN, editor().fields.label.rect), 60);
input.click();
input.type('Greek');
input.glide(...centerOf(ORIGIN, editor().save), 60);
input.click();
sleep(400);
const gamma = config('snippets.json').items[3];
check(gamma.value === 'Gamma' && gamma.label === 'Greek', `the label is saved: ${JSON.stringify(gamma)}`);
check(state().visible && editor() === null, 'the popup stays');

feature('outside');
// A click on another app closes it with the popup, also while a field has
// the focus; opened again, it works.
const other = startTextApp();
waitFor(() => other.text() === '');
sleep(1000);
showLauncher(input, ORIGIN);
input.key(Keys.Left);
waitFor(() => state().tab === 'snippets');
for (let i = 0; i < 10 && state().snippets.selected < 3; i++) input.key(Keys.Down);
input.key(Keys.F2);
waitFor(() => editor() !== null);
input.type('Y');
input.glide(1200, 700, 60);
input.click();
check(waitFor(() => !state().visible) && editor() === null, 'a click on another app closes both');
check(values()[3] === 'Gamma', 'and saves nothing');
showLauncher(input, ORIGIN);
input.key(Keys.Left);
waitFor(() => state().tab === 'snippets');
input.key(Keys.F2);
check(waitFor(() => editor()?.name === 'edit-snippet'), 'it opens again');
const typed = editor().fields.value.text;
input.type('Z');
check(waitFor(() => editor().fields.value.text !== typed), 'and takes keys');
input.key(Keys.Escape);
waitFor(() => editor() === null);
other.stop();

feature('switch-tab');
// Switching tabs closes the editor (a click on the Launcher tab).
input.key(Keys.F2);
waitFor(() => editor() !== null);
const [tx, ty, tw, th] = state().tabs;
input.glide(ORIGIN[0] + tx + (tw * 5) / 6, ORIGIN[1] + ty + th / 2, 60);
input.click();
check(waitFor(() => editor() === null && state().tab === 'launcher'), 'leaving the tab closes the editor');

finish();
