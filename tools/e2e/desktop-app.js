// A stand-in for Plasma's desktop in e2e checks: a full-screen layer surface on
// the background layer, of the scope KWin takes for the desktop. Needs
// gtk4-layer-shell loaded first (LD_PRELOAD).

import Gtk from 'gi://Gtk?version=4.0';
import LayerShell from 'gi://Gtk4LayerShell?version=1.0';
import System from 'system';

const app = new Gtk.Application({application_id: 'io.github.noppomario.uti.e2e.Desktop'});
app.connect('activate', () => {
    const window = new Gtk.ApplicationWindow({application: app, child: new Gtk.Label({label: 'desktop'})});
    LayerShell.init_for_window(window);
    LayerShell.set_namespace(window, 'desktop');
    LayerShell.set_layer(window, LayerShell.Layer.BACKGROUND);
    // As Plasma's does: a click on it takes the keyboard.
    LayerShell.set_keyboard_mode(window, LayerShell.KeyboardMode.ON_DEMAND);
    for (const edge of ['LEFT', 'TOP', 'RIGHT', 'BOTTOM']) LayerShell.set_anchor(window, LayerShell.Edge[edge], true);
    window.connect('map', () => print('shown'));
    window.present();
});
app.run([System.programInvocationName]);
