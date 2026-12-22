//! The Start menu's apps: the shell's Apps folder, desktop and packaged apps
//!
//! GIO's Windows app list holds the registry's file handlers, not what the
//! Start menu shows. Each app becomes a `gio::AppInfo` whose command line
//! names its Apps folder item; it is started through the shell, and its icon
//! comes from the shell when first asked for.

use std::cell::RefCell;
use std::collections::HashMap;

use gtk::{gdk, gio, glib, prelude::*};
use windows::core::{w, HSTRING, PWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItemImageFactory,
    SHGetKnownFolderItem, ShellExecuteW, KF_FLAG_DEFAULT, SIGDN, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Icon size asked of the shell, in pixels (sharp at 200 %).
const ICON_SIZE: i32 = 64;

/// What the shell said of an app, by its `gio::AppInfo` command line.
struct Entry {
    /// Parsing name: an AppUserModelID or a known-folder path.
    id: String,
    item: IShellItem,
    /// Fetched on first use; `None` inside when the shell has none.
    icon: Option<Option<gio::Icon>>,
}

thread_local! {
    static ENTRIES: RefCell<HashMap<String, Entry>> = RefCell::new(HashMap::new());
}

/// The Start menu's apps, sorted by name.
pub fn load() -> Vec<gio::AppInfo> {
    let items = match apps_folder() {
        Ok(items) => items,
        Err(e) => {
            eprintln!("Failed to read the Start menu's apps: {e}");
            return Vec::new();
        },
    };
    let mut apps = Vec::new();
    ENTRIES.with_borrow_mut(|entries| {
        entries.clear();
        for (name, id, item) in items {
            if !super::is_app(&name, &id) {
                continue;
            }
            let commandline = commandline(&id);
            let Ok(app) = gio::AppInfo::create_from_commandline(
                &commandline,
                Some(&name),
                gio::AppInfoCreateFlags::NONE,
            ) else {
                continue;
            };
            entries.insert(
                commandline,
                Entry {
                    id,
                    item,
                    icon: None,
                },
            );
            apps.push(app);
        }
    });
    apps.sort_by_key(|a| a.name().to_lowercase());
    apps
}

/// Command line that names Apps folder item `id`; the key of [`ENTRIES`].
fn commandline(id: &str) -> String {
    format!("explorer.exe \"shell:AppsFolder\\{id}\"")
}

fn key(app: &gio::AppInfo) -> Option<String> {
    app.commandline().map(|c| c.to_string_lossy().into_owned())
}

/// The app's AppUserModelID or path in the Apps folder.
pub fn id(app: &gio::AppInfo) -> String {
    key(app)
        .and_then(|k| ENTRIES.with_borrow(|e| e.get(&k).map(|e| e.id.clone())))
        .or_else(|| app.id().map(|i| i.to_string()))
        .unwrap_or_default()
}

/// The app's icon, as the Start menu shows it.
pub fn icon(app: &gio::AppInfo) -> Option<gio::Icon> {
    let Some(key) = key(app) else {
        return app.icon();
    };
    ENTRIES.with_borrow_mut(|entries| {
        let Some(entry) = entries.get_mut(&key) else {
            return app.icon();
        };
        entry.icon.get_or_insert_with(|| shell_icon(&entry.item)).clone()
    })
}

/// Starts `app` through the shell; files are passed as arguments.
pub fn launch(
    app: &gio::AppInfo,
    files: &[gio::File],
    context: &gio::AppLaunchContext,
) -> Result<(), glib::Error> {
    let Some(id) = key(app).and_then(|k| ENTRIES.with_borrow(|e| e.get(&k).map(|e| e.id.clone())))
    else {
        return app.launch(files, Some(context));
    };
    let target = HSTRING::from(format!("shell:AppsFolder\\{id}"));
    let arguments: Vec<String> = files
        .iter()
        .filter_map(|f| f.path())
        .map(|p| format!("\"{}\"", p.display()))
        .collect();
    let arguments = HSTRING::from(arguments.join(" "));
    // SAFETY: the strings outlive the call.
    let result =
        unsafe { ShellExecuteW(None, w!("open"), &target, &arguments, None, SW_SHOWNORMAL) };
    // Values above 32 mean success.
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(glib::Error::new(
            gio::IOErrorEnum::Failed,
            &format!("ShellExecute failed ({})", result.0 as usize),
        ))
    }
}

/// None: the Start menu has no categories.
pub fn categories(_app: &gio::AppInfo) -> Vec<String> {
    Vec::new()
}

/// Name, parsing name and item of each entry of the Apps folder.
fn apps_folder() -> windows::core::Result<Vec<(String, String, IShellItem)>> {
    // SAFETY: COM calls on the GTK thread; COM is initialized first (GTK
    // has already initialized OLE there, which this call then accepts).
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out = Vec::new();
        loop {
            let mut next = [None];
            let mut fetched = 0;
            items.Next(&mut next, Some(&mut fetched))?;
            let Some(item) = next[0].take().filter(|_| fetched == 1) else {
                break;
            };
            let (Ok(name), Ok(id)) = (
                display_name(&item, SIGDN_NORMALDISPLAY),
                display_name(&item, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            out.push((name, id, item));
        }
        Ok(out)
    }
}

unsafe fn display_name(item: &IShellItem, kind: SIGDN) -> windows::core::Result<String> {
    // SAFETY: the shell allocates the string; it is freed after copying.
    unsafe {
        let name: PWSTR = item.GetDisplayName(kind)?;
        let text = name.to_string().unwrap_or_default();
        CoTaskMemFree(Some(name.0 as *const _));
        Ok(text)
    }
}

/// The item's icon from the shell, as a texture.
fn shell_icon(item: &IShellItem) -> Option<gio::Icon> {
    use windows::core::Interface;
    // SAFETY: COM and GDI calls on the thread that created `item`; the
    // bitmap is deleted after its pixels are copied.
    unsafe {
        let factory: IShellItemImageFactory = item.cast().ok()?;
        let size = SIZE {
            cx: ICON_SIZE,
            cy: ICON_SIZE,
        };
        let bitmap = factory.GetImage(size, SIIGBF_ICONONLY).ok()?;
        let texture = texture(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        texture.map(|t| t.upcast())
    }
}

/// Copies a 32-bit bitmap's premultiplied BGRA pixels into a texture.
unsafe fn texture(bitmap: HBITMAP) -> Option<gdk::Texture> {
    // SAFETY: `bitmap` is a valid bitmap; buffers are sized from its header.
    unsafe {
        let mut info = BITMAP::default();
        let read = GetObjectW(
            HGDIOBJ(bitmap.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        );
        if read == 0 || info.bmWidth <= 0 || info.bmHeight == 0 {
            return None;
        }
        let (width, height) = (info.bmWidth, info.bmHeight.abs());
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative: rows top to bottom.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        if lines != height {
            return None;
        }
        let bytes = glib::Bytes::from_owned(pixels);
        Some(
            gdk::MemoryTexture::new(
                width,
                height,
                gdk::MemoryFormat::B8g8r8a8Premultiplied,
                &bytes,
                (width * 4) as usize,
            )
            .upcast(),
        )
    }
}
