use std::process::Command;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, CenterBox, Image, Label, Orientation, Separator};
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
    row.add_css_class("about-row");
    let k = Label::new(Some(key));
    k.add_css_class("about-key");
    k.set_xalign(0.0);
    k.set_size_request(86, -1);
    let v = Label::new(Some(val));
    v.add_css_class("about-val");
    v.set_xalign(1.0);
    v.set_hexpand(true);
    v.set_selectable(false);
    v.set_ellipsize(gtk4::pango::EllipsizeMode::End);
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
        .default_width(404)
        .resizable(false)
        .build();
    win.add_css_class("about-window");
    win.init_layer_shell();
    win.set_layer(Layer::Overlay);
    win.set_keyboard_mode(gtk4_layer_shell::KeyboardMode::Exclusive);

    let root = GtkBox::new(Orientation::Vertical, 14);
    root.add_css_class("about-card");

    let hero = GtkBox::new(Orientation::Vertical, 6);
    hero.set_halign(Align::Center);

    let emblem = CenterBox::new();
    emblem.add_css_class("about-emblem");
    emblem.set_size_request(56, 56);
    emblem.set_halign(Align::Center);
    emblem.set_valign(Align::Center);
    let logo = Image::from_icon_name("minios-logo-symbolic");
    logo.set_pixel_size(26);
    logo.set_halign(Align::Center);
    logo.set_valign(Align::Center);
    logo.add_css_class("about-logo");
    emblem.set_center_widget(Some(&logo));

    let title = Label::new(Some("MiniOS"));
    title.set_halign(Align::Center);
    title.add_css_class("about-title");

    let ver = Label::new(Some(&format!("Version {VERSION_LABEL}")));
    ver.set_halign(Align::Center);
    ver.add_css_class("about-ver-pill");

    hero.append(&emblem);
    hero.append(&title);
    hero.append(&ver);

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

    let rows = [
        ("OS", read_os_name()),
        ("Kernel", read_kernel_release()),
        ("Compositor", wm.to_string()),
        ("Memory", mem_str),
        ("Disk (/)", read_root_disk()),
        ("Uptime", read_uptime()),
    ];

    let specs = GtkBox::new(Orientation::Vertical, 0);
    specs.add_css_class("about-specs-card");
    for (i, (k, v)) in rows.iter().enumerate() {
        if i > 0 {
            let sep = Separator::new(Orientation::Horizontal);
            sep.add_css_class("about-sep");
            specs.append(&sep);
        }
        specs.append(&about_row(k, v));
    }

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

    root.append(&hero);
    root.append(&specs);
    root.append(&close_btn);

    win.set_child(Some(&root));
    ABOUT_OPEN.with(|slot| *slot.borrow_mut() = Some(win.clone()));
    win.present();
    close_btn.grab_focus();
}
