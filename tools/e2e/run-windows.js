// run.sh for Windows: runs scenarios one after another on the desktop of the
// session, against a portable folder of uti (its data folder is emptied).
// One that fails is run again, to tell a busy machine from a plain bug; the
// run fails either way.
// Usage: node tools/e2e/run-windows.js --app dist/uti --out DIR [--shard I/N]
//   [scenario..] (default: those spec.toml has for Windows)
// Env: E2E_TEST (the built scenarios of e2e/), E2E_REPEAT (how often each has to pass, default 1)

import {execFileSync, spawn} from 'node:child_process';
import {appendFileSync, cpSync, existsSync, mkdirSync, openSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync} from 'node:fs';
import {join, parse, resolve} from 'node:path';
import {setTimeout as sleep} from 'node:timers/promises';
import {parseArgs} from 'node:util';

const SECONDS = 180;
const here = import.meta.dirname;
const {values, positionals} = parseArgs({
    options: {app: {type: 'string'}, out: {type: 'string'}, shard: {type: 'string', default: '1/1'}},
    allowPositionals: true,
});
const app = resolve(values.app);
const exe = join(app, 'uti.exe');
const settings = join(app, 'data');
const out = resolve(values.out);
const slashes = path => path.replaceAll('\\', '/');
const powershell = (...args) =>
    execFileSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', ...args], {encoding: 'utf8'}).trim();

/** Adds an app "E2E Editor" to the Start menu; its id there. */
function addEditor() {
    return powershell('-Command', `
        $link = "$([Environment]::GetFolderPath('Programs'))\\E2E Editor.lnk"
        $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
        # Ends at once, without a window.
        $shortcut.TargetPath = "$env:SystemRoot\\System32\\rundll32.exe"
        $shortcut.Save()
        for ($i = 0; $i -lt 60; $i++) {
            $app = Get-StartApps | Where-Object Name -eq "E2E Editor"
            if ($app) { $app.AppID; break }
            Start-Sleep -Milliseconds 500
        }`);
}

/** Puts fixture `name`, with this run's paths, at `to`. */
function fixture(name, to, work, editor) {
    const json = JSON.stringify(editor).slice(1, -1);
    const text = readFileSync(join(here, 'fixtures', name), 'utf8')
        .replaceAll('@DATA@', slashes(join(work, 'data')))
        .replaceAll('uti-e2e-editor.desktop', () => json);
    writeFileSync(to, text);
}

/** Runs `name` once; its checks go to <name>.txt. True when all passed. */
async function runScenario(name, editor, monitor) {
    const work = join(out, name);
    const result = join(out, `${name}.txt`);
    const log = join(work, 'uti.log');
    const commands = join(work, 'commands');
    rmSync(work, {recursive: true, force: true});
    for (const dir of ['data/tree/Docs/Sub', 'data/tree/Big']) mkdirSync(join(work, dir), {recursive: true});
    for (const file of readdirSync(settings)) rmSync(join(settings, file), {recursive: true, force: true});
    for (const file of ['.hidden', 'notes~', 'b.txt', 'a.pdf', 'Sub/c.txt']) writeFileSync(join(work, 'data/tree/Docs', file), '');
    for (let i = 1; i <= 205; i++) writeFileSync(join(work, `data/tree/Big/f${`${i}`.padStart(3, '0')}.txt`), '');
    for (const file of ['recently-used.xbel', 'files.xbel']) fixture(file, join(work, 'data', file), work, editor);
    // What Explorer writes for a file opened last.
    writeFileSync(join(work, 'data/draft.txt'), '');
    powershell('-Command', `$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$([Environment]::GetFolderPath('Recent'))\\uti-e2e.lnk"); $link.TargetPath = '${join(work, 'data', 'draft.txt')}'; $link.Save()`);
    const own = `${name}.launcher.json`;
    fixture(existsSync(join(here, 'fixtures', own)) ? own : 'launcher.json', join(settings, 'launcher.json'), work, editor);
    fixture('snippets.json', join(settings, 'snippets.json'), work, editor);
    writeFileSync(join(settings, 'config.json'), '{"theme": {"size": "normal"}, "language": "en"}\n');

    const env = {
        ...process.env,
        // `true` for the fixtures.
        PATH: `${process.env.PATH};${process.env.ProgramFiles}\\Git\\usr\\bin`,
        XDG_DATA_HOME: join(work, 'data'),
        UTI_DEBUG_KEYS: '1',
        UTI_DEBUG_COMMANDS: commands,
        UTI_DEBUG_SNAPSHOT: join(work, 'last.png'),
        // The runner itself must not shut down.
        UTI_DRY_POWER: '1',
        UTI_DRY_OPEN: '1',
    };
    const append = openSync(log, 'a');
    let uti = null;
    let over = false;
    /** Starts uti, again whenever it ends after restart-uti was created. */
    const keep = args => {
        uti = spawn(exe, args, {env, stdio: ['ignore', append, append]});
        writeFileSync(join(work, 'uti.pid'), `${uti.pid}`);
        uti.on('exit', () => {
            const restart = join(work, 'restart-uti');
            if (over || !existsSync(restart)) return;
            const more = readFileSync(restart, 'utf8').trim();
            rmSync(restart);
            keep(more ? more.split(' ') : []);
        });
    };
    keep(['--minimized']);

    const output = openSync(result, 'w');
    // The scenarios of e2e/ (Rust) write their checks themselves.
    const rust = existsSync(join(here, `../../e2e/tests/scenarios/${name}.rs`));
    const command = rust
        ? [process.env.E2E_TEST, '--ignored', '--exact', `${name}::${name}`, '--nocapture']
        : [process.execPath, join(here, `${name}.js`)];
    const scenario = spawn(command[0], command.slice(1), {
        env: {
            ...env,
            E2E_DESKTOP: 'windows',
            E2E_SCREEN: monitor,
            E2E_MONITOR: monitor,
            E2E_SCENARIO: name,
            E2E_WORK: slashes(work),
            E2E_CONFIG: slashes(settings),
            E2E_HISTORY: slashes(join(settings, 'clipboard.json')),
            E2E_EDITOR: editor,
            E2E_LOG: log,
            E2E_UTI: exe,
            E2E_COMMANDS: commands,
            E2E_RESULTS: result,
            E2E_SCRIPTS: here,
        },
        stdio: ['ignore', rust ? 'ignore' : output, openSync(join(work, 'stderr.log'), 'w')],
    });
    const status = await Promise.race([
        new Promise(done => {
            scenario.on('exit', code => done(code));
        }),
        sleep(SECONDS * 1000, 'timeout', {ref: false}),
    ]);
    over = true;
    for (const child of [scenario, uti]) {
        try {
            execFileSync('taskkill', ['/f', '/t', '/pid', `${child.pid}`], {stdio: 'ignore'});
        } catch {
            // Ended already.
        }
    }
    await sleep(500);
    if (status !== 0) appendFileSync(result, `FAIL ${name} did not pass (${status})\n`);
    return !/^FAIL/m.test(readFileSync(result, 'utf8'));
}

/** What helps to find out why `name` failed, for the job's log. */
function report(name) {
    const work = join(out, name);
    for (const file of ['stderr.log', 'uti.log', 'text-app.log', 'drag-source.log']) {
        if (!existsSync(join(work, file))) continue;
        const lines = readFileSync(join(work, file), 'utf8').split(/\r?\n/);
        console.log(`-- ${name}: ${file}`);
        console.log(lines.filter(l => l && !l.includes('msg=DebugState')).slice(-300).join('\n'));
    }
    for (const file of readdirSync(work).filter(f => f.startsWith('fail-'))) {
        console.log(`::group::${name}: ${file} (base64)`);
        console.log(readFileSync(join(work, file)).toString('base64'));
        console.log('::endgroup::');
    }
}

let scenarios = positionals.map(p => parse(p).name);
if (!scenarios.length) {
    scenarios = execFileSync('python', [join(here, 'summary.py'), '--scenarios', 'windows', values.shard], {encoding: 'utf8'}).trim().split(/\s+/);
}
mkdirSync(out, {recursive: true});
const monitor = powershell('-File', join(here, 'windows-input.ps1'), '-Size', '1600x900');
const editor = addEditor();
console.log(`${scenarios.join(' ')} on ${monitor}, E2E Editor is ${editor}`);
let status = 0;
for (const name of scenarios) {
    const started = Date.now();
    const result = join(out, `${name}.txt`);
    let ok = true;
    for (let i = 0; ok && i < Number(process.env.E2E_REPEAT ?? 1); i++) ok = await runScenario(name, editor, monitor);
    if (!ok) {
        status = 1;
        const first = readFileSync(result, 'utf8');
        console.log(first.replace(/^/gm, 'first try: '));
        report(name);
        renameSync(result, join(out, `first-try-${name}.log`));
        cpSync(join(out, name), join(out, `first-try-${name}`), {recursive: true});
        ok = await runScenario(name, editor, monitor);
        appendFileSync(result, (first.match(/^FAIL.*$/gm) ?? []).map(l => `${l.replace(/^FAIL/, 'retry')}\n`).join(''));
    }
    console.log(`== ${name} (${Math.round((Date.now() - started) / 1000)} s)`);
    console.log(readFileSync(result, 'utf8'));
    if (!ok)
        report(name);
}
process.exit(status);
