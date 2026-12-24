// Keysyms the scenarios press, and where they are on a US keyboard.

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

/** evdev codes of the Ctrl keys, for `Triggers` (lib.js). */
export const Ctrl = {Left: 29, Right: 97};

/** evdev codes of the keysyms scenarios use (US layout). */
const EVDEV = {
    0xff52: 103, 0xff54: 108, 0xff51: 105, 0xff53: 106, 0xff0d: 28, 0xff1b: 1, 0xff09: 15,
    0xff08: 14, 0xffff: 111, 0xffbf: 60, 0xff67: 127, 0xffe3: 29, 0x20: 57,
};
for (const [first, row] of [[2, '1234567890'], [16, 'qwertyuiop'], [30, 'asdfghjkl'], [44, 'zxcvbnm']])
    [...row].forEach((ch, i) => { EVDEV[ch.codePointAt(0)] = first + i; });
[[12, '-='], [26, '[]'], [39, ";'`"], [43, '\\'], [51, ',./']].forEach(([first, row]) => {
    [...row].forEach((ch, i) => { EVDEV[ch.codePointAt(0)] = first + i; });
});
/** Characters typed with Shift: the key each is on. */
const SHIFTED = Object.fromEntries([
    ...[...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'].map(ch => [ch, ch.toLowerCase()]),
    ...[...'!@#$%^&*()_+{}:"~|<>?'].map((ch, i) => [ch, "1234567890-=[];'`\\,./"[i]]),
]);
const SHIFT = 42;

/** The evdev codes to press together for `keysyms`. */
export function evdevCodes(keysyms) {
    return keysyms.flatMap(k => {
        const plain = k < 0x7f && SHIFTED[String.fromCodePoint(k)];
        const code = EVDEV[plain ? plain.codePointAt(0) : k];
        if (!code) throw new Error(`no key for keysym ${k}`);
        return plain ? [SHIFT, code] : [code];
    });
}
