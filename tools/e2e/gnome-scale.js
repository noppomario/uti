// Sets the scale (argv[0]) of GNOME's only monitor, as Settings > Displays does.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

const NAME = 'org.gnome.Mutter.DisplayConfig';
/** @returns {any} */
const call = (method, params, type) =>
    Gio.DBus.session.call_sync(NAME, '/org/gnome/Mutter/DisplayConfig', NAME, method, params, type && new GLib.VariantType(type), 0, -1, null);

const [serial, [[[connector], modes]]] = call('GetCurrentState', null, null).recursiveUnpack();
const wanted = Number(ARGV[0]);
const mode = modes.find(m => m[6]['is-current']) ?? modes[0];
const scale = mode[5].find(s => Math.abs(s - wanted) < 0.01);
if (!scale) throw new Error(`no scale ${wanted}: ${mode[5]}`);
const TEMPORARY = 1;
call(
    'ApplyMonitorsConfig',
    new GLib.Variant('(uua(iiduba(ssa{sv}))a{sv})', [serial, TEMPORARY, [[0, 0, scale, 0, true, [[connector, mode[0], {}]]]], {}]),
    null,
);
