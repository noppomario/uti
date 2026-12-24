// File, folder, link and recent-files nodes (ADR-041). Fixture
// nodes.launcher.json: 0 Docs/ (directory), 1 Big/ (205 files), 2 b.txt,
// 3 example.com, 4 Recent Files, 5 ---, 6 Drop/, 7 Settings.

import {
    centerOf,
    check,
    config,
    data,
    feature,
    fileUri,
    finish,
    Input,
    Keys,
    log,
    menuActions,
    pick as pickAt,
    showLauncher,
    shownRowCenter,
    sleep,
    snapshot,
    state,
    waitFor,
} from './lib.js';

const ORIGIN = [200, 150];
const input = new Input();

const items = () => config('launcher.json').items;
const texts = (depth = 0) => state().levels[depth]?.texts ?? [];

function hover(depth, index) {
    input.glide(...shownRowCenter(ORIGIN, depth, index), 60);
}

/** Opens row `index` of level `depth` with a click. */
function open(depth, index) {
    hover(depth, index);
    input.click();
    sleep(300);
}

/** Clicks a launchable row; true when the app logged `open: <uri>`. */
function opens(depth, index, uri) {
    hover(depth, index);
    input.click();
    const ok = waitFor(() => log().includes(`open: ${uri}\n`), 2000);
    showLauncher(input, ORIGIN);
    return ok;
}

function menuAt(depth, index) {
    hover(depth, index);
    input.rightClick();
    waitFor(() => state().menu);
    return menuActions();
}

const pick = action => pickAt(input, ORIGIN, action);
const editor = () => state().editor;

feature('names');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
showLauncher(input, ORIGIN);
check(
    texts().join() === 'Docs,Big,b.txt,example.com,Recent Files,,Drop,Settings',
    `names default to the file name and host: ${texts()}`,
);

feature('directory');
// A directory lists "open this folder", then folders, then files.
open(0, 0);
check(
    texts(1).join() === 'Open This Folder,,Sub,a.pdf,b.txt',
    `Docs lists folders first, hidden and backup files left out: ${texts(1)}`,
);
snapshot('nodes-directory');
open(1, 2);
check(texts(2).join() === 'Open This Folder,,c.txt', `Sub opens as a level: ${texts(2)}`);
check(opens(2, 2, `${fileUri(data)}/tree/Docs/Sub/c.txt`), 'a listed file opens with its app');

open(0, 0);
check(opens(1, 0, `${fileUri(data)}/tree/Docs`), '"Open This Folder" opens it');

feature('big-directory');
// Past the cap: the last row says how many are left out.
open(0, 1);
const big = texts(1);
check(big.length === 203 && big.at(-1) === '5 More…', `Big lists 200 and "5 More…": ${big.length} ${big.at(-1)}`);
snapshot('nodes-more');

feature('open');
check(opens(0, 2, `${fileUri(data)}/tree/Docs/b.txt`), 'a file node opens with its app');
check(opens(0, 3, 'https://example.com/page'), 'a link opens with the browser');

feature('recent');
// Recent files of every app, from the system history.
open(0, 4);
check(texts(1).includes('draft.txt'), `Recent Files lists the history: ${texts(1)}`);
let labels = menuAt(1, 0);
check(labels.includes('remove-recent'), `recent rows can be removed: ${labels}`);
pick('remove-recent');
check(waitFor(() => !texts(1).includes('draft.txt')), `and are gone then: ${texts(1)}`);
input.key(Keys.Escape);
input.key(Keys.Escape);

feature('listed-file');
// A listed file: open its folder, copy its path, or add it.
showLauncher(input, ORIGIN);
open(0, 0);
labels = menuAt(1, 3);
check(labels.join() === 'open-folder,copy-path,add-to-launcher', `a listed file's menu: ${labels}`);
pick('open-folder');
check(waitFor(() => /open: folder of .*\/tree\/Docs\/a\.pdf\n/.test(log())), 'Open Folder opens the folder of the file');
showLauncher(input, ORIGIN);
open(0, 0);
menuAt(1, 3);
pick('copy-path');
input.chord(Keys.Control, 'f'.codePointAt(0));
waitFor(() => state().focus === 'Search');
input.chord(Keys.Control, 'v'.codePointAt(0));
const copied = () => state().query.replaceAll('\\', '/');
check(waitFor(() => copied().endsWith('/tree/Docs/a.pdf')), `Copy Path copies it: ${copied()}`);
input.key(Keys.Escape);
showLauncher(input, ORIGIN);
open(0, 0);
menuAt(1, 3);
pick('add-to-launcher');
check(
    items()[0].type === 'file' && items()[0].path.endsWith('/tree/Docs/a.pdf') && items()[1].path.endsWith('/Docs'),
    `it is added before the folder: ${JSON.stringify(items()[0])}`,
);
check(texts()[0] === 'a.pdf', 'and shown');

feature('search');
// Search finds files and links by name.
input.key(Keys.Escape);
input.type('exam');
sleep(300);
check(texts()[0] === 'example.com', `search finds the link: ${texts()}`);
input.key(Keys.Escape);
sleep(200);

feature('editors');
// Editors per kind, beside the popup.
hover(0, 4);
input.key(Keys.F2);
check(waitFor(() => editor()?.name === 'edit-url'), `F2 edits the link: ${editor()?.name}`);
check(editor().fields.url.text === 'https://example.com/page', 'the link is shown');
snapshot('nodes-edit-url');
input.key(Keys.Escape);
menuAt(0, 0);
check(
    ['add-file', 'add-directory', 'add-url'].every(a => menuActions().includes(a)),
    `the menu offers the link kinds: ${menuActions()}`,
);
pick('add-file');
check(waitFor(() => editor()?.name === 'new-file'), `Add File… opens its editor: ${editor()?.name}`);
input.type(`${data}/tree/Docs/b.txt`);
input.key(Keys.Enter);
check(waitFor(() => items()[0].type === 'file' && items()[0].path.endsWith('/Docs/b.txt')), 'the file is saved');
menuAt(0, 0);
pick('add-directory');
check(waitFor(() => editor()?.name === 'new-directory'), `Add Folder Link… opens its editor: ${editor()?.name}`);
check(editor().browse !== null, 'with a file chooser button');

feature('chooser');
// The file chooser does not hide the unpinned popup or the editor.
check(!state().pinned, 'unpinned');
sleep(500); // the editor is where it says once it has been drawn
input.glide(...centerOf(ORIGIN, editor().browse), 60);
input.click();
check(waitFor(() => log().includes('Editor(Dialog(true))')), 'the button opens it');
// Opens late on a slow machine; on Sway the popup still counts as focused.
waitFor(() => !state().focused, 4000);
sleep(1500);
check(state().visible && editor()?.visible, 'popup and editor stay while choosing');
snapshot('nodes-chooser');
// The chooser of a slow machine is not ready for keys yet.
const closed = () => log().includes('Editor(Dialog(false))');
for (let i = 0; i < 5 && !closed(); i++) {
    input.key(Keys.Escape);
    waitFor(closed, 3000);
}
waitFor(() => state().focused);
sleep(500);
const s = state();
check(s.visible && s.editor?.name === 'new-directory', 'and after the chooser closes');
input.type(`${data}/tree/Docs`);
input.key(Keys.Enter);
check(waitFor(() => items()[0].type === 'directory' && items()[0].path.endsWith('/tree/Docs')), 'the folder link is saved');
snapshot('nodes-new-directory');
hover(0, texts().indexOf('Big'));
input.key(Keys.F2);
check(waitFor(() => editor()?.name === 'edit-directory'), `F2 edits the folder: ${editor()?.name}`);
snapshot('nodes-edit-directory');

finish();
