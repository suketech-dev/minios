use std::path::PathBuf;
use std::process::Command;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Entry, EventControllerKey,
    Label, Orientation,
};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

struct AppItem {
    name: &'static str,
    subtitle: &'static str,
    bin: &'static str,
}

const APPS: &[AppItem] = &[
    AppItem {
        name: "Terminal",
        subtitle: "foot — Fast Wayland terminal",
        bin: "foot",
    },
    AppItem {
        name: "Firefox",
        subtitle: "firefox-esr — Web browser",
        bin: "firefox-esr",
    },
    AppItem {
        name: "Files",
        subtitle: "pcmanfm — File manager",
        bin: "pcmanfm",
    },
    AppItem {
        name: "Control Center",
        subtitle: "myos-control — Wi-Fi, Audio, Brightness, Power",
        bin: "myos-control",
    },
];

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("dev.minios.launcher")
        .build();
    app.connect_activate(build_ui);
    app.run()
}

fn load_css() {
    let provider = CssProvider::new();
    let user_css = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/style.css"));

    if let Some(path) = user_css.filter(|p| p.exists()) {
        provider.load_from_path(&path);
    } else {
        #[allow(deprecated)]
        provider.load_from_data(FALLBACK_CSS);
    }

    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn launch_and_close(bin: &str, window: &ApplicationWindow) {
    let mut cmd = Command::new(bin);
    if bin.starts_with("myos-") { cmd.env("GSK_RENDERER", "cairo"); }
    let _ = cmd.spawn();
    window.close();
}

fn populate_list(list_box: &GtkBox, query: &str, window: &ApplicationWindow) {
    while let Some(child) = list_box.first_child() {
        list_box.remove(&child);
    }

    let q = query.trim().to_lowercase();
    for item in APPS {
        let matches = q.is_empty()
            || item.name.to_lowercase().contains(&q)
            || item.bin.to_lowercase().contains(&q)
            || item.subtitle.to_lowercase().contains(&q);
        if !matches {
            continue;
        }

        let row = GtkBox::new(Orientation::Vertical, 2);
        let title = Label::new(Some(item.name));
        title.set_xalign(0.0);
        title.add_css_class("launcher-item-title");

        let sub = Label::new(Some(item.subtitle));
        sub.set_xalign(0.0);
        sub.add_css_class("launcher-item-sub");

        row.append(&title);
        row.append(&sub);

        let btn = Button::new();
        btn.set_child(Some(&row));
        btn.add_css_class("launcher-item");

        let bin = item.bin;
        let win = window.clone();
        btn.connect_clicked(move |_| launch_and_close(bin, &win));
        list_box.append(&btn);
    }
}

fn first_match_bin(query: &str) -> Option<&'static str> {
    let q = query.trim().to_lowercase();
    APPS.iter()
        .find(|item| {
            q.is_empty()
                || item.name.to_lowercase().contains(&q)
                || item.bin.to_lowercase().contains(&q)
                || item.subtitle.to_lowercase().contains(&q)
        })
        .map(|item| item.bin)
}

fn build_ui(app: &Application) {
    load_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Launcher")
        .default_width(380)
        .build();
    window.add_css_class("panel-window");

    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    let key_ctrl = EventControllerKey::new();
    let win_esc = window.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            win_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctrl);

    let root = GtkBox::new(Orientation::Vertical, 10);
    root.add_css_class("panel-root");

    let entry = Entry::builder()
        .placeholder_text("Search apps (Enter to launch, Esc to close)...")
        .build();
    entry.add_css_class("launcher-entry");

    let list_box = GtkBox::new(Orientation::Vertical, 6);
    populate_list(&list_box, "", &window);

    let list_clone = list_box.clone();
    let win_change = window.clone();
    entry.connect_changed(move |e| {
        populate_list(&list_clone, e.text().as_str(), &win_change);
    });

    let win_enter = window.clone();
    entry.connect_activate(move |e| {
        if let Some(bin) = first_match_bin(e.text().as_str()) {
            launch_and_close(bin, &win_enter);
        }
    });

    root.append(&entry);
    root.append(&list_box);
    window.set_child(Some(&root));
    window.present();
    entry.grab_focus();
}
