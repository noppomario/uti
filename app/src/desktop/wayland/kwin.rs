//! KWin: the pointer position from a short KWin script
//!
//! Wayland gives clients no global pointer position. KWin's scripting API
//! has it (`workspace.cursorPos`), so each query loads a one-shot script
//! through `org.kde.KWin /Scripting`, which reports back with `callDBus` to
//! an object on the app's own bus name, then unloads it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::{gio, glib, prelude::*};

use super::super::daemon::call;
use super::super::APP_ID;
use super::{CursorLocator, Pointer, PointerReply};

const KWIN_BUS_NAME: &str = "org.kde.KWin";
const SCRIPTING: (&str, &str, &str) = (KWIN_BUS_NAME, "/Scripting", "org.kde.kwin.Scripting");
const SCRIPT_INTERFACE: &str = "org.kde.kwin.Script";
const PLUGIN_NAME: &str = "uti-pointer";

const REPORT_PATH: &str = "/io/github/noppomario/uti/KWin";
const REPORT_INTERFACE: &str = "io.github.noppomario.uti.KWinScript1";
const REPORT_XML: &str = r#"<node>
  <interface name="io.github.noppomario.uti.KWinScript1">
    <method name="Report"><arg type="s" name="pointer" direction="in"/></method>
  </interface>
</node>"#;

/// How long a query waits for the script before giving up.
const TIMEOUT: Duration = Duration::from_millis(500);

/// The script: pointer position and whether the topmost window under it is
/// the desktop, as one string (`"x y desktop"`), so number types cannot get
/// in the way of the D-Bus signature.
fn script() -> String {
    format!(
        r#"(function () {{
    const p = workspace.cursorPos;
    let desktop = false;
    const stack = workspace.stackingOrder;
    for (let i = stack.length - 1; i >= 0; i--) {{
        const w = stack[i];
        if (w.deleted || w.minimized || w.hidden) continue;
        if (!w.onAllDesktops && w.desktops.indexOf(workspace.currentDesktop) < 0) continue;
        if (w.activities?.length && w.activities.indexOf(workspace.currentActivity) < 0) continue;
        const g = w.frameGeometry;
        if (p.x < g.x || p.y < g.y || p.x >= g.x + g.width || p.y >= g.y + g.height) continue;
        desktop = w.desktopWindow;
        break;
    }}
    callDBus("{APP_ID}", "{REPORT_PATH}", "{REPORT_INTERFACE}", "Report",
        p.x + " " + p.y + " " + desktop);
}})();
"#
    )
}

/// Reads the script's `"x y desktop"` report.
fn parse_report(text: &str) -> Option<Pointer> {
    let mut parts = text.split_whitespace();
    // KWin may hand over whole numbers as floats ("10.0").
    let mut coordinate = || parts.next()?.parse::<f64>().ok().map(|v| v.round() as i32);
    let (x, y) = (coordinate()?, coordinate()?);
    let on_desktop = parts.next()? == "true";
    Some(Pointer { x, y, on_desktop })
}

/// The waiting query and its number.
type Pending = Rc<RefCell<Option<(u64, PointerReply)>>>;

/// Answers the waiting query, if any, or only query `query` if given.
fn answer(pending: &Pending, query: Option<u64>, pointer: Option<Pointer>) {
    let waiting = {
        let mut slot = pending.borrow_mut();
        match (&*slot, query) {
            (Some((n, _)), Some(q)) if *n != q => None,
            _ => slot.take(),
        }
    };
    if let Some((_, reply)) = waiting {
        reply(pointer);
    }
}

/// Pointer queries through KWin scripts.
pub struct KWin {
    conn: gio::DBusConnection,
    script: std::path::PathBuf,
    pending: Pending,
    queries: Rc<std::cell::Cell<u64>>,
    _registration: Option<gio::RegistrationId>,
}

impl KWin {
    /// Writes the script to the runtime folder and serves the report object
    /// on `conn`; `None` if either fails.
    pub fn connect(conn: &gio::DBusConnection) -> Option<Self> {
        let dir = glib::user_runtime_dir().join("uti");
        let script = dir.join("kwin-pointer.js");
        if let Err(e) =
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&script, self::script()))
        {
            eprintln!("KWin script not written: {e}");
            return None;
        }
        let info = gio::DBusNodeInfo::for_xml(REPORT_XML)
            .ok()?
            .lookup_interface(REPORT_INTERFACE)?;
        let pending: Pending = Rc::default();
        let p = pending.clone();
        let registration = conn
            .register_object(REPORT_PATH, &info)
            .method_call(move |_, _, _, _, _, params, invocation| {
                if let Some((text,)) = params.get::<(String,)>() {
                    answer(&p, None, parse_report(&text));
                }
                invocation.return_value(None);
            })
            .build();
        let registration = match registration {
            Ok(id) => id,
            Err(e) => {
                eprintln!("KWin report object failed: {e}");
                return None;
            },
        };
        Some(Self {
            conn: conn.clone(),
            script,
            pending,
            queries: Rc::default(),
            _registration: Some(registration),
        })
    }
}

/// Loads and runs the script; the report arrives through the object.
async fn run_script(conn: &gio::DBusConnection, path: &str) -> Result<(), glib::Error> {
    // A script left over from a timed-out query blocks loading another one
    // under the same name.
    let _ = call(conn, SCRIPTING, "unloadScript", (PLUGIN_NAME,).to_variant()).await;
    let reply = call(conn, SCRIPTING, "loadScript", (path, PLUGIN_NAME).to_variant()).await?;
    let id = reply.get::<(i32,)>().map_or(-1, |(id,)| id);
    if id < 0 {
        return Err(glib::Error::new(gio::IOErrorEnum::Failed, "loadScript returned -1"));
    }
    let object = format!("/Scripting/Script{id}");
    call(conn, (KWIN_BUS_NAME, &object, SCRIPT_INTERFACE), "run", ().to_variant()).await?;
    Ok(())
}

impl CursorLocator for KWin {
    fn locate(&self, reply: PointerReply) {
        // A newer query replaces an unanswered one.
        answer(&self.pending, None, None);
        let query = self.queries.get() + 1;
        self.queries.set(query);
        *self.pending.borrow_mut() = Some((query, reply));
        let (conn, pending) = (self.conn.clone(), self.pending.clone());
        let queries = self.queries.clone();
        let path = self.script.to_string_lossy().into_owned();
        glib::spawn_future_local(async move {
            if let Err(e) = run_script(&conn, &path).await {
                eprintln!("KWin pointer script failed: {e}");
                answer(&pending, Some(query), None);
                return;
            }
            glib::timeout_future(TIMEOUT).await;
            answer(&pending, Some(query), None);
            // A newer query has loaded its own script under the same name.
            if queries.get() == query {
                let _ = call(&conn, SCRIPTING, "unloadScript", (PLUGIN_NAME,).to_variant()).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_position_and_desktop_flag() {
        let p = parse_report("100 -20 true").unwrap();
        assert_eq!((p.x, p.y, p.on_desktop), (100, -20, true));
    }

    #[test]
    fn rounds_float_coordinates() {
        let p = parse_report("10.0 20.6 false").unwrap();
        assert_eq!((p.x, p.y, p.on_desktop), (10, 21, false));
    }

    #[test]
    fn rejects_incomplete_reports() {
        assert!(parse_report("10 20").is_none());
        assert!(parse_report("x 20 true").is_none());
        assert!(parse_report("").is_none());
    }

    #[test]
    fn script_reports_to_the_app() {
        let s = script();
        assert!(
            s.contains(r#"callDBus("io.github.noppomario.uti", "/io/github/noppomario/uti/KWin""#)
        );
        assert!(s.contains("workspace.cursorPos"));
    }
}
