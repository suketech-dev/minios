use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CenterBox, CssProvider, Image,
    Label, MenuButton, Orientation, Popover, ProgressBar, Separator,
};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use myos_core::power::{self, PowerAction};
use myos_core::{audio, battery, memory, sway, wifi, SystemRunner};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");
const VERSION_LABEL: &str = concat!("v", env!("CARGO_PKG_VERSION"));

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

    if let Some(ref path) = user_css {
        if path.exists() {
            provider.load_from_path(path);
        } else {
            #[allow(deprecated)]
            provider.load_from_data(FALLBACK_CSS);
        }
        // minios_css_watch: event-driven hot-reload via gio::FileMonitor
        let watch_path = path.clone();
        let watch_provider = provider.clone();
        let last_mtime = std::cell::Cell::new(
            std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok(),
        );
        let gfile = gtk4::gio::File::for_path(&watch_path);
        if let Ok(monitor) = gfile.monitor_file(
            gtk4::gio::FileMonitorFlags::NONE,
            gtk4::gio::Cancellable::NONE,
        ) {
            monitor.connect_changed(move |_, _, _, _| {
                let cur = std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok();
                if cur.is_some() && cur != last_mtime.get() {
                    last_mtime.set(cur);
                    watch_provider.load_from_path(&watch_path);
                }
            });
            thread_local! {
                static CSS_MONITOR: std::cell::RefCell<Option<gtk4::gio::FileMonitor>> =
                    const { std::cell::RefCell::new(None) };
            }
            CSS_MONITOR.with(|slot| *slot.borrow_mut() = Some(monitor));
        }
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

fn spawn_reaped(program: &str, args: &[&str], cairo: bool) {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if cairo {
        cmd.env("GSK_RENDERER", "cairo");
    }
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn toggle_control_center() {
    let closed = Command::new("pkill")
        .args(["-x", "myos-control"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !closed {
        spawn_reaped("myos-control", &[], true);
    }
}

fn open_control_modal(mode: &str) {
    let mode = mode.to_string();
    std::thread::spawn(move || {
        let was_running = Command::new("pkill")
            .args(["-x", "myos-control"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if was_running {
            std::thread::sleep(Duration::from_millis(150));
        }
        if let Ok(mut child) = Command::new("myos-control")
            .env("GSK_RENDERER", "cairo")
            .env("MINIOS_PREVIEW_MODAL", &mode)
            .env("MINIOS_MODAL_ONLY", "1")
            .spawn()
        {
            let _ = child.wait();
        }
    });
}

fn power_menu_item(icon_name: &str, label: &str, extra_class: Option<&str>) -> Button {
    let btn = Button::new();
    btn.add_css_class("bar-power-item");
    if let Some(cls) = extra_class {
        btn.add_css_class(cls);
    }
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.set_valign(Align::Center);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(16);
    let lbl = Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    row.append(&img);
    row.append(&lbl);
    btn.set_child(Some(&row));
    btn
}

fn build_system_menu_button() -> MenuButton {
    let popover = Popover::new();
    popover.add_css_class("bar-power-popover");
    popover.set_has_arrow(false);
    popover.set_offset(0, 6);

    let menu = GtkBox::new(Orientation::Vertical, 4);
    menu.add_css_class("bar-power-menu");
    menu.set_size_request(204, -1);

    let hdr = Label::new(Some(&format!("MiniOS  {VERSION_LABEL}")));
    hdr.add_css_class("bar-menu-header");
    hdr.set_xalign(0.0);

    let sep1 = Separator::new(Orientation::Horizontal);
    sep1.add_css_class("bar-power-sep");

    let about_btn = power_menu_item("minios-logo-symbolic", "About MiniOS", None);
    let ctrl_btn = power_menu_item("control-symbolic", "Control Center", None);
    let home_btn = power_menu_item("go-home-symbolic", "Show Desktop", None);

    let sep2 = Separator::new(Orientation::Horizontal);
    sep2.add_css_class("bar-power-sep");

    let lock_btn = power_menu_item("system-lock-screen-symbolic", "Lock Screen", None);
    let sleep_btn = power_menu_item("sleep-symbolic", "Sleep", None);
    let reboot_btn = power_menu_item("view-refresh-symbolic", "Reboot…", None);
    let shutdown_btn = power_menu_item("system-shutdown-symbolic", "Shut Down…", Some("danger"));

    let pa = popover.clone();
    about_btn.connect_clicked(move |_| {
        pa.popdown();
        glib::timeout_add_local_once(Duration::from_millis(40), show_about_dialog);
    });
    let p0 = popover.clone();
    ctrl_btn.connect_clicked(move |_| {
        p0.popdown();
        toggle_control_center();
    });
    let ph = popover.clone();
    home_btn.connect_clicked(move |_| {
        ph.popdown();
        if std::env::var_os("SWAYSOCK").is_some() {
            spawn_reaped("swaymsg", &["workspace", "number", "0"], false);
        } else {
            spawn_reaped("wlrctl", &["toplevel", "minimize"], false);
        }
    });
    let pl = popover.clone();
    lock_btn.connect_clicked(move |_| {
        pl.popdown();
        spawn_reaped("minios-lock", &[], false);
    });
    let p1 = popover.clone();
    sleep_btn.connect_clicked(move |_| {
        p1.popdown();
        let _ = std::process::Command::new("minios-lock").arg("--daemonize").status();
        let _ = power::execute(&SystemRunner, PowerAction::Suspend);
    });
    let p2 = popover.clone();
    reboot_btn.connect_clicked(move |_| {
        p2.popdown();
        open_control_modal("reboot");
    });
    let p3 = popover.clone();
    shutdown_btn.connect_clicked(move |_| {
        p3.popdown();
        open_control_modal("shutdown");
    });

    menu.append(&hdr);
    menu.append(&sep1);
    menu.append(&about_btn);
    menu.append(&ctrl_btn);
    menu.append(&home_btn);
    menu.append(&sep2);
    menu.append(&lock_btn);
    menu.append(&sleep_btn);
    menu.append(&reboot_btn);
    menu.append(&shutdown_btn);
    popover.set_child(Some(&menu));

    let btn = MenuButton::new();
    let logo_img = Image::from_icon_name("minios-logo-symbolic");
    logo_img.set_pixel_size(18);
    logo_img.add_css_class("bar-logo-img");
    btn.set_property("child", logo_img);
    btn.set_tooltip_text(Some("MiniOS Menu"));
    btn.add_css_class("bar-brand-btn");
    btn.add_css_class("bar-sys-menu-btn");
    btn.set_popover(Some(&popover));
    btn
}

fn friendly_app_name(app_id: &str, title: &str) -> String {
    let id = app_id.trim().to_ascii_lowercase();
    let tl = title.trim().to_ascii_lowercase();
    match id.as_str() {
        "firefox-esr" | "firefox" | "org.mozilla.firefox" => "Firefox".to_string(),
        "pcmanfm" => "Files".to_string(),
        "minios-monitor" => "System Monitor".to_string(),
        "foot" => {
            if tl.contains("top") || tl.contains("btop") || tl.contains("htop") {
                "Monitor".to_string()
            } else {
                "Terminal".to_string()
            }
        }
        "myos-control" => "Control Center".to_string(),
        "xdg-desktop-portal-gtk" => "File Picker".to_string(),
        "myos-home" | "" => "Desktop".to_string(),
        _ => {
            let base = app_id.rsplit('.').next().unwrap_or(app_id).trim();
            let mut chars = base.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => "Desktop".to_string(),
            }
        }
    }
}

fn focused_app_name() -> String {
    let Ok(out) = std::process::Command::new("wlrctl")
        .args(["toplevel", "list"])
        .output()
    else {
        return "Desktop".to_string();
    };
    if !out.status.success() {
        return "Desktop".to_string();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut seen: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some((raw_id, raw_title)) = line.split_once(':') else {
            continue;
        };
        let app_id = raw_id.trim();
        if app_id.is_empty() || seen.iter().any(|s| s == app_id) {
            continue;
        }
        seen.push(app_id.to_string());
        let ok = std::process::Command::new("wlrctl")
            .args(["toplevel", "find", &format!("app_id:{app_id}"), "state:focused"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return friendly_app_name(app_id, raw_title);
        }
    }
    "Desktop".to_string()
}

fn bar_sep() -> Separator {
    let sep = Separator::new(Orientation::Vertical);
    sep.add_css_class("bar-sep");
    sep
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

    let root = CenterBox::new();
    root.add_css_class("bar-root");

    // === Left: miniOS System Menu + Focused App Name (macOS style) ===
    let left = GtkBox::new(Orientation::Horizontal, 8);
    left.set_valign(Align::Center);

    let sys_menu_btn = build_system_menu_button();
    let app_lbl = Label::new(Some("Desktop"));
    app_lbl.add_css_class("bar-app-name");
    app_lbl.set_valign(Align::Center);

    left.append(&sys_menu_btn);
    left.append(&app_lbl);

    // === Clock (far right, macOS style) ===
    let clock_label = Label::new(Some("--:--"));
    clock_label.add_css_class("bar-clock");
    clock_label.set_valign(Align::Center);
    let clock_btn = Button::new();
    clock_btn.set_child(Some(&clock_label));
    clock_btn.set_tooltip_text(Some("Control Center (⌘C)"));
    clock_btn.add_css_class("bar-clock-btn");
    clock_btn.connect_clicked(|_| toggle_control_center());

    // === Right: RAM | Input · Wi-Fi · Volume · Battery · Control Center | Date & Clock ===
    let right = GtkBox::new(Orientation::Horizontal, 4);
    right.set_valign(Align::Center);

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
    ram_btn.connect_clicked(|_| spawn_reaped("foot", &["-a", "minios-monitor", "-T", "System Monitor", "-e", "top"], false));

    let lang_cache: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let lang_lbl = Label::new(Some("EN"));
    lang_lbl.add_css_class("bar-lang-text");
    let lang_btn = Button::new();
    lang_btn.set_child(Some(&lang_lbl));
    lang_btn.set_tooltip_text(Some("Keyboard Layout (Click or ⌘Space)"));
    lang_btn.add_css_class("bar-lang-btn");
    let lang_lbl_click = lang_lbl.clone();
    let lang_cache_click = Rc::clone(&lang_cache);
    lang_btn.connect_clicked(move |_| {
        if std::env::var_os("SWAYSOCK").is_some() {
            let _ = sway::switch_keyboard_layout_next(&SystemRunner);
            refresh_layout(&lang_lbl_click, &lang_cache_click);
        } else if let Ok(out) = Command::new("minios-layout").arg("toggle").output() {
            let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if code == "EN" || code == "TH" {
                lang_lbl_click.set_text(&code);
                *lang_cache_click.borrow_mut() = code;
            }
        }
    });

    let (wifi_btn, wifi_img) = icon_button("network-wireless-signal-none-symbolic", "Wi-Fi");
    let (vol_btn, vol_img) = icon_button("audio-volume-medium-symbolic", "Volume");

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

    let (ctrl_btn, _ctrl_img) = icon_button("control-symbolic", "Control Center (⌘C)");

    right.append(&ram_btn);
    right.append(&bar_sep());
    right.append(&lang_btn);
    right.append(&wifi_btn);
    right.append(&vol_btn);
    right.append(&bat_btn);
    right.append(&ctrl_btn);
    right.append(&bar_sep());
    right.append(&clock_btn);

    root.set_start_widget(Some(&left));
    root.set_end_widget(Some(&right));
    window.set_child(Some(&root));

    refresh_clock(&clock_label);
    refresh_layout(&lang_lbl, &lang_cache);
    refresh_system_stats(
        &ram_btn, &ram_bar, &ram_lbl, &vol_btn, &vol_img, &bat_btn, &bat_img, &bat_lbl,
    );
    let wifi_busy = Rc::new(Cell::new(false));
    refresh_wifi_async(&wifi_btn, &wifi_img, &wifi_busy);

    let clock_clone = clock_label.clone();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        refresh_clock(&clock_clone);
        glib::ControlFlow::Continue
    });

    let app_busy = Rc::new(Cell::new(false));
    refresh_focused_app_async(&app_lbl, &app_busy);
    let app_clone = app_lbl.clone();
    let app_busy_t = Rc::clone(&app_busy);
    glib::timeout_add_local(Duration::from_millis(800), move || {
        refresh_focused_app_async(&app_clone, &app_busy_t);
        glib::ControlFlow::Continue
    });

    glib::timeout_add_local(Duration::from_secs(3), move || {
        refresh_system_stats(
            &ram_btn, &ram_bar, &ram_lbl, &vol_btn, &vol_img, &bat_btn, &bat_img, &bat_lbl,
        );
        glib::ControlFlow::Continue
    });

    let wifi_busy_t = Rc::clone(&wifi_busy);
    glib::timeout_add_local(Duration::from_secs(15), move || {
        refresh_wifi_async(&wifi_btn, &wifi_img, &wifi_busy_t);
        glib::ControlFlow::Continue
    });

    let sub_cell: Rc<RefCell<Option<gio::Subprocess>>> = Rc::new(RefCell::new(None));
    let sub_kill = Rc::clone(&sub_cell);
    window.connect_destroy(move |_| {
        if let Some(sub) = sub_kill.borrow_mut().take() {
            sub.force_exit();
        }
    });

    if std::env::var_os("SWAYSOCK").is_some() {
    let lang_sub = lang_lbl.clone();
    let lang_cache_sub = Rc::clone(&lang_cache);
    glib::spawn_future_local(async move {
        let args = ["swaymsg", "-r", "-m", "-t", "subscribe", r#"["input"]"#].map(OsStr::new);
        let Ok(sub) = gio::Subprocess::newv(&args, gio::SubprocessFlags::STDOUT_PIPE) else {
            return;
        };
        *sub_cell.borrow_mut() = Some(sub.clone());
        let Some(out) = sub.stdout_pipe() else {
            return;
        };
        let input = gio::DataInputStream::new(&out);
        while let Ok(Some(_)) = input.read_line_utf8_future(glib::Priority::DEFAULT).await {
            refresh_layout(&lang_sub, &lang_cache_sub);
        }
    });
    }

    window.present();
}

fn refresh_clock(label: &Label) {
    if let Ok(now) = glib::DateTime::now_local() {
        if let Ok(text) = now.format("%a %d %b  ·  %H:%M") {
            label.set_text(&text);
        }
    }
}

fn refresh_focused_app_async(app_lbl: &Label, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let lbl = app_lbl.clone();
    let flag = Rc::clone(busy);
    glib::spawn_future_local(async move {
        if let Ok(name) = gio::spawn_blocking(focused_app_name).await {
            if lbl.text().as_str() != name { lbl.set_text(&name); }
        }
        flag.set(false);
    });
}

fn refresh_layout(label: &Label, cache: &RefCell<String>) {
    if std::env::var_os("SWAYSOCK").is_none() {
        if let Ok(out) = Command::new("minios-layout").arg("get").output() {
            let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if (code == "EN" || code == "TH") && *cache.borrow() != code {
                label.set_text(&code);
                *cache.borrow_mut() = code;
            }
        }
        return;
    }
    if let Ok(code) = sway::get_keyboard_layout(&SystemRunner) {
        if *cache.borrow() != code {
            label.set_text(&code);
            *cache.borrow_mut() = code;
        }
    }
}

fn query_wifi_state() -> (&'static str, String) {
    let runner = SystemRunner;
    match wifi::is_enabled(&runner) {
        Ok(false) => ("network-wireless-offline-symbolic", "Wi-Fi: Off".to_string()),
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
    }
}

fn refresh_wifi_async(wifi_btn: &Button, wifi_img: &Image, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let btn = wifi_btn.clone();
    let img = wifi_img.clone();
    let flag = Rc::clone(busy);
    glib::spawn_future_local(async move {
        if let Ok((icon, tip)) = gio::spawn_blocking(query_wifi_state).await {
            img.set_icon_name(Some(icon));
            btn.set_tooltip_text(Some(&tip));
        }
        flag.set(false);
    });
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

fn format_uptime(secs: u64) -> String {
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

fn show_about_dialog() {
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

#[cfg(test)]
mod tests {
    use super::{format_uptime, friendly_app_name};

    #[test]
    fn formats_uptime() {
        assert_eq!(format_uptime(90_060), "1d 1h 1m");
        assert_eq!(format_uptime(3_660), "1h 1m");
        assert_eq!(format_uptime(125), "2m");
    }

    #[test]
    fn maps_known_app_ids() {
        assert_eq!(friendly_app_name("minios-monitor", "top"), "System Monitor");
        assert_eq!(friendly_app_name("pcmanfm", "popsuke"), "Files");
        assert_eq!(friendly_app_name("foot", "~"), "Terminal");
        assert_eq!(friendly_app_name("firefox-esr", "New Tab"), "Firefox");
        assert_eq!(friendly_app_name("", ""), "Desktop");
    }
}
