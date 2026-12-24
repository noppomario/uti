// Generated nodes: installed apps by category, one category, one app, the
// power menu and single power actions (ADR-037). Power actions only log their D-Bus call (UTI_DRY_POWER).

import {
    check,
    data,
    EDITOR,
    feature,
    finish,
    Input,
    Keys,
    log,
    rowCenter,
    showLauncher,
    sleep,
    snapshot,
    state,
    waitFor,
    WINDOWS,
    writeFile,
} from './lib.js';

const ORIGIN = [200, 150];
const input = new Input();
const show = () => showLauncher(input, ORIGIN);

/** Clicks the row labelled `text` at `depth`; false when there is none. */
function clickRow(depth, text) {
    const s = state();
    const index = s.levels[depth]?.texts.indexOf(text) ?? -1;
    if (index < 0) return false;
    input.glide(...rowCenter(s, ORIGIN, depth, index), 60);
    input.click();
    sleep(300);
    return true;
}

feature('rows');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
let s = show();
const root = s.levels[0].texts;
check(root.includes('Applications') && root.includes('E2E Editor'), 'apps and app nodes are rows');
check(
    root.slice(-5).join(',') === 'Programming,Power,Lock,Suspend,Shut Down',
    'category and action nodes are rows of their own',
);

feature('browse');
// Applications > Programming > E2E Editor > its recent file.
check(clickRow(0, 'Applications'), 'Applications is clickable');
if (WINDOWS) {
    // The Start menu has neither categories nor each app's recent files.
    check(clickRow(1, 'E2E Editor'), 'Applications lists the app');
    check(log().includes(`DEBUG launch Some("${EDITOR}") None`), 'a click launches it');
    check(!state().visible, 'launching hides the popup');
} else {
    s = state();
    check(s.levels.length === 2 && s.levels[1].texts.includes('Programming'), 'Applications lists categories');
    check(clickRow(1, 'Programming'), 'Programming is clickable');
    s = state();
    const editor = s.levels[2]?.texts.indexOf('E2E Editor') ?? -1;
    check(editor >= 0, 'Programming lists the fixture app');
    input.glide(...rowCenter(s, ORIGIN, 2, editor), 60);
    sleep(450);
    s = state();
    check(s.levels.length === 4 && s.levels[3].texts[0] === 'draft.txt', 'the app opens its recent files on hover');
    snapshot('apps-open');
    input.glide(...rowCenter(s, ORIGIN, 3, 0), 60);
    input.click();
    sleep(300);
    check(log().includes(`DEBUG launch Some("${EDITOR}") Some("/tmp/e2e/draft.txt")`), 'a recent file opens with the app');
    check(!state().visible, 'launching hides the popup');

    feature('category');
    // A category node lists its apps; the power node lists every action.
    show();
    check(clickRow(0, 'Programming'), 'the category node is clickable');
    check(state().levels[1]?.texts.includes('E2E Editor'), 'the category node lists its apps');
}

show();
feature('power-list');
check(clickRow(0, 'Power'), 'the power node is clickable');
check(
    state().levels[1]?.texts.join(',') === 'Lock,Suspend,Log Out,Restart,Power Off',
    'the power node lists every action',
);
check(clickRow(1, 'Restart'), 'Restart is clickable');
check(log().includes(WINDOWS ? 'power: Restart' : 'power: Reboot via org.gnome.SessionManager'), 'Restart restarts');

feature('app');
// The app node launches the app.
show();
check(clickRow(0, 'E2E Editor'), 'the app node is clickable');
check(log().includes(`DEBUG launch Some("${EDITOR}") None`), 'a click on the app node launches it');

if (!WINDOWS) {
    feature('installed');
    writeFile(
        `${data}/applications/uti-e2e-new.desktop`,
        '[Desktop Entry]\nType=Application\nName=Just Installed\nExec=true\n',
    );
    show();
    input.type('just inst');
    check(waitFor(() => state().levels[0].texts.join() === 'Just Installed', 15000), `it is found: ${state().levels[0].texts}`);
    input.key(Keys.Escape);
    input.key(Keys.Escape);
}

feature('power');
// Power actions (dry run).
for (const [label, line] of [
    ['Lock', 'power: Lock via org.gnome.ScreenSaver'],
    ['Suspend', 'power: Suspend via org.freedesktop.login1'],
    ['Shut Down', 'power: Shutdown via org.gnome.SessionManager'],
]) {
    show();
    clickRow(0, label);
    // Windows' own calls have no names worth checking.
    const called = WINDOWS ? line.split(' via ')[0].replace('Shutdown', 'PowerOff') : line;
    check(log().includes(called), `${label}: ${called}`);
    check(!state().visible, `${label} hides the popup`);
}

feature('search-once');
// Search finds the app once although it is both in the tree and installed.
s = show();
input.type('e2e editor');
sleep(300);
s = state();
check(s.levels[0].texts.join(',') === 'E2E Editor', 'search lists the app once');
snapshot('apps-search');
input.key(Keys.Escape);
input.key(Keys.Escape);

finish();
