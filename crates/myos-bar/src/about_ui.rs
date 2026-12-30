use std::process::Command;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Image, Label, Orientation, Separator};
use gtk4_layer_shell::{Layer, LayerShell};
use myos_core::memory;
use crate::VERSION_LABEL;

fn read_os_name() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "Debian GNU/Linux".to_string())
}

fn read_kernel_release() -> String {
    Command::new("uname")
        .arg("-r")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

pub(crate) fn format_uptime(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3_600;
    let m = (secs % 3_600) / 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

fn read_uptime() -> String {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
        .map(|s| format_uptime(s as u64))
        .unwrap_or_else(|| "—".to_string())
}

fn read_root_disk() -> String {
    let Ok(out) = Command::new("df").args(["-h", "/"]).output() else {
        return "—".to_string();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let Some(line) = text.lines().nth(1) else {
        return "—".to_string();
    };
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() >= 5 {
        format!("{} / {} ({})", cols[2], cols[1], cols[4])
    } else {
        "—".to_string()
    }
}

fn about_row(key: &str, val: &str) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 12);
    let k = Label::new(Some(key));
    k.add_css_class("ctrl-label");
    k.set_xalign(0.0);
    k.set_size_request(88, -1);
    let v = Label::new(Some(val));
    v.add_css_class("ctrl-val");
    v.set_xalign(1.0);
    v.set_hexpand(true);
    v.set_selectable(false);
    row.append(&k);
    row.append(&v);
    row
}

thread_local! {
    static ABOUT_OPEN: std::cell::RefCell<Option<gtk4::Window>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn show_about_dialog() {
    if let Some(prev) = ABOUT_OPEN.with(|slot| slot.borrow_mut().take()) {
        if prev.is_visible() {
            ABOUT_OPEN.with(|slot| *slot.borrow_mut() = Some(prev.clone()));
            prev.present();
            return;
        }
        prev.destroy();
    }

    let win = gtk4::Window::builder()
        .title("About MiniOS")
        .default_width(360)
        .resizable(false)
        .build();
    win.add_css_class("about-window");
    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_keyboard_mode(gtk4_layer_shell::KeyboardMode::Exclusive);

    let root = GtkBox::new(Orientation::Vertical, 14);
    root.add_css_class("about-card");

    let logo = Image::from_icon_name("minios-logo-symbolic");
    logo.set_pixel_size(48);
    logo.set_halign(Align::Center);
    logo.add_css_class("about-logo");

    let title = Label::new(Some("MiniOS"));
    title.set_halign(Align::Center);
    title.add_css_class("about-title");

    let ver = Label::new(Some(&format!("Version {VERSION_LABEL}")));
    ver.set_halign(Align::Center);
    ver.add_css_class("about-ver");

    let mem_str = memory::read_default()
        .map(|m| {
            format!(
                "{:.1} / {:.1} GiB ({}%)",
                m.used_mb as f64 / 1024.0,
                m.total_mb as f64 / 1024.0,
                m.percent
            )
        })
        .unwrap_or_else(|_| "—".to_string());
    let wm = if std::env::var_os("SWAYSOCK").is_some() {
        "sway"
    } else {
        "labwc"
    };

    let sep1 = Separator::new(Orientation::Horizontal);
    sep1.add_css_class("about-sep");

    let specs = GtkBox::new(Orientation::Vertical, 8);
    specs.append(&about_row("OS", &read_os_name()));
    specs.append(&about_row("Kernel", &read_kernel_release()));
    specs.append(&about_row("Compositor", wm));
    specs.append(&about_row("Memory", &mem_str));
    specs.append(&about_row("Disk (/)", &read_root_disk()));
    specs.append(&about_row("Uptime", &read_uptime()));

    let sep2 = Separator::new(Orientation::Horizontal);
    sep2.add_css_class("about-sep");

    let close_btn = Button::with_label("Close");
    close_btn.add_css_class("about-close-btn");
    close_btn.set_halign(Align::Center);
    let win_c = win.clone();
    close_btn.connect_clicked(move |_| win_c.close());

    let key_ctrl = gtk4::EventControllerKey::new();
    let win_k = win.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gtk4::gdk::Key::Escape {
            win_k.close();
            gtk4::glib::Propagation::Stop
        } else {
            gtk4::glib::Propagation::Proceed
        }
    });
    win.add_controller(key_ctrl);

    win.connect_close_request(|_| {
        ABOUT_OPEN.with(|slot| *slot.borrow_mut() = None);
        gtk4::glib::Propagation::Proceed
    });
    win.connect_destroy(|_| {
        ABOUT_OPEN.with(|slot| *slot.borrow_mut() = None);
    });

    root.append(&logo);
    root.append(&title);
    root.append(&ver);
    root.append(&sep1);
    root.append(&specs);
    root.append(&sep2);
    root.append(&close_btn);

    win.set_child(Some(&root));
    ABOUT_OPEN.with(|slot| *slot.borrow_mut() = Some(win.clone()));
    win.present();
    close_btn.grab_focus();
}
