use std::cell::RefCell;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Image, Label,
    Orientation, Separator,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

struct DockItem {
    label: &'static str,
    tooltip: &'static str,
    icon_file: &'static str,
    icon: &'static str,
    bin: &'static str,
    match_key: &'static str,
    toggle: bool,
    separator_before: bool,
}

const DOCK_ITEMS: &[DockItem] = &[
    DockItem {
        label: "Terminal",
        tooltip: "Terminal (⌘1)",
        icon_file: "terminal.svg",
        icon: "utilities-terminal-symbolic",
        bin: "foot",
        match_key: "foot",
        toggle: false,
        separator_before: false,
    },
    DockItem {
        label: "Firefox",
        tooltip: "Firefox (⌘2)",
        icon_file: "browser.svg",
        icon: "web-browser-symbolic",
        bin: "firefox-esr",
        match_key: "firefox",
        toggle: false,
        separator_before: false,
    },
    DockItem {
        label: "Files",
        tooltip: "Files (⌘3)",
        icon_file: "files.svg",
        icon: "system-file-manager-symbolic",
        bin: "pcmanfm",
        match_key: "pcmanfm",
        toggle: false,
        separator_before: false,
    },
    DockItem {
        label: "MiniOS",
        tooltip: "MiniOS Control Center (⌘C)",
        icon_file: "minios.svg",
        icon: "emblem-system-symbolic",
        bin: "myos-control",
        match_key: "myos-control",
        toggle: true,
        separator_before: true,
    },
];

fn load_icon(icon_file: &str, fallback: &str) -> Image {
    let custom = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/icons").join(icon_file));
    let img = if let Some(path) = custom.filter(|p| p.exists()) {
        Image::from_file(&path)
    } else {
        Image::from_icon_name(fallback)
    };
    img.set_pixel_size(24);
    img
}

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

fn running_comms() -> Vec<String> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
        .filter_map(|s| {
            let (head, tail) = s.rsplit_once(") ")?;
            if tail.starts_with('Z') {
                return None;
            }
            Some(head.split_once('(')?.1.to_string())
        })
        .collect()
}

fn focused_app() -> String {
    let json: String = Command::new("swaymsg")
        .args(["-r", "-t", "get_tree"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().collect())
        .unwrap_or_default();

    for (idx, _) in json.match_indices("\"focused\":true") {
        let mut start = idx.saturating_sub(260);
        while start > 0 && !json.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = (idx + 260).min(json.len());
        while end < json.len() && !json.is_char_boundary(end) {
            end += 1;
        }
        let slice = &json[start..end];
        if let Some(val) = slice
            .split_once("\"app_id\":\"")
            .and_then(|(_, t)| t.split('"').next())
            .filter(|v| !v.is_empty())
        {
            return val.to_lowercase();
        }
        if let Some(val) = slice
            .split_once("\"class\":\"")
            .and_then(|(_, t)| t.split('"').next())
            .filter(|v| !v.is_empty())
        {
            return val.to_lowercase();
        }
    }
    String::new()
}

fn launch_item(bin: &str, toggle: bool) {
    if toggle {
        let closed = Command::new("pkill")
            .args(["-x", bin])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if closed {
            return;
        }
    }
    let focus = format!("[app_id=\"(?i){bin}\"] focus");
    if !toggle
        && Command::new("swaymsg")
            .arg(&focus)
            .status()
            .is_ok_and(|st| st.success())
    {
        return;
    }
    let mut cmd = Command::new(bin);
    if bin.starts_with("myos-") {
        cmd.env("GSK_RENDERER", "cairo");
    }
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn build_ui(app: &Application) {
    if !app.windows().is_empty() {
        for win in app.windows() {
            win.close();
        }
        return;
    }
    load_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Dock")
        .build();
    window.add_css_class("dock-window");

    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_anchor(Edge::Bottom, true);
    window.set_margin(Edge::Bottom, 10);
    window.set_exclusive_zone(0);
    window.set_keyboard_mode(KeyboardMode::None);

    let dock = GtkBox::new(Orientation::Horizontal, 4);
    dock.add_css_class("dock-pill");

    let mut items_ui = Vec::new();
    for item in DOCK_ITEMS {
        if item.separator_before {
            let sep = Separator::new(Orientation::Vertical);
            sep.add_css_class("dock-sep");
            dock.append(&sep);
        }

        let cell = GtkBox::new(Orientation::Vertical, 3);
        cell.set_halign(Align::Center);
        cell.set_valign(Align::Center);

        let row = GtkBox::new(Orientation::Horizontal, 6);
        row.set_halign(Align::Center);
        row.set_valign(Align::Center);

        let img = load_icon(item.icon_file, item.icon);
        row.append(&img);

        let text = Label::new(Some(item.label));
        text.add_css_class("dock-label");
        text.set_visible(false);
        row.append(&text);

        let indicator = GtkBox::new(Orientation::Horizontal, 0);
        indicator.set_halign(Align::Center);
        indicator.add_css_class("dock-indicator");

        cell.append(&row);
        cell.append(&indicator);

        let btn = Button::new();
        btn.set_child(Some(&cell));
        btn.set_tooltip_text(Some(item.tooltip));
        btn.add_css_class("dock-btn");

        let bin = item.bin;
        let toggle = item.toggle;
        btn.connect_clicked(move |_| launch_item(bin, toggle));

        items_ui.push((item.bin, item.match_key, indicator, text, btn.clone()));
        dock.append(&btn);
    }

    let win = window.clone();
    let update = Rc::new(move || {
        let focus = focused_app();
        let up = running_comms();
        for (bin, key, indicator, text, btn) in &items_ui {
            let active = !focus.is_empty() && focus.contains(key);
            let running = up.iter().any(|c| c.as_str() == *bin);

            text.set_visible(active);
            if active {
                btn.add_css_class("active");
            } else {
                btn.remove_css_class("active");
            }

            if running && !active {
                indicator.add_css_class("running");
            } else {
                indicator.remove_css_class("running");
            }
        }
        win.set_default_size(1, 1);
        glib::ControlFlow::Continue
    });

    let _ = update();
    let u_timer = Rc::clone(&update);
    glib::timeout_add_seconds_local(5, move || u_timer());

    let sub_cell: Rc<RefCell<Option<gio::Subprocess>>> = Rc::new(RefCell::new(None));
    let sub_kill = Rc::clone(&sub_cell);
    window.connect_destroy(move |_| {
        if let Some(sub) = sub_kill.borrow_mut().take() {
            sub.force_exit();
        }
    });

    glib::spawn_future_local(async move {
        let args = ["swaymsg", "-r", "-m", "-t", "subscribe", r#"["window","workspace"]"#]
            .map(OsStr::new);
        let Ok(sub) = gio::Subprocess::newv(&args, gio::SubprocessFlags::STDOUT_PIPE) else {
            return;
        };
        *sub_cell.borrow_mut() = Some(sub.clone());
        let Some(out) = sub.stdout_pipe() else {
            return;
        };
        let input = gio::DataInputStream::new(&out);
        while let Ok(Some(_)) = input.read_line_utf8_future(glib::Priority::DEFAULT).await {
            let _ = update();
        }
    });

    window.set_child(Some(&dock));
    window.present();
}
