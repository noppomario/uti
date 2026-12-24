// Editing the launcher from its context menus (ADR-038) and the item
// editor beside the popup (ADR-043): checks launcher.json and the rows after
// each edit. Menu entries are picked by action, not label. Fixture rows as
// in launcher.js (0 Files, 1 Dev/, 2 Office/, 3 ---, 4 Settings, 5 ---,
// 6 Applications, ...).

import {
    centerOf,
    check,
    config,
    configDir,
    EDITOR,
    feature,
    finish,
    Input,
    Keys,
    menuActions,
    pick as pickAt,
    readFile,
    rowCenter,
    showLauncher,
    sleep,
    snapshot,
    state,
    waitFor,
    WINDOWS,
    writeFile,
} from './lib.js';

// Room on the left for the editor.
const ORIGIN = [600, 150];
const CONFIG = `${configDir}/launcher.json`;
const input = new Input();
const ADD = ['add-folder', 'add-separator', 'add-command', 'add-file', 'add-directory', 'add-url', 'all-items'];

const items = () => config('launcher.json').items;
const texts = (depth = 0) => state().levels[depth]?.texts ?? [];
const editor = () => state().editor;
const pick = action => pickAt(input, ORIGIN, action);

/** Right-clicks row `index` of level `depth`; the menu's actions. */
function menuAt(depth, index) {
    input.glide(...rowCenter(state(), ORIGIN, depth, index), 60);
    input.rightClick();
    waitFor(() => state().menu);
    return menuActions();
}

/** Clicks field `name` of the editor. */
function clickField(name) {
    input.glide(...centerOf(ORIGIN, editor().fields[name].rect), 60);
    input.click();
    sleep(200);
}

feature('more');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
let s = showLauncher(input, ORIGIN);
check(s.levels[0].more === 0, 'no more buttons while unpinned');
input.key(Keys.Up); // the search entry
input.key(Keys.Right); // past the last tab: the pin button
input.key(Keys.Enter);
input.key(Keys.Left);
s = state();
check(s.pinned && s.levels[0].more === 11, 'pinned rows show their more buttons');

feature('add-separator');
// Add Separator goes before the row; no submenu.
let actions = menuAt(0, 4);
check(
    actions.join() === ['edit', ...ADD, 'move-up', 'move-down', 'delete'].join(),
    `a node's menu lists the add items: ${actions.join(', ')}`,
);
check(state().menuItems.find(i => i.action === 'all-items')?.sensitive, 'All Items… is offered');
snapshot('edit-menu');
pick('add-separator');
check(items()[4].type === 'separator' && items()[5].name === 'Settings', 'a separator is saved before Settings');
check(texts()[4] === '' && texts()[5] === 'Settings', 'and shown there');
check(items().every(i => typeof i.id === 'string' && i.id.length > 0), 'every item is saved with its id');

feature('move-delete');
// Move Up, then delete the new separator (no Edit on separators).
menuAt(0, 5);
pick('move-up');
check(items()[4].name === 'Settings' && texts()[4] === 'Settings', 'Move Up swaps Settings and the separator');
actions = menuAt(0, 5);
check(!actions.includes('edit'), 'a separator has no Edit');
pick('delete');
check(items().length === 13 && texts()[5] === '', 'Delete removes the separator');

feature('in-folder');
// Inside a level: the level stays open after the edit.
input.glide(...rowCenter(state(), ORIGIN, 0, 1), 60);
input.click();
sleep(300);
menuAt(1, 0);
snapshot('edit-level-menu');
pick('move-down');
s = state();
check(items()[1].children[1].name === 'Terminal', 'Move Down inside Dev is saved');
check(s.levels.length === 2 && s.levels[1].texts[1] === 'Terminal', 'Dev stays open, showing the move');

feature('add-app');
// Add to Launcher from a generated row: before the node that generated it.
input.key(Keys.Escape);
input.glide(...rowCenter(state(), ORIGIN, 0, 6), 60);
input.click();
sleep(300);
// The Start menu has no categories.
const depth = WINDOWS ? 1 : 2;
if (!WINDOWS) {
    input.glide(...rowCenter(state(), ORIGIN, 1, texts(1).indexOf('Programming')), 60);
    input.click();
    sleep(300);
}
actions = menuAt(depth, texts(depth).indexOf('E2E Editor'));
check(actions.join() === 'add-to-launcher', 'a generated app offers Add to Launcher');
pick('add-to-launcher');
check(
    items()[6].type === 'app' && items()[6].desktopId === EDITOR && items()[7].type === 'apps',
    'the app is saved before Applications',
);

feature('delete-folder');
// A folder with items asks first.
input.key(Keys.Escape);
input.key(Keys.Escape);
menuAt(0, 2);
pick('delete');
sleep(400);
check(items()[2].name === 'Office', 'the folder stays until confirmed');
input.key(Keys.Enter);
sleep(400);
check(!items().some(i => i.name === 'Office') && !texts().includes('Office'), 'confirming deletes the folder');

feature('rename');
// F2 opens the editor beside the popup; Enter saves.
input.glide(...rowCenter(state(), ORIGIN, 0, 0), 60);
input.key(Keys.F2);
check(waitFor(() => editor()?.name === 'edit-command'), 'F2 opens the command in the editor');
const e = editor();
check(e.fields.name.focus && e.fields.name.text === 'Files', `the name has the focus: ${JSON.stringify(e.fields.name)}`);
check(e.fields.history.text !== '' && e.fields.historyValue.text.endsWith('files.xbel'), 'the history is shown');
check(state().visible && state().levels[0].texts[0] === 'Files', 'the popup stays');
snapshot('edit-editor');
input.key(Keys.BackSpace);
input.type('Docs');
input.key(Keys.Enter);
check(waitFor(() => items()[0].name === 'Docs'), 'the new name is saved');
check(items()[0].historySource?.path?.endsWith('files.xbel'), 'unchanged fields are kept');
check(texts()[0] === 'Docs' && editor() === null, 'shown, and the editor is closed');

feature('invalid-link');
// Esc cancels; an invalid URL cannot be saved.
menuAt(0, 1);
pick('add-url');
check(waitFor(() => editor()?.name === 'new-url'), 'Add URL… opens a new link editor');
check(!editor().valid, 'an empty link cannot be saved');
input.type('example');
input.key(Keys.Enter);
sleep(300);
check(editor()?.name === 'new-url' && !editor().valid, 'Enter does not save a link without a scheme');
snapshot('edit-url-invalid');
input.key(Keys.Escape);
check(waitFor(() => editor() === null), 'Esc closes the editor');
check(items().length === 13, 'nothing is saved');
const before = state().levels[0].selected;
input.key(Keys.Up);
check(state().levels[0].selected === before - 1, `keys are back in the popup: ${before} -> ${state().levels[0].selected}`);

feature('add-command');
// Unpinned: click into a field and on Save; the popup stays.
for (let i = 0; i < 30 && state().focus !== 'Search'; i++) input.key(Keys.Up);
input.key(Keys.Right);
input.key(Keys.Enter);
input.key(Keys.Left);
check(!state().pinned, 'unpinned');
menuAt(0, 1);
pick('add-command');
check(waitFor(() => editor()?.name === 'new-command'), 'Add Command… opens a new command editor');
clickField('command');
input.type('true');
clickField('name');
input.type('Tool');
check(editor()?.valid && state().visible, 'typed into clicked fields, the popup stays');
snapshot('edit-new-command');
input.glide(...centerOf(ORIGIN, editor().save), 60);
input.click();
check(waitFor(() => items()[1].name === 'Tool' && items()[1].command === 'true'), 'Save adds the command before Dev');
check(state().visible && editor() === null, 'the popup stays, the editor closes');

feature('add-folder');
// Add Folder… in the empty space below the rows: appended.
const [, lastY, , lastH] = state().levels[0].rows.at(-1);
input.glide(ORIGIN[0] + 150, ORIGIN[1] + lastY + lastH + 24, 60);
input.rightClick();
waitFor(() => state().menu);
check(menuActions().join() === ADD.join(), `the empty space offers the add items: ${menuActions().join()}`);
snapshot('edit-empty-menu');
pick('add-folder');
check(waitFor(() => editor()?.name === 'new-folder'), 'Add Folder… opens a new folder editor');
input.type('Web');
input.key(Keys.Enter);
check(waitFor(() => items().at(-1).name === 'Web'), 'the folder is saved at the end');

feature('broken-file');
// A broken file is not edited.
writeFile(CONFIG, '{ broken');
actions = menuAt(0, 0);
check(actions.join() === 'fix-config', 'a broken file only offers to fix it');
pick('fix-config');
check(waitFor(() => state().settings?.page === 'launcher'), 'which opens the Launcher page of Settings');
check(readFile(CONFIG) === '{ broken', 'the file is left as it is');

finish();
