use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use gtk4::prelude::*;
use gtk4::{gdk, gio, CssProvider, Image};

/// Load user theme CSS (~/.config/myos/style.css) with fallback and event-driven hot-reload.
pub fn load_css(fallback_css: &str) {
    let provider = CssProvider::new();
    let user_css = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/style.css"));

    if let Some(ref path) = user_css {
        if path.exists() {
            provider.load_from_path(path);
        } else {
            #[allow(deprecated)]
            provider.load_from_data(fallback_css);
        }

        let watch_path = path.clone();
        let watch_provider = provider.clone();
        let last_mtime = Cell::new(
            std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok(),
        );
        let gfile = gio::File::for_path(&watch_path);
        if let Ok(monitor) = gfile.monitor_file(
            gio::FileMonitorFlags::NONE,
            gio::Cancellable::NONE,
        ) {
            monitor.connect_changed(move |_, _, _, _| {
                let cur = std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok();
                if cur.is_some() && cur != last_mtime.get() {
                    last_mtime.set(cur);
                    watch_provider.load_from_path(&watch_path);
                }
            });
            thread_local! {
                static CSS_MONITOR: RefCell<Option<gio::FileMonitor>> = const { RefCell::new(None) };
            }
            CSS_MONITOR.with(|slot| *slot.borrow_mut() = Some(monitor));
        }
    } else {
        #[allow(deprecated)]
        provider.load_from_data(fallback_css);
    }

    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Load a custom icon from ~/.config/myos/icons/<icon_file>, falling back to an icon theme name.
pub fn load_icon(icon_file: &str, fallback: &str, pixel_size: i32) -> Image {
    let custom = (!icon_file.is_empty())
        .then(|| std::env::var_os("HOME").map(PathBuf::from))
        .flatten()
        .map(|h| h.join(".config/myos/icons").join(icon_file));
    let img = if let Some(path) = custom.filter(|p| p.is_file()) {
        Image::from_file(&path)
    } else {
        Image::from_icon_name(fallback)
    };
    img.set_pixel_size(pixel_size);
    img
}
