// The panel button of uti for GNOME, or the tray icon elsewhere, used through
// what a panel uses: the Shell's own actors, or StatusNotifierItem.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import {
    action,
    check,
    DESKTOP,
    feature,
    finish,
    Input,
    shellEval,
    sleep,
    startTextApp,
    state,
    waitFor,
    work,
} from './lib.js';

const POINTER = [300, 120];
const input = new Input();
const visible = () => state().visible;
const SNI = 'org.kde.StatusNotifierItem';
const WATCHER = 'org.kde.StatusNotifierWatcher';
const MENU = 'com.canonical.dbusmenu';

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

    _call(path, iface, method, params, type = null) {
        return Gio.DBus.session.call_sync(this.item[0], path, iface, method, params, type && new GLib.VariantType(type), 0, 2000, null);
    }

    property(name) {
        return this._call(this.item[1], 'org.freedesktop.DBus.Properties', 'Get', new GLib.Variant('(ss)', [SNI, name]), '(v)')
            .deepUnpack()[0]
            .deepUnpack();
    }

    click() {
        this._call(this.item[1], SNI, 'Activate', new GLib.Variant('(ii)', [0, 0]));
    }

    /** The menu's labels, with their ids. */
    entries() {
        const [, [, , children]] = this._call(
            this.property('Menu'),
            MENU,
            'GetLayout',
            new GLib.Variant('(iias)', [0, -1, []]),
        ).recursiveUnpack();
        return children.filter(([, props]) => props.label).map(([id, props]) => [props.label, id]);
    }

    choose(label) {
        const id = Object.fromEntries(this.entries())[label];
        this._call(
            this.property('Menu'),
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
            const button = Object.values(Main.panel.statusArea).find(b => b._utiOwnUi);
            ${js}
        })()`);
    }

    get item() {
        return this._eval('return Boolean(button?.visible);');
    }

    click() {
        this.choose('Show/Hide');
    }

    entries() {
        return this._eval('return button.menu._getMenuItems().filter(i => i.label?.text).map(i => [i.label.text]);');
    }

    choose(label) {
        this._eval(`button.menu.open();
            button.menu._getMenuItems().find(i => i.label?.text === ${JSON.stringify(label)}).activate(null);
            return true;`);
    }
}

feature('icon');
check(waitFor(() => state() !== null, 15000), 'app answers debug-state');
// In front, as something always is.
const other = startTextApp();
check(waitFor(() => other.text() === ''), 'the other app is shown');
sleep(1000);
input.moveTo(1300, 500);
input.click();
input.type('typed');
input.moveTo(...POINTER);
const tray = DESKTOP === 'gnome' ? new PanelButton() : new TrayHost();
check(Boolean(tray.item), 'the icon is in the panel');
if (DESKTOP !== 'gnome')
    check(tray.property('IconName') === 'io.github.noppomario.uti' && tray.property('Status') === 'Active', `its icon: ${tray.property('IconName')}`);

feature('toggle');
tray.click();
check(waitFor(visible), 'it shows the popup');
sleep(800);
tray.click();
check(waitFor(() => !visible()), 'and hides it');
sleep(400);

feature('menu');
const labels = tray.entries().map(([label]) => label);
const expected = DESKTOP === 'gnome' ? ['Show/Hide', 'Settings', 'Check for Updates', 'GitHub', 'Quit'] : ['Show uti', 'Settings…', 'Quit'];
check(labels.join() === expected.join(), `its menu: ${labels}`);
tray.choose(expected[0]);
check(waitFor(visible), `${expected[0]} shows the popup`);
sleep(600);
action('hide');
sleep(400);
tray.choose(expected[1]);
check(waitFor(() => state().settings?.active), 'Settings opens Settings, in front');

feature('quit');
tray.choose('Quit');
const pid = new TextDecoder().decode(GLib.file_get_contents(`${work}/uti.pid`)[1]).trim();
check(waitFor(() => !GLib.file_test(`/proc/${pid}`, GLib.FileTest.EXISTS)), 'Quit ends uti');

other.stop();
finish();
