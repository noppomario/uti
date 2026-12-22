// Another app to copy from and paste into in e2e checks: a maximized window
// with one text field that has the focus. Writes the field's text to argv[0]
// on every change.

import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk?version=4.0';
import System from 'system';

const [out] = ARGV;
const app = new Gtk.Application({application_id: 'io.github.noppomario.uti.e2e.TextApp'});
app.connect('activate', () => {
    const entry = new Gtk.Entry({valign: Gtk.Align.END, margin_start: 40, margin_end: 40, margin_bottom: 40});
    const save = () => GLib.file_set_contents(out, JSON.stringify(entry.text));
    entry.connect('changed', save);
    const window = new Gtk.ApplicationWindow({application: app, title: 'text app', child: entry});
    window.maximize();
    window.present();
    entry.grab_focus();
    save();
});
app.run([System.programInvocationName]);
