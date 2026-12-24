// What lib.js needs of the system, on Linux (gjs): files, processes, D-Bus,
// and input and screenshots through the compositor (Mutter's RemoteDesktop
// API, or `wayland-input.py` and wtype).

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import System from 'system';
import {evdevCodes, Keys} from './keys.js';

const RD = 'org.gnome.Mutter.RemoteDesktop';
const APP = 'io.github.noppomario.uti';
const DAEMON = 'io.github.noppomario.uti.Daemon';
const APP_PATH = '/io/github/noppomario/uti';
const SNI = 'org.kde.StatusNotifierItem';
const WATCHER = 'org.kde.StatusNotifierWatcher';
const MENU = 'com.canonical.dbusmenu';

export const env = name => GLib.getenv(name);
export const print = text => globalThis.print(text);
export const exit = status => System.exit(status);
const DESKTOP = env('E2E_DESKTOP');
const work = env('E2E_WORK');

export function sleep(ms) {
    GLib.usleep(ms * 1000);
}

/** The text of file `path`. */
export function readFile(path) {
    return new TextDecoder().decode(GLib.file_get_contents(path)[1]);
}

/** Replaces file `path` in one step; its folder may not be there yet. */
export function writeFile(path, text) {
    GLib.mkdir_with_parents(GLib.path_get_dirname(path), 0o755);
    GLib.file_set_contents(path, text);
}

export const exists = path => GLib.file_test(path, GLib.FileTest.EXISTS);
export const remove = path => GLib.unlink(path);
export const copyFile = (from, to) => run('cp', from, to);
export const inPath = program => GLib.find_program_in_path(program) !== null;

/** @returns {any} */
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

/** Runs a command to its end; throws if it fails. Returns its output. */
export function run(...argv) {
    const [, out, err, status] = GLib.spawn_sync(null, argv, null, GLib.SpawnFlags.SEARCH_PATH, null);
    if (status !== 0) throw new Error(`${argv.join(' ')}: ${new TextDecoder().decode(err)}`);
    return new TextDecoder().decode(out);
}

/** Folder of these scripts. */
function here() {
    return GLib.path_get_dirname(GLib.filename_from_uri(import.meta.url)[0]);
}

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

/** Input through Mutter's RemoteDesktop API. */
class MutterBackend {
    constructor() {
        const [session] = call(RD, '/org/gnome/Mutter/RemoteDesktop', RD, 'CreateSession', null, '(o)')
            .deepUnpack();
        this.session = session;
        this._rd('Start');
        // The Shell has no keyboard until the first key, which is then lost: Shift.
        this.keys([0xffe1]);
        sleep(300);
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

/** Input through `wayland-input.py`. */
class WaylandBackend {
    constructor(screen) {
        this.helper = new Helper('wayland-input.py', env('E2E_PROTOCOLS'), ...screen.map(String));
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
        const codes = evdevCodes(keysyms);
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

/** The input of the compositor under test. */
export function createBackend(screen) {
    return new {gnome: MutterBackend, kwin: WaylandBackend, sway: WlrootsBackend, hyprland: WlrootsBackend}[DESKTOP](screen);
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

/** Stands in for uti-daemon: {emit(signal)}. */
export function fakeDaemon() {
    Gio.bus_own_name_on_connection(Gio.DBus.session, DAEMON, Gio.BusNameOwnerFlags.NONE, null, null);
    sleep(300);
    return {
        emit: name => {
            Gio.DBus.session.emit_signal(null, '/io/github/noppomario/uti/Daemon', `${DAEMON}1`, name, null);
            Gio.DBus.session.flush_sync(null);
        },
    };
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

/** Top-left of the shown popup, where the compositor tells (GNOME); else null. */
export function windowOrigin() {
    if (DESKTOP !== 'gnome') return null;
    return shellEval(
        `(() => { const w = global.get_window_actors().map(a => a.meta_window).find(w => w.title === 'uti');
        const r = w?.get_frame_rect(); return r ? [r.x, r.y] : []; })()`,
    );
}

/**
 * What other programs than uti may do through the services that press keys,
 * hold the mouse and raise windows for uti; should be nothing.
 */
export function strangerCan() {
    const shell = 'io.github.noppomario.uti.Shell';
    /** @type {[string, string, GLib.Variant][]} */
    const calls = [];
    if (env('E2E_DAEMON')) calls.push([DAEMON, 'SetMouseGrab', new GLib.Variant('(b)', [false])]);
    if (DESKTOP === 'gnome')
        calls.push(
            [shell, 'SetAbove', new GLib.Variant('(b)', [false])],
        );
    return calls
        .filter(([name, method, params]) => {
            try {
                call(name, `/${name.replaceAll('.', '/')}`, `${name}1`, method, params);
                return true;
            } catch (e) {
                if (!String(e).includes('AccessDenied')) throw e;
                return false;
            }
        })
        .map(([, method]) => method);
}

/** Turns uti for GNOME off or on. */
export function enableExtension(on) {
    shellEval(`(Main.extensionManager.${on ? 'enable' : 'disable'}Extension('uti@noppomario.github.io'), true)`);
    sleep(1000);
}

/** Sets its setting for the icon in the panel. */
export function showTrayIcon(on) {
    shellEval(`Main.extensionManager.lookup('uti@noppomario.github.io').stateObj.getSettings().set_boolean('enable-tray-icon', ${on})`);
    sleep(500);
}

/** Titles of the windows Alt+Tab offers, where the compositor tells (GNOME); else null. */
export function switcher() {
    if (DESKTOP !== 'gnome') return null;
    return shellEval('global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null).filter(w => !w.skip_taskbar).map(w => w.title)');
}

/** Saves the whole screen to PNG `path`; throws where it cannot. */
export function screenshot(path) {
    if (DESKTOP === 'gnome') {
        const iface = 'org.gnome.Shell.Screenshot';
        call(iface, '/org/gnome/Shell/Screenshot', iface, 'Screenshot', new GLib.Variant('(bbs)', [true, false, path]));
    } else if (DESKTOP === 'kwin') {
        throw new Error("KWin's virtual output draws nothing without a GPU");
    } else {
        run('grim', '-c', path);
    }
}

/** Starts GTK app <name>.js of this folder, its output in `log`: {stop()}. */
export function spawnApp(name, args, log) {
    const more = name === 'desktop-app' ? ['LD_PRELOAD=libgtk4-layer-shell.so.0'] : [];
    const environ = GLib.get_environ().concat(more, [`WAYLAND_DISPLAY=${env('E2E_DISPLAY')}`, 'GDK_BACKEND=wayland', 'GTK_A11Y=none']);
    const path = GLib.build_filenamev([here(), `${name}.js`]);
    const argv = ['sh', '-c', 'log=$1; shift; exec gjs -m "$0" "$@" >"$log" 2>&1', path, log, ...args];
    const [, pid] = GLib.spawn_async(null, argv, environ, GLib.SpawnFlags.SEARCH_PATH | GLib.SpawnFlags.DO_NOT_REAP_CHILD, null);
    return {stop: () => GLib.spawn_command_line_sync(`kill ${pid}`)};
}

/** Plasma draws the desktop itself; KWin alone has none. */
export function startDesktop() {
    return DESKTOP === 'kwin' ? spawnApp('desktop-app', [], `${work}/desktop-app.log`) : {stop: () => {}};
}

/** Runs uti once more with `args`, as a key binding would; its output. */
export function runUti(...args) {
    return run('sh', '-c', `${env('E2E_UTI')} "$@"`, 'uti', ...args);
}

/** Virtual devices for the real daemon, if it runs (E2E_DAEMON). */
export function createDevices() {
    return env('E2E_DAEMON') ? new Helper('uinput-device.py') : null;
}

/** A panel's side of the tray: the registered icon. */
class TrayHost {
    constructor() {
        this.item = null;
        const xml = `<node><interface name="${WATCHER}">
            <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
            <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
        </interface></node>`;
        const bus = Gio.DBus.session;
        const info = Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0];
        bus.register_object(
            '/StatusNotifierWatcher',
            info,
            (_conn, sender, _path, _iface, _method, params, invocation) => {
                const [service] = params.deepUnpack();
                this.item = service.startsWith('/') ? [sender, service] : [service, '/StatusNotifierItem'];
                invocation.return_value(null);
            },
            () => new GLib.Variant('b', true),
            null,
        );
        Gio.bus_own_name_on_connection(bus, WATCHER, Gio.BusNameOwnerFlags.NONE, null, null);
        this._wait(() => this.item);
    }

    /** Waits with the main loop running, which answers the calls. */
    _wait(done) {
        for (let t = 0; t < 5000 && !done(); t += 20) {
            while (GLib.MainContext.default().iteration(false));
            sleep(20);
        }
    }

    /** @returns {any} */
    _call(path, iface, method, params, type = null) {
        return Gio.DBus.session.call_sync(this.item[0], path, iface, method, params, type && new GLib.VariantType(type), 0, 2000, null);
    }

    icon() {
        return this.item !== null && this._property('IconName') === APP && this._property('Status') === 'Active';
    }

    _property(name) {
        return this._call(this.item[1], 'org.freedesktop.DBus.Properties', 'Get', new GLib.Variant('(ss)', [SNI, name]), '(v)')
            .deepUnpack()[0]
            .deepUnpack();
    }

    click() {
        this._call(this.item[1], SNI, 'Activate', new GLib.Variant('(ii)', [0, 0]));
    }

    /** The menu's labels, with their ids. */
    _entries() {
        const [, [, , children]] = this._call(
            this._property('Menu'),
            MENU,
            'GetLayout',
            new GLib.Variant('(iias)', [0, -1, []]),
        ).recursiveUnpack();
        return children.filter(([, props]) => props.label).map(([id, props]) => [props.label, id]);
    }

    labels() {
        return this._entries().map(([label]) => label);
    }

    choose(label) {
        const id = Object.fromEntries(this._entries())[label];
        this._call(
            this._property('Menu'),
            MENU,
            'Event',
            new GLib.Variant('(isvu)', [id, 'clicked', new GLib.Variant('i', 0), 0]),
        );
    }
}

/** The same through GNOME Shell's panel. */
class PanelButton {
    _eval(js) {
        return shellEval(`(() => {
            const button = Main.panel.statusArea['uti@noppomario.github.io'];
            ${js}
        })()`);
    }

    icon() {
        return this._eval('return Boolean(button?.visible);');
    }

    click() {
        this.choose('Show/Hide');
    }

    labels() {
        return this._eval('return button.menu._getMenuItems().filter(i => i.label?.text).map(i => i.label.text);');
    }

    open() {
        this._eval('button.menu.open(); return true;');
    }

    close() {
        this._eval('button.menu.close(); return true;');
    }

    choose(label) {
        this.open();
        this._eval(`button.menu._getMenuItems().find(i => i.label?.text === ${JSON.stringify(label)}).activate(null);
            return true;`);
    }
}

/** The tray as a panel sees it: {icon(): shown, click(), labels(): the menu's, choose(label)}. */
export function createTray() {
    return DESKTOP === 'gnome' ? new PanelButton() : new TrayHost();
}

/** Whether uti runs. */
export const running = () => exists(`/proc/${readFile(`${work}/uti.pid`).trim()}`);

/** Makes the system's style dark or light. */
export function setDark(dark) {
    run('gsettings', 'set', 'org.gnome.desktop.interface', 'color-scheme', dark ? 'prefer-dark' : 'default');
}

/** What starts uti with the session; null: nothing. */
export function autostart() {
    const path = `${work}/config/autostart/uti.desktop`;
    return exists(path) ? readFile(path) : null;
}
