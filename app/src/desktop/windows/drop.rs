//! Files and text dragged from other apps
//!
//! GDK passes Windows' own formats on under names of its own, but converts
//! none of them to a file list, and looks only for the last of the formats
//! that hold a type. So these are registered as further ways to read it.

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

/// GDK's name of `CF_HDROP`, the files dragged from Explorer.
const FILES: &str = "application/x.windows.CF_HDROP";

/// GDK's name of `CF_UNICODETEXT`, which browsers give for links too.
const TEXT: &str = "application/x.windows.CF_UNICODETEXT";

/// Makes drops of files and text from other apps readable.
pub fn register() {
    read_as(FILES, gdk::FileList::static_type(), |data| {
        let files: Vec<gio::File> = crate::launcher::external::hdrop_paths(data)?
            .iter()
            .map(gio::File::for_path)
            .collect();
        Some(gdk::FileList::from_array(&files).to_value())
    });
    read_as(TEXT, glib::Type::STRING, |data| {
        let units: Vec<u16> = data
            .as_chunks()
            .0
            .iter()
            .map(|&b| u16::from_le_bytes(b))
            .take_while(|&u| u != 0)
            .collect();
        Some(String::from_utf16_lossy(&units).to_value())
    });
}

/// Registers `parse`, which returns values of `type_`, for `format`.
fn read_as(
    format: &str,
    type_: glib::Type,
    parse: impl Fn(&[u8]) -> Option<glib::Value> + Copy + 'static,
) {
    gdk::content_register_deserializer(format, type_, move |reader, _: &mut Option<()>| {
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
