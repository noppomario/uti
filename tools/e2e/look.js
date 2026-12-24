// Pictures of what the other scenarios do not show: every tab in each window
// size, light and dark, in both languages, with short and long texts and with
// none; and the pages of Settings. look.py compares them with the ones of main.

import {
    action,
    check,
    configDir,
    feature,
    finish,
    historyFile,
    Input,
    Keys,
    restart,
    setDark,
    setting,
    snapshot,
    state,
    waitFor,
    writeFile,
} from './lib.js';

const input = new Input();
const RELOAD = {en: 'Reload Configuration', ja: '設定を再読み込み'};
const COPIES = [
    'short',
    'A long line that does not fit into any of the window sizes, not even into the wide one, however small the text is',
    'ウィンドウのどの大きさにも収まらない、とても長い日本語の文章です。ワイドでも、文字をどれだけ小さくしても収まりません。',
    'first line\nsecond line\n\nlast line',
    '<b>not bold</b> &amp; 👩‍👩‍👧‍👦 🇯🇵',
    ...Array.from({length: 15}, (_, i) => `copy ${i + 1}`),
];
const MESSAGES = {
    en: ['No Clipboard History', 'No Apps', 'No Results'],
    ja: ['クリップボードの履歴はありません', 'アプリはありません', '見つかりません'],
};
let language = 'en';

/** Uses `theme` and the language `to`, from now on. */
function use(theme, to) {
    writeFile(`${configDir}/config.json`, JSON.stringify({theme, language: to}));
    const done = setting(RELOAD[language]);
    language = to;
    return done && waitFor(() => RELOAD[to] in state().settings.rows);
}

/** Shows the popup, on the first tab. */
function show() {
    action('hide');
    waitFor(() => !state().visible);
    input.moveTo(600, 100);
    action('show');
    return waitFor(() => state().visible && state().focused && state().tab === 'clipboard');
}

/** Pictures of the three tabs, as `name`. */
function tabs(name) {
    snapshot(`${name}-clipboard`);
    for (const tab of ['snippets', 'launcher']) {
        input.key(Keys.Right);
        if (!waitFor(() => state().tab === tab)) return false;
        snapshot(`${name}-${tab}`);
    }
    return true;
}

feature('popup');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
const copy = (text, i) => ({id: `c${i}`, text, timestamp: 1000 - i});
writeFile(historyFile, JSON.stringify({items: COPIES.map(copy), max_items: 50}));
restart('uti');
check(state().clipboard.texts.length === COPIES.length, `${state().clipboard.texts.length} copies are listed`);
action('settings');
waitFor(() => state().settings);
for (const lang of ['en', 'ja']) {
    for (const size of ['minimal', 'normal', 'wide']) {
        check(use({size}, lang), `${size}, ${lang}`);
        for (const dark of [false, true]) {
            const color = dark ? 'dark' : 'light';
            setDark(dark);
            check(waitFor(() => state().dark === dark) && show(), color);
            check(tabs(`${lang}-${size}-${color}`), 'every tab');
            input.key('2'.codePointAt(0));
            check(waitFor(() => state().levels.length === 2), 'a folder opens');
            snapshot(`${lang}-${size}-${color}-folder`);
        }
    }
}

feature('menus');
for (const lang of ['en', 'ja']) {
    setDark(false);
    check(use({size: 'normal'}, lang) && show(), lang);
    input.key(Keys.Right);
    input.key(Keys.Right);
    waitFor(() => state().tab === 'launcher');
    input.key(Keys.Menu);
    check(waitFor(() => state().menu), 'the menu of an item');
    snapshot(`${lang}-menu`);
    input.key(Keys.Escape);
    waitFor(() => !state().menu);
    input.key(Keys.F2);
    check(waitFor(() => state().editor), 'its editor');
    snapshot(`${lang}-editor`);
    input.key(Keys.Escape);
    waitFor(() => !state().editor);
}
action('hide');

feature('settings');
for (const lang of ['en', 'ja']) {
    check(use({size: 'normal'}, lang), lang);
    for (const dark of [false, true]) {
        const color = dark ? 'dark' : 'light';
        setDark(dark);
        waitFor(() => state().dark === dark);
        for (const page of ['general', 'appearance', 'snippets', 'launcher', 'about']) {
            check(setting('page', page) && state().settings.page === page, `${page}, ${color}`);
            snapshot(`${lang}-settings-${page}-${color}`, true);
        }
    }
}
setDark(false);

feature('empty');
writeFile(historyFile, '{"items": [], "max_items": 50}');
for (const file of ['snippets', 'launcher']) writeFile(`${configDir}/${file}.json`, '{"items": []}');
restart('uti');
language = 'ja';
action('settings');
waitFor(() => state().settings);
for (const lang of ['en', 'ja']) {
    const [clipboard, launcher, noMatch] = MESSAGES[lang];
    check(use({size: 'normal'}, lang) && show(), lang);
    check(state().message === clipboard, `without copies: ${state().message}`);
    check(tabs(`${lang}-empty`), 'every tab');
    check(state().message === launcher, `without items: ${state().message}`);
    input.type('nothing');
    check(waitFor(() => state().message === noMatch), `nothing found: ${state().message}`);
    snapshot(`${lang}-no-match`);
}

finish();
