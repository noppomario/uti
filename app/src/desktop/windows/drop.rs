//! Files and text dragged from other apps
//!
//! GDK passes Windows' own formats on under names of its own, but converts
//! none of them to a file, and looks only for the last of the formats that
//! hold a type. So one format per type is registered here. `CF_HDROP`, the
//! usual one for files, is not among them: GDK aborts when asked for it.

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{SHGetNameFromIDList, SIGDN_FILESYSPATH};

/// GDK's name of `CFSTR_SHELLIDLIST`: all that is dragged from Explorer.
const ITEMS: &str = "application/x.windows.Shell IDList Array";

/// GDK's name of `CFSTR_FILENAMEW`: one file, from apps without the above.
const FILE: &str = "application/x.windows.FileNameW";

/// GDK's name of `CF_UNICODETEXT`, which browsers give for links too.
const TEXT: &str = "application/x.windows.CF_UNICODETEXT";

/// Makes drops of files and text from other apps readable.
pub fn register() {
    read_as(ITEMS, gdk::FileList::static_type(), |data| {
        let files: Vec<gio::File> = crate::launcher::external::id_lists(data)?
            .iter()
            .filter_map(|item| path(item))
            .map(gio::File::for_path)
            .collect();
        Some(gdk::FileList::from_array(&files).to_value())
    });
    read_as(FILE, gio::File::static_type(), |data| {
        Some(gio::File::for_path(text(data)).to_value())
    });
    read_as(TEXT, glib::Type::STRING, |data| Some(text(data).to_value()));
}

/// The file an ID list from the desktop names; `None` for the likes of
/// "This PC".
fn path(id_list: &[u8]) -> Option<String> {
    // SAFETY: a whole ID list; the shell allocates the string, which is
    // freed after copying.
    unsafe {
        let name = SHGetNameFromIDList(id_list.as_ptr().cast(), SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

/// UTF-16 text up to its NUL.
fn text(data: &[u8]) -> String {
    let units: Vec<u16> = data
        .as_chunks()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Registers `parse`, which returns values of `type_`, for `format`.
fn read_as(
    format: &str,
    type_: glib::Type,
    parse: impl Fn(&[u8]) -> Option<glib::Value> + Copy + 'static,
) {
    gdk::content_register_deserializer(format, type_, move |reader, _: &mut Option<()>| {
        // GDK drops a reference of its own once this has returned a value or
        // an error, but gdk4-rs takes that one over and drops it too.
        std::mem::forget(reader.clone());
        let reader = reader.clone();
        glib::spawn_future_local(async move {
            match read_all(&reader.input_stream()).await {
                Ok(data) => match parse(&data) {
                    Some(value) => {
                        reader.set_value(value);
                        reader.return_success();
                    },
                    None => reader.return_error(glib::Error::new(
                        gio::IOErrorEnum::InvalidData,
                        "Unknown drop format",
                    )),
                },
                Err(e) => reader.return_error(e),
            }
        });
    });
}

/// Everything `stream` holds.
async fn read_all(stream: &gio::InputStream) -> Result<Vec<u8>, glib::Error> {
    let mut all = Vec::new();
    loop {
        let chunk = stream.read_bytes_future(64 * 1024, glib::Priority::DEFAULT).await?;
        if chunk.is_empty() {
            return Ok(all);
        }
        all.extend_from_slice(&chunk);
    }
}
