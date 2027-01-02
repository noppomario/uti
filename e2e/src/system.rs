//! Everything around uti: its process, other programs, the desktop and pictures

use std::fs;
use std::path::Path;
use std::process::Child;

use crate::picture::Picture;
use crate::{os, poll, read, wait_for, write, Background, Desktop, Uti, PATIENCE};

impl Uti {
    /// Ends uti and starts it again with `args`.
    pub fn restart(&self, args: &str) {
        self.restart_after(args, |_| self.action("quit", ""));
    }

    /// Starts uti again, hidden, after it was killed, as by a crash.
    pub fn kill(&self) {
        self.restart_after("--minimized", os::kill);
    }

    /// Replaces the program with the uti of the last releases (`E2E_OLD`), or
    /// with the one under test again, and starts that.
    #[cfg(unix)]
    pub fn replace(&self, old: bool) {
        let link = self.work.join("uti");
        let kept = self.work.join("uti-new");
        if old {
            fs::rename(&link, &kept).expect("the new uti is kept");
            std::os::unix::fs::symlink(crate::env("E2E_OLD"), &link)
                .expect("a link to the old uti");
        } else {
            fs::rename(&kept, &link).expect("the new uti is back");
        }
        self.restart("--minimized");
    }

    pub(crate) fn restart_after(&self, args: &str, end: impl FnOnce(&str)) {
        let pid = || read(self.work.join("uti.pid"));
        let old = pid();
        write(self.work.join("restart-uti"), &format!("{args}\n"));
        end(old.trim());
        assert!(wait_for(|| ![old.as_str(), ""].contains(&pid().as_str())), "uti ends");
        assert!(self.answers(), "uti starts again");
    }

    /// Whether uti ended as it should: not with an error, not by a crash.
    pub fn ended_well(&self) -> bool {
        wait_for(|| !read(self.work.join("uti.status")).is_empty())
            && read(self.work.join("uti.status")).trim() == "0"
    }

    /// Whether uti runs.
    pub fn running(&self) -> bool {
        os::running(read(self.work.join("uti.pid")).trim())
    }

    /// Runs uti once more with `args`, as a key binding would; its output.
    pub fn run(&self, args: &str) -> String {
        os::run_uti(args)
    }

    /// Lets uti fail to do `what`, such as "power" or saving the file of that
    /// name, until it is empty.
    pub fn fail(&self, what: &str) {
        write(self.work.join("fail"), what);
    }

    /// Copies `text` as another app does that has no window in front.
    pub fn copy_elsewhere(&self, text: &str) {
        os::copy(self.desktop, text);
    }

    /// Ends uti-daemon and starts it again.
    pub fn restart_daemon(&self) {
        os::restart_daemon(&self.work);
    }

    /// Titles of the windows that Alt+Tab offers, where the desktop tells.
    pub fn switcher(&self) -> Option<Vec<String>> {
        os::switcher(self.desktop)
    }

    /// What other programs than uti may do through its helpers.
    pub fn stranger_can(&self) -> Vec<&'static str> {
        os::stranger_can(self.desktop)
    }

    /// Makes the style of the system dark or light.
    pub fn set_dark(&self, dark: bool) {
        os::set_dark(dark);
    }

    /// What starts uti with the session, if something does.
    pub fn autostart(&self) -> Option<String> {
        os::autostart(&self.work)
    }

    /// Whether GNOME Settings is installed.
    pub fn has_gnome_settings(&self) -> bool {
        self.desktop == Desktop::Gnome || os::in_path("gnome-control-center")
    }

    /// Turns uti for GNOME on or off.
    pub fn enable_extension(&self, on: bool) {
        os::enable_extension(on);
    }

    /// Sets its setting for the icon in the panel.
    pub fn show_tray_icon(&self, on: bool) {
        os::show_tray_icon(on);
    }

    /// Saves the whole screen to `<name>.png`; where the desktop cannot, uti alone.
    pub fn screenshot(&self, name: &str) {
        if self.desktop == Desktop::Kwin {
            // Its virtual output draws nothing without a GPU.
            if self.visible() {
                self.snapshot(name);
            }
        } else if let Err(e) = os::screenshot(self.desktop, &self.work.join(format!("{name}.png")))
        {
            eprintln!("no screenshot {name}: {e}");
        }
    }

    /// Saves uti alone, the popup with what is open beside it, to
    /// `<name>.look.png` once nothing moves in it.
    pub fn snapshot(&self, name: &str) {
        self.take("snap", name);
    }

    /// The same for the Settings window.
    pub fn snapshot_settings(&self, name: &str) {
        self.take("snap-settings", name);
    }

    pub(crate) fn take(&self, key: &str, name: &str) {
        let last = self.work.join("last.png");
        assert!(wait_for(|| fs::remove_file(&last).is_ok() || !last.exists()), "{last:?}");
        self.action("debug-key", key);
        let copy = self.work.join(format!("{name}.look.png"));
        // Up to twenty pictures, until two are the same.
        if !poll(2 * PATIENCE, || last.exists() && fs::copy(&last, &copy).is_ok()) {
            panic!("no picture for {name}");
        }
    }

    /// The picture that [`Uti::snapshot`] saved as `name`.
    pub fn snapshot_picture(&self, name: &str) -> Picture {
        self.picture(&format!("{name}.look.png"))
    }

    /// The one that [`Uti::screenshot`] saved.
    pub fn screen_picture(&self, name: &str) -> Picture {
        self.picture(&format!("{name}.png"))
    }

    /// uti decodes it: nothing else here can on every desktop.
    pub(crate) fn picture(&self, file: &str) -> Picture {
        let path = self.work.join(file);
        let path = path.to_str().expect("a path in UTF-8");
        let decoded = format!("{path}.rgba");
        self.action("debug-key", &format!("decode:{path}"));
        assert!(wait_for(|| Path::new(&decoded).exists()), "{file} is not decoded");
        let picture = Picture::new(&fs::read(&decoded).expect("the decoded picture"));
        let _ = fs::remove_file(decoded);
        picture
    }

    /// Whether this desktop blurs what is behind a see-through window, by what
    /// it is and not by what uti finds.
    pub fn desktop_blurs(&self) -> bool {
        os::blurs(self.desktop)
    }

    /// Turns high contrast on or off.
    pub fn set_high_contrast(&self, on: bool) {
        os::set_high_contrast(on);
    }

    /// Bares the desktop's background until it is dropped.
    pub fn show_background(&self) -> Background {
        Background::show(self)
    }

    /// Starts the program `name` of tools/e2e, its output in `<name>.log`.
    pub(crate) fn spawn(&self, name: &str, args: &[&str]) -> Child {
        let log = fs::File::create(self.work.join(format!("{name}.log"))).expect("a log");
        let mut command = os::script(name);
        command.args(args).stdout(log.try_clone().expect("a log")).stderr(log);
        command.spawn().unwrap_or_else(|e| panic!("{name}: {e}"))
    }
}
