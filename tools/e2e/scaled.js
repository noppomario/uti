// A monitor at 150% (Hyprland: 125%): positions, clicks and drags still match what is shown.

import {
    action,
    AT_POINTER,
    centerOf,
    check,
    config,
    feature,
    finish,
    Input,
    Keys,
    popupOrigin,
    rowCenter,
    screenshot,
    showLauncher,
    sleep,
    state,
    Triggers,
    waitFor,
} from './lib.js';

const POINTER = [303, 101];
const input = new Input();

feature('open');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
const triggers = new Triggers();
input.moveTo(...POINTER);
triggers.doubleCtrl();
check(waitFor(() => state().visible), 'double Ctrl opens it');
sleep(700);
let origin = popupOrigin(POINTER);
if (AT_POINTER) check(origin.every((v, i) => Math.abs(v - POINTER[i]) <= 1), `at the pointer: ${origin}`);
check(state().size.join() === '320,600', `in its size: ${state().size}`);
screenshot('scaled');

feature('click');
const [tx, ty, tw, th] = state().tabs;
input.glide(...centerOf(origin, [tx, ty, tw, th]), 60);
input.click();
check(waitFor(() => state().tab === 'snippets'), 'a click on the Snippets tab arrives');
sleep(500); // the pages slide
input.glide(...centerOf(origin, state().snippets.rows[2]), 60);
sleep(200);
check(state().visible, 'the pointer on a row');
input.click();
check(waitFor(() => !state().visible), 'and a click picks it');

feature('levels');
origin = [...POINTER];
showLauncher(input, origin);
input.glide(...rowCenter(state(), origin, 0, 1), 60);
sleep(500);
check(state().levels.length === 2, 'a folder opens');
input.glide(...rowCenter(state(), origin, 1, 2), 100);
check(waitFor(() => state().levels.length === 3), 'and the folder in it');
screenshot('scaled-levels');
action('hide');
waitFor(() => !state().visible);

feature('drag');
origin = [...POINTER];
showLauncher(input, origin);
for (let i = 0; i < 30 && state().focus !== 'Search'; i++) input.key(Keys.Up);
input.key(Keys.Right);
input.key(Keys.Enter);
input.key(Keys.Left);
check(state().pinned, 'pinned');
const [x0, y0] = rowCenter(state(), origin, 0, 4);
const [, , , h] = state().levels[0].rows[0];
const [x1, y1] = rowCenter(state(), origin, 0, 0);
input.glide(x0, y0, 60);
sleep(100);
input.drag(x1, y1 - h * 0.3);
const names = config('launcher.json').items.map(i => i.name);
check(names.slice(0, 2).join() === 'Settings,Files', `a row moves where it is dropped: ${names.slice(0, 3)}`);

finish();
