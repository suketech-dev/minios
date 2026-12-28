use std::path::PathBuf;
use std::process::Command;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Image, Orientation};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

struct DockItem {
    name: &'static str,
    icon: &'static str,
    bin: &'static str,
    toggle: bool,
}

const DOCK_ITEMS: &[DockItem] = &[
    DockItem {
        name: "Terminal (foot)",
        icon: "utilities-terminal-symbolic",
        bin: "foot",
        toggle: false,
    },
    DockItem {
        name: "Firefox",
        icon: "web-browser-symbolic",
        bin: "firefox-esr",
        toggle: false,
    },
    DockItem {
        name: "Files (PCManFM)",
        icon: "system-file-manager-symbolic",
        bin: "pcmanfm",
        toggle: false,
    },
    DockItem {
        name: "Control Center",
        icon: "emblem-system-symbolic",
        bin: "myos-control",
        toggle: true,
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

fn running_comms() -> Vec<String> {
    std::fs::read_dir("/proc").into_iter().flatten().flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
        .filter_map(|s| {
            let (head, tail) = s.rsplit_once(") ")?;
            if tail.starts_with('Z') { return None; }
            Some(head.split_once('(')?.1.to_string())
        })
        .collect()
}

fn focused_app() -> String {
    let json: String = Command::new("swaymsg").args(["-r", "-t", "get_tree"]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().collect())
        .unwrap_or_default();
    json.split_once("\"focused\":true")
        .and_then(|(_, t)| t.split_once("\"app_id\":\""))
        .filter(|(mid, _)| !mid.contains("\"type\":"))
        .and_then(|(_, t)| t.split('"').next())
        .unwrap_or("").to_lowercase()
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
    if !toggle && Command::new("swaymsg").arg(&focus).status().is_ok_and(|st| st.success()) {
        return;
    }
    let mut cmd = Command::new(bin);
    if bin.starts_with("myos-") {
        cmd.env("GSK_RENDERER", "cairo");
    }
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || { let _ = child.wait(); });
    }
}

fn build_ui(app: &Application) {
    if !app.windows().is_empty() {
        for win in app.windows() { win.close(); }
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
    window.set_margin(Edge::Bottom, 8);
    window.set_exclusive_zone(62);
    window.set_keyboard_mode(KeyboardMode::None);

    let dock = GtkBox::new(Orientation::Horizontal, 6);
    dock.add_css_class("dock-pill");

    let mut dots = Vec::new();
    for item in DOCK_ITEMS {
        let img = Image::from_icon_name(item.icon);
        img.set_pixel_size(24);
        let btn = Button::new();
        let cell = GtkBox::new(Orientation::Vertical, 0);
        let row = GtkBox::new(Orientation::Horizontal, 6);
        row.set_halign(gtk4::Align::Center);
        row.append(&img);
        let text = gtk4::Label::new(item.name.split(" (").next());
        text.set_visible(false);
        row.append(&text);
        cell.append(&row);
        let dot = gtk4::Label::new(Some("●"));
        dot.add_css_class("dock-dot");
        cell.append(&dot);
        dots.push((item.bin, dot, text, btn.clone()));
        btn.set_child(Some(&cell));
        btn.set_tooltip_text(Some(item.name));
        btn.add_css_class("dock-btn");

        let bin = item.bin;
        let toggle = item.toggle;
        btn.connect_clicked(move |_| launch_item(bin, toggle));
        dock.append(&btn);
    }

    let win = window.clone();
    let update = move || {
        let focus = focused_app();
        let up = running_comms();
        for (bin, dot, text, btn) in &dots {
            let active = focus.contains(bin.trim_end_matches("-esr"));
            text.set_visible(active);
            if active { btn.add_css_class("active") } else { btn.remove_css_class("active") }
            let running = up.iter().any(|c| c.as_str() == *bin);
            dot.set_opacity(if running && !active { 1.0 } else { 0.0 });
        }
        win.set_default_size(1, 1);
        glib::ControlFlow::Continue
    };
    let update = std::rc::Rc::new(update);
    let _ = update();
    let u = update.clone();
    glib::timeout_add_seconds_local(5, move || u());
    let sub_cell: std::rc::Rc<std::cell::RefCell<Option<gtk4::gio::Subprocess>>> = Default::default();
    let sub_kill = sub_cell.clone();
    window.connect_destroy(move |_| { if let Some(x) = sub_kill.borrow_mut().take() { x.force_exit(); } });
    glib::spawn_future_local(async move {
        use gtk4::gio;
        let args = ["swaymsg", "-r", "-m", "-t", "subscribe", r#"["window","workspace"]"#]
            .map(std::ffi::OsStr::new);
        let Ok(sub) = gio::Subprocess::newv(&args, gio::SubprocessFlags::STDOUT_PIPE) else { return };
        *sub_cell.borrow_mut() = Some(sub.clone());
        let Some(out) = sub.stdout_pipe() else { return };
        let input = gio::DataInputStream::new(&out);
        while let Ok(Some(_)) = input.read_line_utf8_future(glib::Priority::DEFAULT).await {
            let _ = update();
        }
    });

    window.set_child(Some(&dock));
    window.present();
}
