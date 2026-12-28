use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Image, Label,
    Orientation, ProgressBar,
};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use myos_core::{audio, battery, memory, sway, wifi, SystemRunner};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("dev.minios.bar")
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

fn spawn_cairo(program: &str) {
    if let Ok(mut c) = Command::new(program).env("GSK_RENDERER", "cairo").spawn() { std::thread::spawn(move || { let _ = c.wait(); }); }
}

fn toggle_control_center() {
    let closed = Command::new("pkill")
        .args(["-x", "myos-control"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !closed {
        spawn_cairo("myos-control");
    }
}

fn icon_button(icon_name: &str, tooltip: &str) -> (Button, Image) {
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(16);
    let btn = Button::new();
    btn.set_child(Some(&img));
    btn.set_tooltip_text(Some(tooltip));
    btn.add_css_class("bar-icon-btn");
    btn.connect_clicked(|_| toggle_control_center());
    (btn, img)
}

fn build_ui(app: &Application) {
    load_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Bar")
        .default_height(30)
        .build();
    window.add_css_class("bar-window");

    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_exclusive_zone(30);

    let root = GtkBox::new(Orientation::Horizontal, 8);
    root.add_css_class("bar-root");

    let left = GtkBox::new(Orientation::Horizontal, 4);
    let apps_btn = Button::new();
    let apps_img = Image::from_icon_name("view-app-grid-symbolic");
    apps_img.set_pixel_size(16);
    apps_btn.set_child(Some(&apps_img));
    apps_btn.set_tooltip_text(Some("Apps (Super+D)"));
    apps_btn.add_css_class("bar-icon-btn");
    apps_btn.connect_clicked(|_| spawn_cairo("myos-launcher"));
    left.append(&apps_btn);

    let ws_box = GtkBox::new(Orientation::Horizontal, 2);
    ws_box.add_css_class("ws-box");
    ws_box.set_visible(false);
    left.append(&ws_box);

    let clock_label = Label::new(Some("--:--"));
    clock_label.add_css_class("bar-clock");
    clock_label.set_hexpand(true);

    let right = GtkBox::new(Orientation::Horizontal, 2);

    // Compact RAM usage progress bar + percentage (click to open top in foot).
    let ram_box = GtkBox::new(Orientation::Horizontal, 5);
    let ram_bar = ProgressBar::new();
    ram_bar.add_css_class("ram-bar");
    ram_bar.set_valign(Align::Center);
    let ram_lbl = Label::new(Some("--%"));
    ram_lbl.add_css_class("bar-bat-text");
    ram_box.append(&ram_bar);
    ram_box.append(&ram_lbl);
    let ram_btn = Button::new();
    ram_btn.set_child(Some(&ram_box));
    ram_btn.set_tooltip_text(Some("RAM Usage (Click to open top)"));
    ram_btn.add_css_class("bar-icon-btn");
    ram_btn.connect_clicked(|_| {
        if let Ok(mut c) = Command::new("foot").args(["-e", "top"]).spawn() { std::thread::spawn(move || { let _ = c.wait(); }); }
    });

    let lang_cache: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let lang_lbl = Label::new(Some("EN"));
    lang_lbl.add_css_class("bar-bat-text");
    let lang_btn = Button::new();
    lang_btn.set_child(Some(&lang_lbl));
    lang_btn.set_tooltip_text(Some("Keyboard Layout (Caps Lock / Click to switch)"));
    lang_btn.add_css_class("bar-icon-btn");
    let lang_lbl_click = lang_lbl.clone();
    let lang_cache_click = Rc::clone(&lang_cache);
    lang_btn.connect_clicked(move |_| {
        let _ = sway::switch_keyboard_layout_next(&SystemRunner);
        refresh_layout(&lang_lbl_click, &lang_cache_click);
    });

    let (wifi_btn, wifi_img) = icon_button("network-wireless-signal-none-symbolic", "Wi-Fi");
    let (vol_btn, vol_img) = icon_button("audio-volume-medium-symbolic", "Volume");

    // Battery keeps a compact % beside its symbolic icon for quick glanceability.
    let bat_box = GtkBox::new(Orientation::Horizontal, 4);
    let bat_img = Image::from_icon_name("battery-missing-symbolic");
    bat_img.set_pixel_size(16);
    let bat_lbl = Label::new(Some("--%"));
    bat_lbl.add_css_class("bar-bat-text");
    bat_box.append(&bat_img);
    bat_box.append(&bat_lbl);
    let bat_btn = Button::new();
    bat_btn.set_child(Some(&bat_box));
    bat_btn.set_tooltip_text(Some("Battery"));
    bat_btn.add_css_class("bar-icon-btn");
    bat_btn.connect_clicked(|_| toggle_control_center());

    let (pwr_btn, _pwr_img) = icon_button("system-shutdown-symbolic", "Power & Controls (Super+C)");

    right.append(&ram_btn);
    right.append(&lang_btn);
    right.append(&wifi_btn);
    right.append(&vol_btn);
    right.append(&bat_btn);
    right.append(&pwr_btn);

    root.append(&left);
    root.append(&clock_label);
    root.append(&right);
    window.set_child(Some(&root));

    let ws_cache: Rc<RefCell<Vec<sway::Workspace>>> = Rc::new(RefCell::new(Vec::new()));

    refresh_clock(&clock_label);
    refresh_workspaces(&ws_box, &ws_cache);
    refresh_layout(&lang_lbl, &lang_cache);
    refresh_system_stats(
        &ram_btn, &ram_bar, &ram_lbl, &vol_btn, &vol_img, &bat_btn, &bat_img, &bat_lbl,
    );
    refresh_wifi(&wifi_btn, &wifi_img);

    let clock_clone = clock_label.clone();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        refresh_clock(&clock_clone);
        glib::ControlFlow::Continue
    });

    let ws_sub = ws_box.clone();
    let ws_cache_sub = Rc::clone(&ws_cache);
    let lang_lbl_sub = lang_lbl.clone();
    let lang_cache_sub = Rc::clone(&lang_cache);
    let sub_cell: Rc<RefCell<Option<gtk4::gio::Subprocess>>> = Rc::new(RefCell::new(None));
    let sub_kill = Rc::clone(&sub_cell);
    window.connect_destroy(move |_| {
        if let Some(x) = sub_kill.borrow_mut().take() { x.force_exit(); }
    });
    glib::spawn_future_local(async move {
        use gtk4::gio;
        let args = ["swaymsg", "-r", "-m", "-t", "subscribe", r#"["workspace","input"]"#].map(std::ffi::OsStr::new);
        let Ok(sub) = gio::Subprocess::newv(&args, gio::SubprocessFlags::STDOUT_PIPE) else { return };
        *sub_cell.borrow_mut() = Some(sub.clone());
        let Some(out) = sub.stdout_pipe() else { return };
        let input = gio::DataInputStream::new(&out);
        while let Ok(Some(_)) = input.read_line_utf8_future(glib::Priority::DEFAULT).await {
            refresh_workspaces(&ws_sub, &ws_cache_sub);
            refresh_layout(&lang_lbl_sub, &lang_cache_sub);
        }
    });

    glib::timeout_add_local(Duration::from_secs(3), move || {
        refresh_system_stats(
            &ram_btn, &ram_bar, &ram_lbl, &vol_btn, &vol_img, &bat_btn, &bat_img, &bat_lbl,
        );
        glib::ControlFlow::Continue
    });

    glib::timeout_add_local(Duration::from_secs(10), move || {
        refresh_wifi(&wifi_btn, &wifi_img);
        glib::ControlFlow::Continue
    });

    window.present();
}

fn refresh_clock(label: &Label) {
    if let Ok(now) = glib::DateTime::now_local() {
        if let Ok(text) = now.format("%a %d %b  %H:%M") {
            label.set_text(&text);
        }
    }
}

fn refresh_layout(label: &Label, cache: &RefCell<String>) {
    if let Ok(code) = sway::get_keyboard_layout(&SystemRunner) {
        let changed = *cache.borrow() != code;
        if changed {
            label.set_text(&code);
            *cache.borrow_mut() = code;
        }
    }
}

fn refresh_workspaces(ws_box: &GtkBox, cache: &RefCell<Vec<sway::Workspace>>) {
    let workspaces = sway::list_workspaces(&SystemRunner).unwrap_or_default();
    if *cache.borrow() == workspaces && ws_box.first_child().is_some() {
        return;
    }
    *cache.borrow_mut() = workspaces.clone();

    while let Some(child) = ws_box.first_child() {
        ws_box.remove(&child);
    }

    if workspaces.is_empty() {
        for num in 1..=6u8 {
            let btn = Button::with_label(&num.to_string());
            btn.add_css_class("ws-btn");
            btn.connect_clicked(move |_| {
                let _ = sway::focus_workspace(&SystemRunner, num);
            });
            ws_box.append(&btn);
        }
        return;
    }

    for ws in workspaces {
        let btn = Button::with_label(&ws.name);
        btn.add_css_class("ws-btn");
        if ws.focused {
            btn.add_css_class("ws-active");
        }
        if ws.urgent {
            btn.add_css_class("ws-urgent");
        }
        let num = ws.num;
        btn.connect_clicked(move |_| {
            let _ = sway::focus_workspace(&SystemRunner, num);
        });
        ws_box.append(&btn);
    }
}

fn refresh_wifi(wifi_btn: &Button, wifi_img: &Image) {
    let runner = SystemRunner;
    let (icon, tip) = match wifi::is_enabled(&runner) {
        Ok(false) => (
            "network-wireless-offline-symbolic",
            "Wi-Fi: Off".to_string(),
        ),
        Ok(true) => match wifi::list_networks(&runner)
            .ok()
            .and_then(|nets| nets.into_iter().find(|n| n.active))
        {
            Some(n) => {
                let icon = match n.signal {
                    75..=100 => "network-wireless-signal-excellent-symbolic",
                    50..=74 => "network-wireless-signal-good-symbolic",
                    25..=49 => "network-wireless-signal-ok-symbolic",
                    _ => "network-wireless-signal-weak-symbolic",
                };
                (icon, format!("Wi-Fi: {} ({}%)", n.ssid, n.signal))
            }
            None => (
                "network-wireless-signal-none-symbolic",
                "Wi-Fi: Disconnected".to_string(),
            ),
        },
        Err(_) => (
            "network-wireless-offline-symbolic",
            "Wi-Fi: Unavailable".to_string(),
        ),
    };
    wifi_img.set_icon_name(Some(icon));
    wifi_btn.set_tooltip_text(Some(&tip));
}

fn battery_icon_name(capacity: u8, charging: bool) -> &'static str {
    let rounded = ((capacity.min(100) + 5) / 10) * 10;
    match (rounded, charging) {
        (100, true) => "battery-level-100-charged-symbolic",
        (100, false) => "battery-level-100-symbolic",
        (90, true) => "battery-level-90-charging-symbolic",
        (90, false) => "battery-level-90-symbolic",
        (80, true) => "battery-level-80-charging-symbolic",
        (80, false) => "battery-level-80-symbolic",
        (70, true) => "battery-level-70-charging-symbolic",
        (70, false) => "battery-level-70-symbolic",
        (60, true) => "battery-level-60-charging-symbolic",
        (60, false) => "battery-level-60-symbolic",
        (50, true) => "battery-level-50-charging-symbolic",
        (50, false) => "battery-level-50-symbolic",
        (40, true) => "battery-level-40-charging-symbolic",
        (40, false) => "battery-level-40-symbolic",
        (30, true) => "battery-level-30-charging-symbolic",
        (30, false) => "battery-level-30-symbolic",
        (20, true) => "battery-level-20-charging-symbolic",
        (20, false) => "battery-level-20-symbolic",
        (10, true) => "battery-level-10-charging-symbolic",
        (10, false) => "battery-level-10-symbolic",
        (_, true) => "battery-level-0-charging-symbolic",
        (_, false) => "battery-level-0-symbolic",
    }
}

#[allow(clippy::too_many_arguments)]
fn refresh_system_stats(
    ram_btn: &Button,
    ram_bar: &ProgressBar,
    ram_lbl: &Label,
    vol_btn: &Button,
    vol_img: &Image,
    bat_btn: &Button,
    bat_img: &Image,
    bat_lbl: &Label,
) {
    if let Ok(m) = memory::read_default() {
        ram_bar.set_fraction(f64::from(m.percent) / 100.0);
        ram_bar.remove_css_class("ram-warn");
        ram_bar.remove_css_class("ram-crit");
        if m.percent >= 90 {
            ram_bar.add_css_class("ram-crit");
        } else if m.percent >= 75 {
            ram_bar.add_css_class("ram-warn");
        }
        ram_lbl.set_text(&format!("{}%", m.percent));
        ram_btn.set_tooltip_text(Some(&format!(
            "RAM: {} / {} MiB ({}%) — Click for top",
            m.used_mb, m.total_mb, m.percent
        )));
    }

    let (v_icon, v_tip) = match audio::get_state(&SystemRunner) {
        Ok(s) if s.muted => ("audio-volume-muted-symbolic", "Volume: Muted".to_string()),
        Ok(s) => {
            let icon = match s.volume_percent {
                67..=100 => "audio-volume-high-symbolic",
                33..=66 => "audio-volume-medium-symbolic",
                _ => "audio-volume-low-symbolic",
            };
            (icon, format!("Volume: {}%", s.volume_percent))
        }
        Err(_) => ("audio-volume-muted-symbolic", "Volume: --".to_string()),
    };
    vol_img.set_icon_name(Some(v_icon));
    vol_btn.set_tooltip_text(Some(&v_tip));

    match battery::read_default() {
        Ok(b) => {
            let charging = matches!(
                b.status,
                battery::BatteryStatus::Charging | battery::BatteryStatus::Full
            );
            bat_img.set_icon_name(Some(battery_icon_name(b.capacity, charging)));
            bat_lbl.set_text(&format!("{}%", b.capacity));
            let state = match b.status {
                battery::BatteryStatus::Charging => "Charging",
                battery::BatteryStatus::Full => "Full",
                battery::BatteryStatus::NotCharging => "Plugged in",
                _ => "Discharging",
            };
            bat_btn.set_tooltip_text(Some(&format!("Battery: {}% ({state})", b.capacity)));
        }
        Err(_) => {
            bat_img.set_icon_name(Some("ac-adapter-symbolic"));
            bat_lbl.set_text("AC");
            bat_btn.set_tooltip_text(Some("Power: AC"));
        }
    }
}
