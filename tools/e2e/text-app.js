// Another app to copy from and paste into in e2e checks: a maximized window
// with one text area that has the focus. Writes {text: the area's, active: it
// has the keyboard} to argv[0] on every change, and does what JSON in `<argv[0]>.do` asks: {text}: put it in
// the area; {secret}: copy it like a password manager; {clear: true}: take
// back what it copied; {fullscreen: bool}; {stripes: true}: black and white
// stripes in place of the area's background.

import Gdk from 'gi://Gdk?version=4.0';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk?version=4.0';
import System from 'system';

const [out] = ARGV;
const encode = text => new GLib.Bytes(new TextEncoder().encode(text));
const app = new Gtk.Application({application_id: 'io.github.noppomario.uti.e2e.TextApp'});
app.connect('activate', () => {
    const area = new Gtk.TextView({top_margin: 700, left_margin: 40});
    const window = new Gtk.ApplicationWindow({application: app, title: 'text app', child: area});
    const save = () => GLib.file_set_contents(out, JSON.stringify({text: area.buffer.text, active: window.is_active}));
    area.buffer.connect('changed', save);
    window.connect('notify::is-active', save);
    window.maximize();
    window.present();
    area.grab_focus();
    save();

    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 50, () => {
        const path = `${out}.do`;
        if (!GLib.file_test(path, GLib.FileTest.EXISTS)) return GLib.SOURCE_CONTINUE;
        const {text, secret, clear, fullscreen, stripes, show} = JSON.parse(new TextDecoder().decode(GLib.file_get_contents(path)[1]));
        if (text !== undefined) area.buffer.text = text;
        if (secret !== undefined)
            window.get_clipboard().set_content(
                Gdk.ContentProvider.new_union([
                    Gdk.ContentProvider.new_for_bytes('text/plain;charset=utf-8', encode(secret)),
                    Gdk.ContentProvider.new_for_bytes('x-kde-passwordManagerHint', encode('secret')),
                ]),
            );
        if (clear) window.get_clipboard().set_content(null);
        if (fullscreen !== undefined) fullscreen ? window.fullscreen() : window.unfullscreen();
        if (stripes) {
            const css = new Gtk.CssProvider();
            css.load_from_string('textview, textview text { background: repeating-linear-gradient(0deg, black 0 10px, white 10px 20px); }');
            Gtk.StyleContext.add_provider_for_display(window.get_display(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        if (show) {
            const css = new Gtk.CssProvider();
            css.load_from_string('textview, textview text { background: linear-gradient(115deg, #1a5fb4 0 22%, #62a0ea 22% 34%, #f6d32d 34% 44%, #ff7800 44% 54%, #c01c28 54% 64%, #813d9c 64% 76%, #33d17a 76% 88%, #f6f5f4 88%); }');
            Gtk.StyleContext.add_provider_for_display(window.get_display(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        }
        GLib.unlink(path);
        return GLib.SOURCE_CONTINUE;
    });
});
app.run([System.programInvocationName]);
