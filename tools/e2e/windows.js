// What lib.js needs of the system, on Windows (Node): files, processes, the
// app's actions through `UTI_DEBUG_COMMANDS`, and input and screenshots
// through windows-input.ps1.

import {execFileSync, spawn} from 'node:child_process';
import {
    copyFileSync,
    existsSync,
    mkdirSync,
    openSync,
    readFileSync,
    renameSync,
    rmSync,
    writeFileSync,
    writeSync,
} from 'node:fs';
import {dirname, join} from 'node:path';
import {Worker} from 'node:worker_threads';
import {evdevCodes, Keys} from './keys.js';

const POWERSHELL = ['powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File'];
const RUN_KEY = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run';

export const env = name => process.env[name] ?? null;
export const print = text => writeSync(1, `${text}\n`);
export const exit = status => process.exit(status);
const work = env('E2E_WORK');

export function sleep(ms) {
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

/** The text of file `path`. */
export const readFile = path => readFileSync(path, 'utf8');

/** Replaces file `path` in one step. */
export function writeFile(path, text) {
    mkdirSync(dirname(path), {recursive: true});
    writeFileSync(`${path}.new`, text);
    // The reader of the old one may have it open.
    for (let i = 0; ; i++) {
        try {
            return renameSync(`${path}.new`, path);
        } catch (e) {
            if (i === 100) throw e;
            sleep(10);
        }
    }
}

export const exists = path => existsSync(path);
export const remove = path => rmSync(path, {force: true, maxRetries: 20});
export const copyFile = (from, to) => copyFileSync(from, to);
export const inPath = () => false;

/** Runs a command to its end; throws if it fails. Returns its output. */
export function run(...[file, ...args]) {
    return execFileSync(file, args, {encoding: 'utf8', timeout: 20000});
}

/** Body of `Helper`'s thread: owns the process, whose lines are answers. */
const HELPER = `
const {parentPort, workerData} = require('node:worker_threads');
const {file, args, flag, bytes} = workerData;
const child = require('node:child_process').spawn(file, args, {stdio: ['pipe', 'pipe', 'inherit']});
const answer = line => {
    const text = Buffer.from(line);
    bytes.set(text);
    Atomics.store(flag, 0, text.length + 1);
    Atomics.notify(flag, 0);
};
let rest = '';
child.stdout.on('data', chunk => {
    const lines = (rest + chunk).split('\\n');
    rest = lines.pop();
    for (const line of lines) answer(line.trim());
});
child.on('exit', status => answer('ended: ' + status));
parentPort.on('message', line => child.stdin.write(line + '\\n'));
`;

/** windows-input.ps1, which answers each line with "ok" and a result. */
class Helper {
    constructor() {
        this.flag = new Int32Array(new SharedArrayBuffer(4));
        this.bytes = new Uint8Array(new SharedArrayBuffer(4096));
        const [file, ...args] = [...POWERSHELL, join(import.meta.dirname, 'windows-input.ps1')];
        this.worker = new Worker(HELPER, {eval: true, workerData: {file, args, flag: this.flag, bytes: this.bytes}});
        this._answer();
    }

    _answer() {
        if (Atomics.wait(this.flag, 0, 0, 30000) === 'timed-out') throw new Error('windows-input.ps1 does not answer');
        const line = Buffer.from(this.bytes.slice(0, Atomics.load(this.flag, 0) - 1)).toString();
        Atomics.store(this.flag, 0, 0);
        if (!/^ok\b/.test(line)) throw new Error(`windows-input.ps1: ${line}`);
        return line.slice(3);
    }

    send(...words) {
        this.worker.postMessage(words.join(' '));
        return this._answer();
    }
}

let helper = null;
/** The one helper: input is one queue. */
function input() {
    helper ??= new Helper();
    return helper;
}

/** The mouse and keyboard. */
export function createBackend() {
    return {
        move: (x, y) => input().send('move', Math.round(x), Math.round(y)),
        button: (code, down) => input().send('play', `${code}:${down ? 1 : 0}`),
        keys: keysyms => {
            const codes = evdevCodes(keysyms);
            input().send('play', ...codes.map(c => `${c}:1`), ...codes.toReversed().map(c => `${c}:0`));
        },
    };
}

/** What uti's hooks see is the same input. */
export function createDevices() {
    return {send: sequence => input().send('play', sequence)};
}

/** Activates a GAction of the app (see `register_actions`). */
export function action(name, param = null) {
    const path = env('E2E_COMMANDS');
    for (let t = 0; exists(path) && t < 5000; t += 5) sleep(5);
    writeFile(path, param === null ? name : `${name}\t${param}`);
}

/** Top-left of the shown popup, without its shadow. */
export function windowOrigin(state) {
    const [x, y] = input().send('window').split(' ').map(Number);
    const [dx, dy] = state().offset;
    return [Math.round(x + dx), Math.round(y + dy)];
}

/** No service there works for uti. */
export const strangerCan = () => [];

/** Only GNOME has extensions. */
export const enableExtension = () => {};
export const showTrayIcon = () => {};

/** Titles of the windows Alt+Tab offers: not told here. */
export const switcher = () => null;

/** Saves the whole screen to `path` (.png or .jpg). */
export function screenshot(path) {
    input().send('screenshot', path);
}

/** A failed check: what the screen showed, for the first few. */
export function failed(count) {
    if (count <= 3) screenshot(join(work, `fail-${count}.jpg`));
}

/** Starts <name>.ps1 of this folder, its output in `log`: {stop()}. */
export function spawnApp(name, args, log) {
    const [file, ...first] = POWERSHELL;
    const out = openSync(log, 'w');
    const child = spawn(file, [...first, join(import.meta.dirname, `${name}.ps1`), ...args], {stdio: ['ignore', out, out]});
    return {
        stop: () => {
            try {
                run('taskkill', '/f', '/t', '/pid', `${child.pid}`);
            } catch (e) {
                print(`     ${e.message}`);
            }
        },
    };
}

/** Minimizes every window: {stop()} brings them back. */
export function startDesktop() {
    input().send('minimize');
    return {stop: () => input().send('restore')};
}

/** Runs uti once more with `args`; its output. */
export const runUti = (...args) => run(env('E2E_UTI'), ...args);

/** Whether uti runs. */
export function running() {
    const pid = readFile(join(work, 'uti.pid')).trim();
    return run('tasklist', '/nh', '/fi', `PID eq ${pid}`).includes('uti.exe');
}

/** Makes the system's style dark or light, and tells the windows. */
export function setDark(dark) {
    const key = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize';
    run('reg', 'add', key, '/v', 'AppsUseLightTheme', '/t', 'REG_DWORD', '/d', dark ? '0' : '1', '/f');
    input().send('style');
}

/** What starts uti with the session; null: nothing. */
export function autostart() {
    try {
        return run('reg', 'query', RUN_KEY, '/v', 'uti');
    } catch {
        return null;
    }
}

/** The tray icon: {icon(): shown, click(), labels(): the menu's, choose(label)}. */
export function createTray(pointer) {
    const send = (...words) => input().send(...words);
    const open = () => {
        send('tray', 'right');
        sleep(500);
        return JSON.parse(send('menu'));
    };
    return {
        icon: () => send('tray', 'icon') === 'true',
        click: () => send('tray', 'left'),
        labels: () => {
            const labels = open();
            pointer.key(Keys.Escape);
            sleep(300);
            return labels;
        },
        choose: label => {
            for (let i = open().indexOf(label); i >= 0; i--) pointer.key(Keys.Down);
            pointer.key(Keys.Enter);
        },
    };
}
