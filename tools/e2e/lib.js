// Helpers for e2e scenarios: input through the compositor (Mutter's
// RemoteDesktop API, or `wayland-input.py` and wtype), the app's
// GActions, and assertions on its `debug-state` JSON.

import Gdk from 'gi://Gdk?version=4.0';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import System from 'system';

const RD = 'org.gnome.Mutter.RemoteDesktop';
const APP = 'io.github.noppomario.uti';
const DAEMON = 'io.github.noppomario.uti.Daemon';
const APP_PATH = '/io/github/noppomario/uti';
const BTN_LEFT = 0x110;
const BTN_RIGHT = 0x111;
/** Size of a virtual monitor (`run.sh`). */
export const MONITOR = [1400, 900];
/** Size of all of them, side by side. */
const SCREEN = GLib.getenv('E2E_SCREEN').split('x').map(Number);

/** The compositor under test: gnome, kwin, sway or hyprland (`run.sh`). */
export const DESKTOP = GLib.getenv('E2E_DESKTOP') ?? 'gnome';
/** Whether the popup opens at the pointer here, or centered. */
export const AT_POINTER = DESKTOP !== 'sway';

export const Keys = {
    Up: 0xff52,
    Down: 0xff54,
    Left: 0xff51,
    Right: 0xff53,
    Enter: 0xff0d,
    Escape: 0xff1b,
    Tab: 0xff09,
    BackSpace: 0xff08,
    Delete: 0xffff,
    F2: 0xffbf,
    Menu: 0xff67,
    Control: 0xffe3,
};

/** evdev codes of the Ctrl keys, for `Triggers`. */
export const Ctrl = {Left: 29, Right: 97};

export const work = GLib.getenv('E2E_WORK');
const failures = [];

function call(name, path, iface, method, params = null, type = null) {
    return Gio.DBus.session.call_sync(
        name,
        path,
        iface,
        method,
        params,
        type ? new GLib.VariantType(type) : null,
        Gio.DBusCallFlags.NONE,
        -1,
        null,
    );
}

export function sleep(ms) {
    GLib.usleep(ms * 1000);
}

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

/** Input through Mutter's RemoteDesktop API. */
class MutterBackend {
    constructor() {
        const [session] = call(RD, '/org/gnome/Mutter/RemoteDesktop', RD, 'CreateSession', null, '(o)')
            .deepUnpack();
        this.session = session;
        this._rd('Start');
        // Relative motion only (no screencast stream): park in the
        // bottom-right corner (top-left is GNOME's hot corner). Motion that
        // would leave the monitor is dropped, so halve the step down to one
        // pixel, one axis at a time.
        for (let d = 1024; d >= 1; d /= 2) {
            for (let i = 0; i < 2; i++) {
                this._rd('NotifyPointerMotionRelative', new GLib.Variant('(dd)', [d, 0]));
                this._rd('NotifyPointerMotionRelative', new GLib.Variant('(dd)', [0, d]));
            }
        }
    }

    _rd(method, params = null) {
        call(RD, this.session, `${RD}.Session`, method, params);
    }

    move(x, y, x0, y0) {
        this._rd('NotifyPointerMotionRelative', new GLib.Variant('(dd)', [x - x0, y - y0]));
    }

    button(code, down) {
        this._rd('NotifyPointerButton', new GLib.Variant('(ib)', [code, down]));
    }

    keys(keysyms) {
        for (const k of keysyms) this._rd('NotifyKeyboardKeysym', new GLib.Variant('(ub)', [k, true]));
        for (const k of keysyms.toReversed()) this._rd('NotifyKeyboardKeysym', new GLib.Variant('(ub)', [k, false]));
    }
}

/** evdev codes of the keysyms scenarios use (US layout). */
const EVDEV = {
    0xff52: 103, 0xff54: 108, 0xff51: 105, 0xff53: 106, 0xff0d: 28, 0xff1b: 1, 0xff09: 15,
    0xff08: 14, 0xffff: 111, 0xffbf: 60, 0xff67: 127, 0xffe3: 29, 0x20: 57,
};
for (const [first, row] of [[2, '1234567890'], [16, 'qwertyuiop'], [30, 'asdfghjkl'], [44, 'zxcvbnm']])
    [...row].forEach((ch, i) => { EVDEV[ch.codePointAt(0)] = first + i; });
[[12, '-='], [26, '[]'], [39, ";'`"], [43, '\\'], [51, ',./']].forEach(([first, row]) =>
    [...row].forEach((ch, i) => { EVDEV[ch.codePointAt(0)] = first + i; }));
/** Characters typed with Shift: the key each is on. */
const SHIFTED = Object.fromEntries([
    ...[...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'].map(ch => [ch, ch.toLowerCase()]),
    ...[...'!@#$%^&*()_+{}:"~|<>?'].map((ch, i) => [ch, "1234567890-=[];'`\\,./"[i]]),
]);
const SHIFT = 42;

/** A Python helper of this folder that answers each line with "ok". */
class Helper {
    constructor(script, ...args) {
        this.script = script;
        this.process = Gio.Subprocess.new(
            ['python3', GLib.build_filenamev([here(), script]), ...args],
            Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE,
        );
        this.stdin = this.process.get_stdin_pipe();
        this.stdout = Gio.DataInputStream.new(this.process.get_stdout_pipe());
        this._answer();
    }

    _answer() {
        const [line] = this.stdout.read_line_utf8(null);
        if (line !== 'ok') throw new Error(`${this.script}: ${line}`);
    }

    send(...words) {
        this.stdin.write_all(new TextEncoder().encode(`${words.join(' ')}\n`), null);
        this._answer();
    }
}

/** Input through `wayland-input.py`. */
class WaylandBackend {
    constructor() {
        this.helper = new Helper('wayland-input.py', GLib.getenv('E2E_PROTOCOLS'), ...SCREEN.map(String));
    }

    _send(...words) {
        this.helper.send(...words);
    }

    move(x, y) {
        this._send('move', x, y);
    }

    button(code, down) {
        this._send('button', code, down ? 1 : 0);
    }

    keys(keysyms) {
        const codes = keysyms.flatMap(k => {
            const plain = k < 0x7f && SHIFTED[String.fromCodePoint(k)];
            const code = EVDEV[plain ? plain.codePointAt(0) : k];
            if (!code) throw new Error(`no key for keysym ${k}`);
            return plain ? [SHIFT, code] : [code];
        });
        for (const code of codes) this._send('key', code, 1);
        for (const code of codes.toReversed()) this._send('key', code, 0);
    }
}

/** wtype's names of the keysyms scenarios use. */
const WTYPE = {
    0xff52: 'Up', 0xff54: 'Down', 0xff51: 'Left', 0xff53: 'Right', 0xff0d: 'Return', 0xff1b: 'Escape',
    0xff09: 'Tab', 0xff08: 'BackSpace', 0xffff: 'Delete', 0xffbf: 'F2', 0xff67: 'Menu', 0x20: 'space',
};

/** Pointer through `wayland-input.py`, keyboard through wtype (wlroots, Hyprland). */
class WlrootsBackend extends WaylandBackend {
    keys(keysyms) {
        const mods = keysyms.filter(k => k === Keys.Control);
        const rest = keysyms.filter(k => k !== Keys.Control);
        run(
            'wtype',
            ...mods.flatMap(() => ['-M', 'ctrl']),
            // Its named keys ignore case.
            ...rest.flatMap(k => (WTYPE[k] || mods.length ? ['-k', WTYPE[k] ?? String.fromCodePoint(k)] : [String.fromCodePoint(k)])),
            ...mods.flatMap(() => ['-m', 'ctrl']),
        );
    }
}

/** Runs a command to its end; throws if it fails. Returns its output. */
function run(...argv) {
    const [, out, err, status] = GLib.spawn_sync(null, argv, null, GLib.SpawnFlags.SEARCH_PATH, null);
    if (status !== 0) throw new Error(`${argv.join(' ')}: ${new TextDecoder().decode(err)}`);
    return new TextDecoder().decode(out);
}

/** Folder of these scripts. */
function here() {
    return GLib.path_get_dirname(GLib.filename_from_uri(import.meta.url)[0]);
}

/** Virtual pointer and keyboard. Coordinates are global (monitor) pixels. */
export class Input {
    constructor() {
        this.backend = new {gnome: MutterBackend, kwin: WaylandBackend, sway: WlrootsBackend, hyprland: WlrootsBackend}[DESKTOP]();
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
     * dragging), then release.
     */
    drag(x, y, {hold = 200, during = null} = {}) {
        this.button(true);
        this.glide(this.x + 4, this.y + 6, 80, 4);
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

/** Activates a GAction of the app (see `register_actions`). */
export function action(name, param = null) {
    const params = param === null ? [] : [new GLib.Variant('s', param)];
    call(
        APP,
        APP_PATH,
        'org.freedesktop.Application',
        'ActivateAction',
        new GLib.Variant('(sava{sv})', [name, params, {}]),
    );
}

/** The app's Launcher state (`debug-state`). */
export function state() {
    const path = `${work}/state.json`;
    GLib.unlink(path);
    action('debug-state', path);
    let text = null;
    waitFor(() => {
        const [ok, bytes] = GLib.file_get_contents(path);
        if (ok) text = new TextDecoder().decode(bytes);
        return ok;
    }, 2000, 5);
    return JSON.parse(text);
}

/** A tap of evdev key `code`, for `Triggers.devices`. */
const tap = code => `${code}:1 50 ${code}:0`;

/**
 * What uti-daemon detects: made on virtual devices for the real one
 * (E2E_DAEMON), else its signals.
 */
export class Triggers {
    constructor() {
        if (GLib.getenv('E2E_DAEMON')) {
            this.devices = new Helper('uinput-device.py');
        } else {
            Gio.bus_own_name_on_connection(Gio.DBus.session, DAEMON, Gio.BusNameOwnerFlags.NONE, null, null);
            sleep(300);
        }
    }

    _signal(name) {
        Gio.DBus.session.emit_signal(null, '/io/github/noppomario/uti/Daemon', `${DAEMON}1`, name, null);
        Gio.DBus.session.flush_sync(null);
        sleep(100);
    }

    /** Sends `sequence` (`uinput-device.py`) to the virtual devices. */
    play(sequence) {
        this.devices.send(sequence);
        sleep(100);
    }

    doubleCtrl(first = Ctrl.Left, second = first) {
        if (this.devices) this.play(`${tap(first)} 50 ${tap(second)}`);
        else this._signal('Triggered');
    }

    /** Left double click where the pointer is; only the daemon sees it. */
    doubleClick() {
        if (this.devices) this.play(`${tap(BTN_LEFT)} 50 ${tap(BTN_LEFT)}`);
        else this._signal('DoubleClicked');
    }

    /** Right click while the left button is held; only the daemon sees it. */
    leftRightClick() {
        if (this.devices) this.play(`${BTN_LEFT}:1 50 ${tap(BTN_RIGHT)} 50 ${BTN_LEFT}:0`);
        else this._signal('LeftRightClicked');
    }
}

/** Runs `js` in the Shell (GNOME; `--unsafe-mode`); its JSON result. */
export function shellEval(js) {
    const [ok, result] = call(
        'org.gnome.Shell',
        '/org/gnome/Shell',
        'org.gnome.Shell',
        'Eval',
        new GLib.Variant('(s)', [js]),
        '(bs)',
    ).deepUnpack();
    if (!ok) throw new Error(`Eval: ${result}`);
    return JSON.parse(result);
}

/**
 * Top-left of the shown popup: asked from the Shell on GNOME; elsewhere (no
 * one lists layer surfaces) where uti should have put it, `pointer` or the
 * center of its monitor. Clicks on rows then tell whether it is there.
 */
export function popupOrigin(pointer) {
    if (DESKTOP === 'gnome')
        return shellEval(
            `(() => { const w = global.get_window_actors().map(a => a.meta_window).find(w => w.title === 'uti');
            const r = w?.get_frame_rect(); return r ? [r.x, r.y] : []; })()`,
        );
    if (AT_POINTER) return pointer;
    const {size} = state();
    const left = Math.floor(pointer[0] / MONITOR[0]) * MONITOR[0];
    return [left + Math.round((MONITOR[0] - size[0]) / 2), Math.round((MONITOR[1] - size[1]) / 2)];
}

/** Saves the whole screen to <name>.png, where the compositor can. */
export function screenshot(name) {
    const path = `${work}/${name}.png`;
    if (DESKTOP === 'gnome') {
        const iface = 'org.gnome.Shell.Screenshot';
        call(iface, '/org/gnome/Shell/Screenshot', iface, 'Screenshot', new GLib.Variant('(bbs)', [true, false, path]));
    } else if (DESKTOP !== 'kwin') {
        run('grim', '-c', path);
    } else {
        try {
            kwinScreenshot(path);
        } catch (e) {
            // KWin's virtual output draws nothing without a GPU: uti alone.
            print(`     no KWin screenshot: ${e.message}`);
            snapshot(name);
        }
    }
}

/** Saves the workspace through KWin's ScreenShot2, which writes raw pixels. */
function kwinScreenshot(path) {
    const [file] = Gio.File.new_tmp('uti-e2e-XXXXXX');
    const raw = file.replace(null, false, Gio.FileCreateFlags.NONE, null);
    const [result] = Gio.DBus.session.call_with_unix_fd_list_sync(
        'org.kde.KWin.ScreenShot2',
        '/org/kde/KWin/ScreenShot2',
        'org.kde.KWin.ScreenShot2',
        'CaptureWorkspace',
        new GLib.Variant('(a{sv}h)', [{'include-cursor': new GLib.Variant('b', true)}, 0]),
        new GLib.VariantType('(a{sv})'),
        Gio.DBusCallFlags.NONE,
        10000,
        Gio.UnixFDList.new_from_array([raw.get_fd()]),
        null,
    );
    const [{width, height, stride}] = result.recursiveUnpack();
    let bytes = null;
    waitFor(() => {
        bytes = file.load_bytes(null)[0];
        return bytes.get_size() >= stride * height;
    });
    // QImage's 32-bit formats: BGRA in memory.
    Gdk.MemoryTexture.new(width, height, Gdk.MemoryFormat.B8G8R8A8_PREMULTIPLIED, bytes, stride).save_to_png(path);
    file.delete(null);
}

/** The text of file `path`. */
export function readFile(path) {
    return new TextDecoder().decode(GLib.file_get_contents(path)[1]);
}

/** uti's config file `name`, parsed. */
export function config(name) {
    return JSON.parse(readFile(`${work}/config/uti/${name}`));
}

/** Texts of the saved clipboard history, newest first. */
export function history() {
    try {
        return JSON.parse(readFile(`${work}/data/uti/clipboard.json`)).items.map(i => i.text);
    } catch {
        return [];
    }
}

/**
 * Starts `text-app.js`: {text(): its area's text, ask(what): see there,
 * stop()}.
 */
export function startTextApp() {
    const out = `${work}/text-app.json`;
    GLib.unlink(out);
    const app = spawnApp('text-app.js', [out], `${work}/text-app.log`);
    return {
        text: () => JSON.parse(readFile(out)),
        ask: what => {
            GLib.file_set_contents(`${out}.tmp`, JSON.stringify(what));
            Gio.File.new_for_path(`${out}.tmp`).move(Gio.File.new_for_path(`${out}.do`), Gio.FileCopyFlags.OVERWRITE, null, null);
            waitFor(() => !GLib.file_test(`${out}.do`, GLib.FileTest.EXISTS));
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

/** Runs uti once more with `args`, as a key binding would; its output. */
export function runUti(...args) {
    return run('sh', '-c', `${GLib.getenv('E2E_UTI')} "$@"`, 'uti', ...args);
}

/** Restarts `name`, uti (by default as at login, hidden) or the daemon (`run.sh`). */
export function restart(name, args = name === 'uti' ? '--minimized' : '') {
    const pid = () => readFile(`${work}/${name}.pid`).trim();
    const old = pid();
    GLib.file_set_contents(`${work}/restart-${name}`, `${args}\n`);
    if (name === 'uti') action('quit');
    else run('kill', old);
    waitFor(() => pid() !== old);
    if (name === 'uti') waitFor(() => state() !== null, 15000);
    else sleep(2000);
}

/** Starts `desktop-app.js`, a desktop background: {stop()}. */
export function startDesktop() {
    const app = spawnApp('desktop-app.js', [], `${work}/desktop-app.log`, ['LD_PRELOAD=libgtk4-layer-shell.so.0']);
    sleep(2000);
    return app;
}

/** Starts another GTK app of this folder, its output in `log`. */
function spawnApp(script, args, log, more = []) {
    const env = GLib.get_environ().concat(more, [`WAYLAND_DISPLAY=${GLib.getenv('E2E_DISPLAY')}`, 'GDK_BACKEND=wayland', 'GTK_A11Y=none']);
    const path = GLib.build_filenamev([here(), script]);
    const argv = ['sh', '-c', 'log=$1; shift; exec gjs -m "$0" "$@" >"$log" 2>&1', path, log, ...args];
    const [, pid] = GLib.spawn_async(null, argv, env, GLib.SpawnFlags.SEARCH_PATH | GLib.SpawnFlags.DO_NOT_REAP_CHILD, null);
    return {stop: () => GLib.spawn_command_line_sync(`kill ${pid}`)};
}

/** Center of row `index` of level `depth`, in global pixels. */
export function rowCenter(s, origin, depth, index) {
    const [x, y, w, h] = s.levels[depth].rows[index];
    return [origin[0] + x + w / 2, origin[1] + y + h / 2];
}

/** Lines the app printed so far. */
export function log() {
    const [, bytes] = GLib.file_get_contents(GLib.getenv('E2E_LOG'));
    return new TextDecoder().decode(bytes);
}

/**
 * Shows the popup with its top-left at `origin`, gives it keyboard focus and
 * switches to the Launcher tab; returns the state. Where the popup opens
 * centered, `origin` becomes its place there.
 */
export function showLauncher(input, origin) {
    action('hide');
    waitFor(() => !state().visible);
    input.moveTo(...origin);
    action('show');
    waitFor(() => state().visible);
    sleep(600);
    if (!AT_POINTER) origin.splice(0, 2, ...popupOrigin(origin));
    // A shown window may not get keyboard focus here: click its header.
    input.moveTo(origin[0] + 190, origin[1] + 12);
    input.click();
    waitFor(() => state().active !== undefined && log().includes('active=true'));
    // Clipboard is the first tab.
    for (let i = 0; i < 3 && state().tab !== 'launcher'; i++) input.key(Keys.Right);
    return state();
}

/**
 * Starts `drag-source.js` (another app to drag from) with `items` and finds
 * its window by moving the pointer over the screen. Returns
 * {row(i): center of row i, log(): its output, stop()}.
 */
export function startDragSource(input, items) {
    const probe = `${work}/probe.json`;
    const out = `${work}/drag-source.log`;
    GLib.unlink(probe);
    const app = spawnApp('drag-source.js', [JSON.stringify(items), probe], out);
    sleep(2000);
    let origin = null;
    for (let y = 60; y < MONITOR[1] && !origin; y += 40) {
        for (let x = 20; x < MONITOR[0] && !origin; x += 60) {
            input.moveTo(x, y);
            if (GLib.file_test(probe, GLib.FileTest.EXISTS)) {
                sleep(100);
                const [, bytes] = GLib.file_get_contents(probe);
                const [lx, ly] = JSON.parse(new TextDecoder().decode(bytes));
                origin = [input.x - lx, input.y - ly];
            }
        }
    }
    return {
        origin,
        row: i => [origin[0] + 130, origin[1] + 24 + 48 * i],
        log: () => new TextDecoder().decode(GLib.file_get_contents(out)[1]),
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
    current = `${GLib.getenv('E2E_SCENARIO')}.${id}`;
}

export function check(ok, what) {
    if (!current) throw new Error(`no feature() before the check: ${what}`);
    print(`${ok ? 'ok  ' : 'FAIL'} [${current}] ${what}`);
    if (!ok) failures.push(what);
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

/** Saves a PNG of the window and its open levels to target/e2e/<name>.png. */
export function snapshot(name) {
    action('debug-key', 'snap');
    sleep(800);
    Gio.File.new_for_path(`${work}/last.png`).copy(
        Gio.File.new_for_path(`${work}/${name}.png`),
        Gio.FileCopyFlags.OVERWRITE,
        null,
        null,
    );
}

/** Ends the scenario; without it the checks do not count as complete. */
export function finish() {
    if (failures.length) {
        print(`${failures.length} failed`);
        System.exit(1);
    }
}
