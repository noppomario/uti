/**
 * uti for GNOME
 *
 * Shell-side services for the uti app (GNOME 50):
 * 1. `io.github.noppomario.uti.Shell1` D-Bus service: window positioning,
 *    always-on-top, clipboard change signal,
 *    whether the pointer is over the desktop, blocking left presses on the
 *    background (for the app's left-held + right click trigger).
 *    Only the current owner of the app bus name may call it.
 * 2. Panel menu button that invokes the app's GActions through
 *    `org.freedesktop.Application.ActivateAction`.
 */

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import St from 'gi://St';
import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

const APP_ID = 'io.github.noppomario.uti';
const APP_OBJECT_PATH = '/io/github/noppomario/uti';
const APP_WM_CLASS = 'uti';
const MAIN_WINDOW_TITLE = 'uti';

const SHELL_BUS_NAME = 'io.github.noppomario.uti.Shell';
const SHELL_OBJECT_PATH = '/io/github/noppomario/uti/Shell';

const GITHUB_URL = 'https://github.com/noppomario/uti';
const PASSWORD_HINT_MIME = 'x-kde-passwordManagerHint';
/** Longer texts are not announced: the app would not keep them. */
const MAX_TEXT_LENGTH = 4 * 1024 * 1024;

/**
 * How long a PositionAtPointer request waits for the main window's first
 * frame. That can take seconds on a busy machine, e.g. right after login;
 * without the request the popup opens elsewhere, without the keyboard.
 */
const PENDING_POSITION_TIMEOUT_MS = 30000;
const SHELL_IFACE_XML = `
<node>
  <interface name="io.github.noppomario.uti.Shell1">
    <method name="PositionAtPointer">
      <arg type="b" name="activate" direction="in"/>
    </method>
    <method name="SetAbove">
      <arg type="b" name="above" direction="in"/>
    </method>
    <method name="SetBlockBackgroundPress">
      <arg type="b" name="block" direction="in"/>
    </method>
    <method name="PointerOnDesktop">
      <arg type="b" name="on_desktop" direction="out"/>
    </method>
    <signal name="ClipboardChanged">
      <arg type="s" name="text"/>
    </signal>
    <signal name="ShellPressed"/>
  </interface>
</node>`;

/**
 * Whether `win` belongs to the uti app (any of its windows).
 *
 * @param {Meta.Window} win
 * @returns {boolean}
 */
function isUtiWindow(win) {
    return (
        win.get_gtk_application_id() === APP_ID ||
        win.get_wm_class()?.toLowerCase() === APP_WM_CLASS
    );
}

/**
 * Whether `win` is the uti main (popup) window.
 *
 * The settings window is titled `uti - Settings` and must not match.
 * Title and app id are only valid from the actor's `first-frame` on.
 *
 * @param {Meta.Window} win
 * @returns {boolean}
 */
function isMainWindow(win) {
    return isUtiWindow(win) && win.get_title() === MAIN_WINDOW_TITLE;
}

/**
 * @returns {Meta.Window | null} The uti main window, if mapped
 */
function findMainWindow() {
    for (const actor of global.get_window_actors()) {
        // A closed window stays in the list while it fades out.
        const win = actor.is_destroyed() ? null : actor.get_meta_window();
        if (win && isMainWindow(win)) return win;
    }
    return null;
}

/** The panel button and its menu. */
const ownUi = new WeakSet();

/**
 * Whether `actor` is part of uti for GNOME's own panel button or its menu.
 *
 * @param {Clutter.Actor | null} actor
 * @returns {boolean}
 */
function isOwnUi(actor) {
    for (let a = actor; a; a = a.get_parent()) if (ownUi.has(a)) return true;
    return false;
}

/** Popups of the Shell that belong to typing: IBus candidates, accents. */
const TYPING_POPUPS = ['candidate-popup-boxpointer', 'keyboard-subkeys-boxpointer'];

/**
 * Whether `actor` is something to type with: the on-screen keyboard or a
 * popup of an input method.
 *
 * @param {Clutter.Actor | null} actor
 * @returns {boolean}
 */
function isForTyping(actor) {
    if (!actor) return false;
    if (Main.layoutManager.keyboardBox.contains(actor)) return true;
    for (let a = actor; a; a = a.get_parent())
        if (a instanceof St.Widget && TYPING_POPUPS.some(name => a.has_style_class_name(name)))
            return true;
    return false;
}

/**
 * Whether `actor` is (part of) a client window, including its popups.
 *
 * @param {Clutter.Actor | null} actor
 * @returns {boolean}
 */
function isClientWindow(actor) {
    for (let a = actor; a; a = a.get_parent()) if (a instanceof Meta.WindowActor) return true;
    return false;
}

/**
 * Whether `actor` is (part of) the desktop background.
 *
 * @param {Clutter.Actor | null} actor
 * @returns {boolean}
 */
function isBackground(actor) {
    for (let a = actor; a; a = a.get_parent()) if (a instanceof Meta.BackgroundActor) return true;
    return false;
}

/**
 * Whether the pointer is over the desktop: the background, or a window of
 * type DESKTOP. False in the overview, where the background is not clickable.
 *
 * @returns {boolean}
 */
function isPointerOnDesktop() {
    if (Main.overview.visible) return false;
    const [x, y] = global.get_pointer();
    const actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
    let a = actor;
    for (; a; a = a.get_parent()) {
        if (isBackground(a)) return true;
        if (a instanceof Meta.WindowActor)
            return a.get_meta_window()?.get_window_type() === Meta.WindowType.DESKTOP;
    }
    return false;
}

/**
 * Move `window` next to (x, y), flipping to the other side of the pointer
 * when it does not fit in the work area.
 *
 * @param {Meta.Window} window
 * @param {number} x - Pointer x
 * @param {number} y - Pointer y
 */
function moveWindowToCursor(window, x, y) {
    const rect = window.get_frame_rect();
    // The monitor of the pointer: Mutter may have put the window on another.
    const workArea = Main.layoutManager.getWorkAreaForMonitor(global.display.get_current_monitor());

    const spaceRight = workArea.x + workArea.width - x;
    const spaceLeft = x - workArea.x;
    const spaceBottom = workArea.y + workArea.height - y;
    const spaceTop = y - workArea.y;

    // The pointer may be outside the work area, on the panel or a dock.
    const maxX = Math.max(workArea.x, workArea.x + workArea.width - rect.width);
    const maxY = Math.max(workArea.y, workArea.y + workArea.height - rect.height);

    let newX;
    if (rect.width <= spaceRight) {
        newX = x;
    } else if (rect.width <= spaceLeft) {
        newX = x - rect.width;
    } else {
        newX = maxX;
    }

    let newY;
    if (rect.height <= spaceBottom) {
        newY = y;
    } else if (rect.height <= spaceTop) {
        newY = y - rect.height;
    } else {
        newY = maxY;
    }

    window.move_frame(true, Math.clamp(newX, workArea.x, maxX), Math.clamp(newY, workArea.y, maxY));
}

/**
 * Invoke one of the app's GActions asynchronously. Starts the app if it does
 * not run, unless it is to quit.
 *
 * @param {string} action - Action name (toggle, show, hide, settings, check-updates, quit)
 */
function activateAppAction(action) {
    Gio.DBus.session.call(
        APP_ID,
        APP_OBJECT_PATH,
        'org.freedesktop.Application',
        'ActivateAction',
        new GLib.Variant('(sava{sv})', [action, [], {}]),
        null,
        Gio.DBusCallFlags.NONE,
        -1,
        null,
        (_conn, res) => {
            try {
                Gio.DBus.session.call_finish(res);
            } catch (e) {
                const absent = e.matches?.(Gio.DBusError, Gio.DBusError.SERVICE_UNKNOWN);
                if (!absent) console.warn(`[uti] ActivateAction(${action}) failed: ${e.message}`);
                else if (action !== 'quit') startApp(action);
            }
        }
    );
}

/**
 * Start the app: with its settings for `settings`, else with its popup.
 *
 * @param {string} action
 */
function startApp(action) {
    const command = Gio.DesktopAppInfo.new(`${APP_ID}.desktop`)?.get_commandline();
    try {
        if (!command) throw new Error(`${APP_ID}.desktop not found`);
        Gio.AppInfo.create_from_commandline(
            action === 'settings' ? `${command} --settings` : command,
            'uti',
            Gio.AppInfoCreateFlags.NONE
        ).launch([], global.create_app_launch_context(0, -1));
    } catch (e) {
        console.warn(`[uti] Failed to start the app: ${e.message}`);
    }
}

/**
 * Implementation of `io.github.noppomario.uti.Shell1`.
 */
class ShellService {
    constructor() {
        this._impl = null;
        this._ownerId = 0;
        this._pending = null;
        this._pendingTimeoutId = 0;
        this._watchedActors = new Set();
        this._clipboardText = null;
        this._clipboardSecret = false;
        this._clipboardChange = 0;
        this._above = false;
        this._pressFilterId = 0;
        this._blockBackgroundPress = false;
        this._appWatchId = 0;
    }

    enable() {
        this._impl = Gio.DBusExportedObject.wrapJSObject(SHELL_IFACE_XML, this);
        this._impl.export(Gio.DBus.session, SHELL_OBJECT_PATH);
        this._ownerId = Gio.bus_own_name(
            Gio.BusType.SESSION,
            SHELL_BUS_NAME,
            Gio.BusNameOwnerFlags.NONE,
            null,
            null,
            () => console.warn(`[uti] Lost D-Bus name ${SHELL_BUS_NAME}`)
        );

        // Turned on again while the popup is shown, after the lock screen.
        findMainWindow()?.hide_from_window_list();
        global.display.connectObject(
            'window-created',
            (_display, win) => this._watchFirstFrame(win),
            this
        );
        const clipboard = global.display.get_selection();
        // What is there already is no new copy, also when its owner goes away.
        this._readClipboard(clipboard, text => {
            this._clipboardText = text;
        });
        this._clipboardSecret = clipboard
            .get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD)
            .includes(PASSWORD_HINT_MIME);
        clipboard.connectObject(
            'owner-changed',
            (selection, type, source) => this._onSelectionOwnerChanged(selection, type, source),
            this
        );

        // Presses handled by the Shell itself (desktop background, panel).
        // Presses on app windows usually never reach this filter, but those on
        // a popup menu of an app (e.g. uti's row menu) do while its grab is on.
        this._pressFilterId = Clutter.Event.add_filter(global.stage, (event, actor) => {
            const touch = event.type() === Clutter.EventType.TOUCH_BEGIN;
            if (!touch && event.type() !== Clutter.EventType.BUTTON_PRESS)
                return Clutter.EVENT_PROPAGATE;
            if (
                !isForTyping(actor) &&
                !isOwnUi(actor) &&
                !isClientWindow(actor) &&
                findMainWindow()
            )
                this._impl?.emit_signal('ShellPressed', new GLib.Variant('()', []));
            // Holding left on the background opens GNOME's long-press menu,
            // which steals focus from a left-held + right click.
            if (
                !touch &&
                this._blockBackgroundPress &&
                event.get_button() === Clutter.BUTTON_PRIMARY &&
                !Main.overview.visible &&
                isBackground(actor)
            )
                return Clutter.EVENT_STOP;
            return Clutter.EVENT_PROPAGATE;
        });
        // The app turns these on; they must not outlive the app.
        this._appWatchId = Gio.bus_watch_name(
            Gio.BusType.SESSION,
            APP_ID,
            Gio.BusNameWatcherFlags.NONE,
            null,
            () => {
                this._blockBackgroundPress = false;
                this._above = false;
            }
        );
    }

    disable() {
        if (this._pressFilterId) Clutter.Event.remove_filter(this._pressFilterId);
        this._pressFilterId = 0;
        if (this._appWatchId) Gio.bus_unwatch_name(this._appWatchId);
        this._appWatchId = 0;
        this._blockBackgroundPress = false;
        // Nothing of uti for GNOME may stay behind.
        const win = findMainWindow();
        if (win) {
            if (this._above) win.unmake_above();
            win.show_in_window_list();
        }
        global.display.disconnectObject(this);
        global.display.get_selection().disconnectObject(this);
        for (const actor of this._watchedActors) actor.disconnectObject(this);
        this._watchedActors.clear();

        this._clearPending();
        if (this._ownerId) {
            Gio.bus_unown_name(this._ownerId);
            this._ownerId = 0;
        }
        this._impl?.unexport();
        this._impl = null;
        this._clipboardText = null;
        this._above = false;
    }

    // --- D-Bus methods ---

    PositionAtPointerAsync([activate], invocation) {
        this._checkCaller(invocation, () => {
            const win = findMainWindow();
            const rect = win?.get_frame_rect();
            if (win && rect && rect.width > 0 && rect.height > 0) {
                this._placeMainWindow(win, activate);
            } else {
                // The frame rect is 0x0 until the first frame; move then.
                this._setPending(activate);
                if (win) this._watchFirstFrame(win);
            }
            invocation.return_value(null);
        });
    }

    SetAboveAsync([above], invocation) {
        this._checkCaller(invocation, () => {
            this._above = above;
            const win = findMainWindow();
            if (win) {
                if (above) win.make_above();
                else win.unmake_above();
            }
            invocation.return_value(null);
        });
    }

    SetBlockBackgroundPressAsync([block], invocation) {
        this._checkCaller(invocation, () => {
            this._blockBackgroundPress = block;
            invocation.return_value(null);
        });
    }

    PointerOnDesktopAsync(_params, invocation) {
        this._checkCaller(invocation, () => {
            invocation.return_value(new GLib.Variant('(b)', [isPointerOnDesktop()]));
        });
    }

    // --- Caller check ---

    /**
     * Run `onAllowed` only if the caller owns the app bus name; otherwise
     * reply with AccessDenied.
     */
    _checkCaller(invocation, onAllowed) {
        const sender = invocation.get_sender();
        Gio.DBus.session.call(
            'org.freedesktop.DBus',
            '/org/freedesktop/DBus',
            'org.freedesktop.DBus',
            'GetNameOwner',
            new GLib.Variant('(s)', [APP_ID]),
            new GLib.VariantType('(s)'),
            Gio.DBusCallFlags.NONE,
            -1,
            null,
            (_conn, res) => {
                let owner = null;
                try {
                    [owner] = Gio.DBus.session.call_finish(res).deepUnpack();
                } catch {
                    // App not running: nobody is allowed.
                }
                if (!this._impl) return;
                if (owner === null || owner !== sender) {
                    invocation.return_dbus_error(
                        'org.freedesktop.DBus.Error.AccessDenied',
                        `Caller ${sender} does not own ${APP_ID}`
                    );
                    return;
                }
                onAllowed();
            }
        );
    }

    // --- Positioning ---

    _setPending(activate) {
        this._clearPending();
        this._pending = { activate };
        this._pendingTimeoutId = GLib.timeout_add(
            GLib.PRIORITY_DEFAULT,
            PENDING_POSITION_TIMEOUT_MS,
            () => {
                this._pendingTimeoutId = 0;
                this._pending = null;
                return GLib.SOURCE_REMOVE;
            }
        );
    }

    _clearPending() {
        if (this._pendingTimeoutId) {
            GLib.source_remove(this._pendingTimeoutId);
            this._pendingTimeoutId = 0;
        }
        this._pending = null;
    }

    /**
     * Decide on the actor's first frame, when title and app id are set and
     * the frame rect has its real size.
     */
    _watchFirstFrame(win) {
        const actor = win.get_compositor_private();
        if (!actor || this._watchedActors.has(actor)) return;

        const forget = () => {
            actor.disconnectObject(this);
            this._watchedActors.delete(actor);
        };
        this._watchedActors.add(actor);
        actor.connectObject(
            'first-frame',
            () => {
                forget();
                this._onFirstFrame(win);
            },
            'destroy',
            forget,
            this
        );
    }

    _onFirstFrame(win) {
        if (!isMainWindow(win)) return;
        // Asked for before the window was there.
        if (this._above) win.make_above();
        if (this._pending) {
            const { activate } = this._pending;
            this._clearPending();
            this._placeMainWindow(win, activate);
        } else {
            win.hide_from_window_list();
        }
    }

    _placeMainWindow(win, activate) {
        const [x, y] = global.get_pointer();
        moveWindowToCursor(win, x, y);
        win.hide_from_window_list();
        if (activate) win.activate(global.get_current_time());
    }

    // --- Clipboard ---

    /**
     * Announces a new copy. When its owner goes away, Mutter offers the text
     * again from memory, without the other types: neither a new copy nor, for
     * a password, still marked as one. The first may not have been read yet.
     */
    _onSelectionOwnerChanged(selection, type, source) {
        if (type !== Meta.SelectionType.SELECTION_CLIPBOARD) return;
        const mimes = selection.get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD);
        const fromMemory = !source || source instanceof Meta.SelectionSourceMemory;
        this._clipboardSecret =
            mimes.includes(PASSWORD_HINT_MIME) || (fromMemory && this._clipboardSecret);
        const secret = this._clipboardSecret;
        this._readClipboard(selection, text => {
            const again = fromMemory && text === this._clipboardText;
            this._clipboardText = text;
            if (!secret && !again && text.length <= MAX_TEXT_LENGTH)
                this._impl.emit_signal('ClipboardChanged', new GLib.Variant('(s)', [text]));
        });
    }

    /**
     * Read the clipboard's text, if it has one.
     *
     * @param {Meta.Selection} selection
     * @param {(text: string) => void} onText - Not called once disabled or
     *     after another change
     */
    _readClipboard(selection, onText) {
        const change = ++this._clipboardChange;
        if (selection.get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD).length === 0) return;
        St.Clipboard.get_default().get_text(St.ClipboardType.CLIPBOARD, (_clipboard, text) => {
            if (this._impl && text && change === this._clipboardChange) onText(text);
        });
    }
}

/**
 * Panel button: opens the menu (Show/Hide, Settings, ...).
 */
const UtiIndicator = GObject.registerClass(
    class UtiIndicator extends PanelMenu.Button {
        _init() {
            super._init(0.0, 'uti', false);
            // Clicks on our own UI must not count as clicks outside uti.
            ownUi.add(this);
            ownUi.add(this.menu.actor);

            this.add_child(
                new St.Icon({
                    icon_name: 'edit-paste-symbolic',
                    style_class: 'system-status-icon',
                })
            );

            this._addAction('Show/Hide', () => activateAppAction('toggle'));
            this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
            this._addAction('Settings', () => activateAppAction('settings'));
            this._addAction('Check for Updates', () => activateAppAction('check-updates'));
            this._addAction('GitHub', () => this._openGitHub());
            this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
            this._addAction('Quit', () => activateAppAction('quit'));
        }

        _addAction(label, callback) {
            const item = new PopupMenu.PopupMenuItem(label);
            item.connect('activate', callback);
            this.menu.addMenuItem(item);
        }

        _openGitHub() {
            try {
                Gio.AppInfo.launch_default_for_uri(
                    GITHUB_URL,
                    global.create_app_launch_context(0, -1)
                );
            } catch (e) {
                console.warn(`[uti] Failed to open ${GITHUB_URL}: ${e.message}`);
            }
        }
    }
);

export default class UtiExtension extends Extension {
    enable() {
        this._service = new ShellService();
        this._service.enable();

        this._settings = this.getSettings();
        this._settings.connectObject(
            'changed::enable-tray-icon',
            () => this._syncIndicator(),
            this
        );
        this._syncIndicator();
    }

    disable() {
        this._settings?.disconnectObject(this);
        this._settings = null;
        this._indicator?.destroy();
        this._indicator = null;
        this._service?.disable();
        this._service = null;
    }

    _syncIndicator() {
        const enabled = this._settings?.get_boolean('enable-tray-icon');
        if (enabled && !this._indicator) {
            this._indicator = new UtiIndicator();
            Main.panel.addToStatusArea(this.uuid, this._indicator);
        } else if (!enabled && this._indicator) {
            this._indicator.destroy();
            this._indicator = null;
        }
    }
}
