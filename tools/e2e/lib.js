// Helpers for e2e scenarios: input, the app's actions, assertions on its
// `debug-state` JSON, and other apps to use it with.

import {Ctrl, Keys} from './keys.js';

// Node runs them on Windows, gjs elsewhere.
const os = await import(globalThis.process?.platform === 'win32' ? './windows.js' : './linux.js');

export {Ctrl, Keys};
export const {action, autostart, createTray, exists, inPath, readFile, remove, running, runUti, setDark, sleep, strangerCan, switcher, writeFile} = os;

const BTN_LEFT = 0x110;
const BTN_RIGHT = 0x111;
/** Size of a monitor (`run.sh`), without the taskbar (`run-windows.js`). */
export const MONITOR = (os.env('E2E_MONITOR') ?? '1400x900').split('x').map(Number);
/** Size of all of them, side by side. */
const SCREEN = os.env('E2E_SCREEN').split('x').map(Number);

/** The desktop under test: gnome, kwin, sway, hyprland or windows. */
export const DESKTOP = os.env('E2E_DESKTOP');
export const WINDOWS = DESKTOP === 'windows';
/** Whether the popup opens at the pointer here, or centered. */
export const AT_POINTER = DESKTOP !== 'sway';

/** This scenario's folder. */
export const work = os.env('E2E_WORK');
/** Folder with the files of fixtures (`tree/`, `files.xbel`). */
export const data = `${work}/data`;
/** Folder of uti's settings, and its history. */
export const configDir = os.env('E2E_CONFIG');
export const historyFile = os.env('E2E_HISTORY');
/** Id of the app "E2E Editor", as `log` and `config` give it. */
export const EDITOR = os.env('E2E_EDITOR').replaceAll('\\', '/');
/** The URI of file `path`. */
export const fileUri = path => (WINDOWS ? `file:///${path}` : `file://${path}`);
const failures = [];

/** Waits until `fn` returns true (polling), or gives up after `ms`. */
export function waitFor(fn, ms = 5000, every = 100) {
    for (let t = 0; t < ms; t += every) {
        try {
            if (fn()) return true;
        } catch {
            // Not ready yet.
        }
        sleep(every);
    }
    return false;
}

/** What `fn` returns once it stays the same for a while: a place in a moving layout. */
export function settled(fn) {
    let last = null;
    let times = 0;
    waitFor(() => {
        const now = JSON.stringify(fn());
        times = now === last ? times + 1 : 0;
        last = now;
        return times === 3;
    });
    return JSON.parse(last);
}

/** Virtual pointer and keyboard. Coordinates are global (monitor) pixels. */
export class Input {
    constructor() {
        this.backend = os.createBackend(SCREEN);
        [this.x, this.y] = [SCREEN[0] - 1, SCREEN[1] - 1];
        if (DESKTOP !== 'gnome') this.backend.move(this.x, this.y);
    }

    _move(x, y) {
        this.backend.move(x, y, this.x, this.y);
        this.x = x;
        this.y = y;
    }

    /** Jumps to (x, y) in one motion event. */
    moveTo(x, y) {
        this._move(x, y);
        sleep(30);
    }

    /** Moves in `steps` straight-line steps over about `ms`. */
    glide(x, y, ms = 150, steps = 10) {
        const [x0, y0] = [this.x, this.y];
        for (let i = 1; i <= steps; i++) {
            this._move(x0 + ((x - x0) * i) / steps, y0 + ((y - y0) * i) / steps);
            sleep(ms / steps);
        }
        sleep(30);
    }

    click() {
        this.backend.button(BTN_LEFT, true);
        this.backend.button(BTN_LEFT, false);
        sleep(100);
    }

    /** Presses (`down`) or releases the left button. */
    button(down) {
        this.backend.button(BTN_LEFT, down);
        sleep(50);
    }

    /**
     * Drags from where the pointer is to (x, y): press, a few pixels to
     * start the drag, a glide, `hold` ms there and `during()` (still
     * dragging), then release. With `begun`, it glides on only once that is
     * true: a busy app may take a while to start the drag.
     */
    drag(x, y, {hold = 200, during = null, begun = null} = {}) {
        this.button(true);
        this.glide(this.x + 4, this.y + 6, 80, 4);
        if (begun) {
            // Past GTK's drag threshold of 8 px.
            this.glide(this.x, this.y + 6, 40, 2);
            waitFor(begun, 5000);
        }
        this.glide(x, y, 400, 20);
        sleep(hold);
        during?.();
        this.button(false);
        // The drop is applied once the drag has ended.
        sleep(700);
    }

    rightClick() {
        this.backend.button(BTN_RIGHT, true);
        this.backend.button(BTN_RIGHT, false);
        sleep(300);
    }

    key(keysym) {
        this.chord(keysym);
    }

    /** Presses `keys` together (`Keys.Control, Keys.Enter`). */
    chord(...keys) {
        this.backend.keys(keys);
        sleep(120);
    }

    type(text) {
        for (const ch of text) this.key(ch.codePointAt(0));
    }
}

/**
 * What the app shows (`debug-state`).
 *
 * @returns {import('../types/state.d.ts').State}
 */
export function state() {
    const path = `${work}/state.json`;
    remove(path);
    action('debug-state', path);
    let result = null;
    waitFor(() => {
        result = JSON.parse(readFile(path));
        return true;
    }, 2000, 5);
    if (!result) throw new Error('no answer to debug-state');
    return result;
}

/** A tap of evdev key `code`, for `Triggers.devices`. */
const tap = code => `${code}:1 50 ${code}:0`;

/**
 * Double Ctrl and the mouse triggers: made on devices that uti or uti-daemon
 * watches, else (no E2E_DAEMON) the daemon's signals.
 */
export class Triggers {
    constructor() {
        this.devices = os.createDevices();
        if (!this.devices) this.daemon = os.fakeDaemon();
    }

    _signal(name) {
        this.daemon.emit(name);
        sleep(100);
    }

    /** Sends `sequence` (`uinput-device.py`) to the devices. */
    play(sequence) {
        this.devices.send(sequence);
        sleep(100);
    }

    doubleCtrl(first = Ctrl.Left, second = first) {
        if (this.devices) this.play(`${tap(first)} 50 ${tap(second)}`);
        else this._signal('Triggered');
    }

    /** Left double click where the pointer is. */
    doubleClick() {
        if (this.devices) this.play(`${tap(BTN_LEFT)} 50 ${tap(BTN_LEFT)}`);
        else this._signal('DoubleClicked');
    }

    /** Right click while the left button is held. */
    leftRightClick() {
        if (this.devices) this.play(`${BTN_LEFT}:1 50 ${tap(BTN_RIGHT)} 50 ${BTN_LEFT}:0`);
        else this._signal('LeftRightClicked');
    }
}

/**
 * Top-left of the shown popup: asked on GNOME and Windows; elsewhere (no
 * one lists layer surfaces) where uti should have put it, `pointer` or the
 * center of its monitor. Clicks on rows then tell whether it is there.
 */
export function popupOrigin(pointer) {
    const told = os.windowOrigin(state);
    if (told) return told;
    if (AT_POINTER) return pointer;
    const {size} = state();
    const left = Math.floor(pointer[0] / MONITOR[0]) * MONITOR[0];
    return [left + Math.round((MONITOR[0] - size[0]) / 2), Math.round((MONITOR[1] - size[1]) / 2)];
}

/**
 * Saves the whole screen to <name>.png; where the desktop cannot, uti alone:
 * the popup or, with `settings`, the Settings window.
 */
export function screenshot(name, settings = false) {
    try {
        os.screenshot(`${work}/${name}.png`);
    } catch (e) {
        os.print(`     no screenshot: ${e.message}`);
        snapshot(name, settings);
    }
}

/** uti's config file `name`, parsed, with / in paths. */
export function config(name) {
    const text = readFile(`${configDir}/${name}`);
    return JSON.parse(WINDOWS ? text.replaceAll('\\\\', '/') : text);
}

/** Texts of the saved clipboard history, newest first. */
export function history() {
    try {
        return JSON.parse(readFile(historyFile)).items.map(i => i.text.replaceAll('\r\n', '\n'));
    } catch {
        return [];
    }
}

/**
 * Starts `text-app` (.js, .ps1): {text(): its area's text, ask(what): see there,
 * stop()}.
 */
export function startTextApp() {
    const out = `${work}/text-app.json`;
    remove(out);
    const app = os.spawnApp('text-app', [out], `${work}/text-app.log`);
    return {
        text: () => {
            let text = null;
            waitFor(() => {
                text = JSON.parse(readFile(out));
                return true;
            }, 200, 20);
            return text;
        },
        ask: what => {
            writeFile(`${out}.do`, JSON.stringify(what));
            waitFor(() => !exists(`${out}.do`));
        },
        stop: app.stop,
    };
}

/** Changes the settings row titled `title` as if used (`settings.rs`). */
export function setting(title, value = '') {
    action('debug-setting', `${title}=${value}`);
    sleep(300);
    return log().includes(`DEBUG setting ${title}=${value}: true`);
}

/** Restarts `name`, uti (by default as at login, hidden) or the daemon (`run.sh`, `run-windows.js`). */
export function restart(name, args = name === 'uti' ? '--minimized' : '') {
    const pid = () => readFile(`${work}/${name}.pid`).trim();
    const old = pid();
    writeFile(`${work}/restart-${name}`, `${args}\n`);
    if (name === 'uti') action('quit');
    else os.run('kill', old);
    waitFor(() => pid() !== old);
    if (name === 'uti') waitFor(() => state() !== null, 15000);
    else sleep(2000);
}

/** Bares the desktop's background, or starts one: {stop()}. */
export function startDesktop() {
    const desktop = os.startDesktop();
    sleep(2000);
    return desktop;
}

/** Center of row `index` of level `depth`, in global pixels. */
export function rowCenter(s, origin, depth, index) {
    const [x, y, w, h] = s.levels[depth].rows[index];
    return [origin[0] + x + w / 2, origin[1] + y + h / 2];
}

/** `rowCenter` now, once the row has a place: a rebuilt list first has none. */
export function shownRowCenter(origin, depth, index) {
    let s = null;
    waitFor(() => {
        s = state();
        return s.levels[depth].rows[index][2] > 0;
    });
    return rowCenter(s, origin, depth, index);
}

/** Lines the app printed so far, with / in paths. */
export function log() {
    const text = readFile(os.env('E2E_LOG'));
    return WINDOWS ? text.replaceAll('\r\n', '\n').replace(/\\{1,2}(?!")/g, '/') : text;
}

/**
 * Shows the popup with its top-left at `origin`, gives it keyboard focus and
 * switches to the Launcher tab; returns the state. Where the popup opens
 * centered, `origin` becomes its place there.
 */
export function showLauncher(input, origin) {
    waitFor(() => state() !== null, 15000);
    action('hide');
    waitFor(() => !state().visible);
    input.moveTo(...origin);
    action('show');
    waitFor(() => state().visible);
    waitFor(() => state().focused, 3000);
    sleep(600);
    if (!AT_POINTER) origin.splice(0, 2, ...popupOrigin(origin));
    // A shown window may not get keyboard focus here: click its header.
    input.moveTo(origin[0] + 190, origin[1] + 12);
    // It can have the keyboard before it is on the screen: a click would land
    // on what is behind it.
    waitFor(() => state().hovered, 15000);
    input.click();
    waitFor(() => state().focused);
    // Clipboard is the first tab.
    for (let i = 0; i < 3 && state().tab !== 'launcher'; i++) input.key(Keys.Right);
    onTab('launcher');
    return state();
}

/** Waits for `tab`, and until its page has slid in: rows are where they stay. */
export function onTab(tab) {
    const there = waitFor(() => state().tab === tab);
    sleep(500);
    return there;
}

/**
 * Starts `drag-source` (.js, .ps1), another app to drag from, with `items` and finds
 * its window by moving the pointer over the screen. Returns
 * {row(i): center of row i, log(): its output, stop()}.
 */
export function startDragSource(input, items) {
    const probe = `${work}/probe.json`;
    const out = `${work}/drag-source.log`;
    remove(probe);
    const app = os.spawnApp('drag-source', [JSON.stringify(items), probe], out);
    sleep(2000);
    let origin = null;
    const sweep = () => {
        for (let y = 60; y < MONITOR[1] && !origin; y += 40) {
            for (let x = 20; x < MONITOR[0] && !origin; x += 60) {
                input.moveTo(x, y);
                if (!exists(probe)) continue;
                sleep(300);
                // A slow first answer is of a place the pointer has left: go back
                // for one that is of where it is.
                for (let back = x; back >= 0 && !origin; back -= 60) {
                    remove(probe);
                    input.moveTo(back + 1, y);
                    if (!waitFor(() => exists(probe), 500)) continue;
                    sleep(100);
                    const [lx, ly] = JSON.parse(readFile(probe));
                    origin = [input.x - lx, input.y - ly];
                }
            }
        }
        return origin !== null;
    };
    // Again if its window takes longer to show.
    for (let i = 0; i < 10 && !sweep(); i++) sleep(1000);
    return {
        origin,
        row: i => [origin[0] + 130, origin[1] + 24 + 48 * i],
        log: () => readFile(out),
        stop: app.stop,
    };
}

/** Id of the feature the checks are about (`feature`). */
let current = null;

/**
 * Starts the checks of feature `id` of this scenario, listed as
 * `<scenario>.<id>` in spec.toml: it works when each of them passes.
 */
export function feature(id) {
    current = `${os.env('E2E_SCENARIO')}.${id}`;
}

export function check(ok, what) {
    if (!current) throw new Error(`no feature() before the check: ${what}`);
    os.print(`${ok ? 'ok  ' : 'FAIL'} [${current}] ${what}`);
    if (ok) return;
    failures.push(what);
    os.failed?.(failures.length);
}

/**
 * Clicks the shown menu entry with GAction `action` (`edit`, `add-folder`;
 * language independent); false when there is none.
 */
export function pick(input, origin, action) {
    const item = state().menuItems.find(i => i.action === action);
    if (!item) return false;
    const [x, y, w, h] = item.rect;
    input.glide(origin[0] + x + w / 2, origin[1] + y + h / 2, 60);
    input.click();
    // The click closes the menu and acts at once, but can arrive late.
    waitFor(() => !state().menu);
    sleep(400);
    return true;
}

/** Actions of the shown menu's entries. */
export function menuActions() {
    return state().menuItems.map(i => i.action);
}

/** Center of a rectangle in window coordinates, in global pixels. */
export function centerOf(origin, [x, y, w, h]) {
    return [origin[0] + x + w / 2, origin[1] + y + h / 2];
}

/**
 * Saves uti alone, the popup with its open levels or (`settings`) the Settings
 * window, to <name>.look.png, once nothing moves in it. look.py compares those
 * of look.js with the ones of main: they have to show the same each time.
 */
export function snapshot(name, settings = false) {
    const last = `${work}/last.png`;
    remove(last);
    action('debug-key', settings ? 'snap-settings' : 'snap');
    if (!waitFor(() => exists(last), 15000, 20)) throw new Error(`no picture for ${name}`);
    os.copyFile(last, `${work}/${name}.look.png`);
}

/** Ends the scenario; without it the checks do not count as complete. */
export function finish() {
    if (failures.length) {
        os.print(`${failures.length} failed`);
        os.exit(1);
    }
    os.exit(0);
}
