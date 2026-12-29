use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Image, Label,
    Orientation, ProgressBar,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use myos_core::{battery, memory, wifi, SystemRunner};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");
const VERSION_LABEL: &str = concat!("v", env!("CARGO_PKG_VERSION"));

struct QuickApp {
    title: &'static str,
    shortcut: &'static str,
    icon_file: &'static str,
    fallback_icon: &'static str,
    bin: &'static str,
    toggle: bool,
}

const QUICK_APPS: &[QuickApp] = &[
    QuickApp {
        title: "Terminal",
        shortcut: "⌘1",
        icon_file: "terminal.svg",
        fallback_icon: "utilities-terminal-symbolic",
        bin: "foot",
        toggle: false,
    },
    QuickApp {
        title: "Firefox",
        shortcut: "⌘2",
        icon_file: "browser.svg",
        fallback_icon: "web-browser-symbolic",
        bin: "firefox-esr",
        toggle: false,
    },
    QuickApp {
        title: "Files",
        shortcut: "⌘3",
        icon_file: "files.svg",
        fallback_icon: "system-file-manager-symbolic",
        bin: "pcmanfm",
        toggle: false,
    },
    QuickApp {
        title: "Control",
        shortcut: "⌘C",
        icon_file: "minios.svg",
        fallback_icon: "emblem-system-symbolic",
        bin: "myos-control",
        toggle: true,
    },
];

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("dev.minios.home")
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

    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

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

fn launch_app(bin: &str, toggle: bool) {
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

fn read_disk_root() -> Option<(String, String, u8)> {
    let out = Command::new("df")
        .args(["-BG", "--output=used,size,pcent", "/"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1)?;
    let mut parts = line.split_whitespace();
    let used = parts.next()?.trim_end_matches('G').to_string();
    let total = parts.next()?.trim_end_matches('G').to_string();
    let pct: u8 = parts.next()?.trim_end_matches('%').parse().ok()?;
    Some((used, total, pct))
}

fn stat_card(title: &str) -> (GtkBox, Label, Label, ProgressBar) {
    let card = GtkBox::new(Orientation::Vertical, 6);
    card.add_css_class("home-card");

    let head = Label::new(Some(title));
    head.add_css_class("home-card-title");
    head.set_halign(Align::Start);

    let val = Label::new(Some("--"));
    val.add_css_class("home-card-value");
    val.set_halign(Align::Start);

    let sub = Label::new(Some("..."));
    sub.add_css_class("home-card-sub");
    sub.set_halign(Align::Start);

    let bar = ProgressBar::new();
    bar.add_css_class("home-progress");

    card.append(&head);
    card.append(&val);
    card.append(&bar);
    card.append(&sub);
    (card, val, sub, bar)
}

fn build_ui(app: &Application) {
    if !app.windows().is_empty() {
        return;
    }
    load_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Home")
        .build();
    window.add_css_class("home-window");

    window.init_layer_shell();
    window.set_layer(Layer::Bottom);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Bottom, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_exclusive_zone(0);
    window.set_keyboard_mode(KeyboardMode::None);

    let container = GtkBox::new(Orientation::Vertical, 24);
    container.add_css_class("home-container");
    container.set_halign(Align::Center);
    container.set_valign(Align::Center);
    container.set_size_request(640, -1);

    // === Hero: Brand + Clock + Date ===
    let hero = GtkBox::new(Orientation::Vertical, 4);
    hero.set_halign(Align::Center);

    let brand_row = GtkBox::new(Orientation::Horizontal, 0);
    brand_row.set_halign(Align::Center);
    let b_mini = Label::new(Some("mini"));
    b_mini.add_css_class("home-brand-mini");
    let b_os = Label::new(Some("OS"));
    b_os.add_css_class("home-brand-os");
    let b_ver = Label::new(Some(VERSION_LABEL));
    b_ver.add_css_class("home-brand-ver");
    brand_row.append(&b_mini);
    brand_row.append(&b_os);
    brand_row.append(&b_ver);

    let clock_lbl = Label::new(Some("--:--"));
    clock_lbl.add_css_class("home-clock");

    let date_lbl = Label::new(Some(""));
    date_lbl.add_css_class("home-date");

    hero.append(&brand_row);
    hero.append(&clock_lbl);
    hero.append(&date_lbl);

    // === Stat Cards (3 columns) ===
    let stats_row = GtkBox::new(Orientation::Horizontal, 12);
    stats_row.set_homogeneous(true);

    let (ram_card, ram_val, ram_sub, ram_bar) = stat_card("MEMORY");
    let (disk_card, disk_val, disk_sub, disk_bar) = stat_card("STORAGE");
    let (sys_card, sys_val, sys_sub, sys_bar) = stat_card("POWER & NET");
    disk_bar.add_css_class("bar-purple");
    sys_bar.add_css_class("bar-green");

    stats_row.append(&ram_card);
    stats_row.append(&disk_card);
    stats_row.append(&sys_card);

    // === Quick Launch Row ===
    let actions_row = GtkBox::new(Orientation::Horizontal, 10);
    actions_row.set_homogeneous(true);

    for item in QUICK_APPS {
        let btn = Button::new();
        btn.add_css_class("home-action-btn");

        let bx = GtkBox::new(Orientation::Horizontal, 10);
        bx.set_halign(Align::Center);
        bx.set_valign(Align::Center);

        let img = load_icon(item.icon_file, item.fallback_icon);

        let text_col = GtkBox::new(Orientation::Vertical, 1);
        let t = Label::new(Some(item.title));
        t.add_css_class("home-action-title");
        t.set_halign(Align::Start);
        let k = Label::new(Some(item.shortcut));
        k.add_css_class("home-action-key");
        k.set_halign(Align::Start);
        text_col.append(&t);
        text_col.append(&k);

        bx.append(&img);
        bx.append(&text_col);
        btn.set_child(Some(&bx));

        let bin = item.bin;
        let toggle = item.toggle;
        btn.connect_clicked(move |_| launch_app(bin, toggle));
        actions_row.append(&btn);
    }

    container.append(&hero);
    container.append(&stats_row);
    container.append(&actions_row);

    window.set_child(Some(&container));

    // Initial refresh
    refresh_clock(&clock_lbl, &date_lbl);
    refresh_ram_bat(&ram_val, &ram_sub, &ram_bar, &sys_val, &sys_bar);
    refresh_disk(&disk_val, &disk_sub, &disk_bar);
    refresh_wifi(&sys_sub);

    // Timers (low CPU/RAM footprint)
    let c_clk = clock_lbl.clone();
    let c_dt = date_lbl.clone();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        refresh_clock(&c_clk, &c_dt);
        glib::ControlFlow::Continue
    });

    glib::timeout_add_local(Duration::from_secs(5), move || {
        refresh_ram_bat(&ram_val, &ram_sub, &ram_bar, &sys_val, &sys_bar);
        glib::ControlFlow::Continue
    });

    glib::timeout_add_local(Duration::from_secs(15), move || {
        refresh_wifi(&sys_sub);
        glib::ControlFlow::Continue
    });

    glib::timeout_add_local(Duration::from_secs(30), move || {
        refresh_disk(&disk_val, &disk_sub, &disk_bar);
        glib::ControlFlow::Continue
    });

    window.present();
}

fn refresh_clock(clock: &Label, date: &Label) {
    if let Ok(now) = glib::DateTime::now_local() {
        if let Ok(t) = now.format("%H:%M") {
            clock.set_text(&t);
        }
        if let Ok(d) = now.format("%A, %d %B %Y") {
            date.set_text(&d);
        }
    }
}

fn refresh_ram_bat(
    ram_val: &Label,
    ram_sub: &Label,
    ram_bar: &ProgressBar,
    sys_val: &Label,
    sys_bar: &ProgressBar,
) {
    if let Ok(m) = memory::read_default() {
        let used_gb = m.used_mb as f64 / 1024.0;
        let total_gb = m.total_mb as f64 / 1024.0;
        ram_val.set_text(&format!("{used_gb:.1} / {total_gb:.1} GB"));
        ram_sub.set_text(&format!("{}% in use", m.percent));
        ram_bar.set_fraction(f64::from(m.percent) / 100.0);
    }

    match battery::read_default() {
        Ok(b) => {
            let tag = match b.status {
                battery::BatteryStatus::Charging => " · Charging",
                battery::BatteryStatus::Full => " · Full",
                _ => "",
            };
            sys_val.set_text(&format!("Battery {}%{tag}", b.capacity));
            sys_bar.set_fraction(f64::from(b.capacity.min(100)) / 100.0);
        }
        Err(_) => {
            sys_val.set_text("AC Power");
            sys_bar.set_fraction(1.0);
        }
    }
}

fn refresh_disk(disk_val: &Label, disk_sub: &Label, disk_bar: &ProgressBar) {
    if let Some((used, total, pct)) = read_disk_root() {
        disk_val.set_text(&format!("{used} / {total} GB"));
        disk_sub.set_text(&format!("{pct}% used on /"));
        disk_bar.set_fraction(f64::from(pct.min(100)) / 100.0);
    }
}

fn refresh_wifi(sys_sub: &Label) {
    let runner = SystemRunner;
    let text = match wifi::is_enabled(&runner) {
        Ok(false) => "Wi-Fi: Off".to_string(),
        Ok(true) => match wifi::list_networks(&runner)
            .ok()
            .and_then(|nets| nets.into_iter().find(|n| n.active))
        {
            Some(n) => format!("Wi-Fi: {} ({}%)", n.ssid, n.signal),
            None => "Wi-Fi: Disconnected".to_string(),
        },
        Err(_) => "Wi-Fi: --".to_string(),
    };
    sys_sub.set_text(&text);
}
