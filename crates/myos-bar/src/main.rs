use std::cell::RefCell;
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
        // minios_css_watch: live hot-reload when minios-theme atomically swaps style.css
        let watch_path = path.clone();
        let watch_provider = provider.clone();
        let last_mtime = std::cell::Cell::new(
            std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok(),
        );
        gtk4::glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
            let cur = std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok();
            if cur.is_some() && cur != last_mtime.get() {
                last_mtime.set(cur);
                watch_provider.load_from_path(&watch_path);
            }
            gtk4::glib::ControlFlow::Continue
        });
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
    img.set_pixel_size(15);
    let lbl = Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    row.append(&img);
    row.append(&lbl);
    btn.set_child(Some(&row));
    btn
}

fn build_power_menu_button() -> MenuButton {
    let popover = Popover::new();
    popover.add_css_class("bar-power-popover");
    popover.set_has_arrow(false);
    popover.set_offset(0, 6);

    let menu = GtkBox::new(Orientation::Vertical, 4);
    menu.add_css_class("bar-power-menu");
    menu.set_size_request(196, -1);

    let sleep_btn = power_menu_item("weather-clear-night-symbolic", "Sleep", None);
    let reboot_btn = power_menu_item("view-refresh-symbolic", "Reboot…", None);
    let shutdown_btn = power_menu_item("system-shutdown-symbolic", "Shut Down…", Some("danger"));
    let sep = Separator::new(Orientation::Horizontal);
    sep.add_css_class("bar-power-sep");
    let ctrl_btn = power_menu_item("preferences-system-symbolic", "Control Center", None);

    let p1 = popover.clone();
    sleep_btn.connect_clicked(move |_| {
        p1.popdown();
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
    let p4 = popover.clone();
    ctrl_btn.connect_clicked(move |_| {
        p4.popdown();
        toggle_control_center();
    });

    menu.append(&sleep_btn);
    menu.append(&reboot_btn);
    menu.append(&shutdown_btn);
    menu.append(&sep);
    menu.append(&ctrl_btn);
    popover.set_child(Some(&menu));

    let btn = MenuButton::new();
    btn.set_icon_name("system-shutdown-symbolic");
    btn.set_tooltip_text(Some("Power Menu"));
    btn.add_css_class("bar-icon-btn");
    btn.add_css_class("bar-power-btn");
    btn.set_popover(Some(&popover));
    btn
}

fn bar_sep() -> Separator {
    let sep = Separator::new(Orientation::Vertical);
    sep.add_css_class("bar-sep");
    sep
}

fn icon_button(icon_name: &str, tooltip: &str) -> (Button, Image) {
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(15);
    let btn = Button::new();
    btn.set_child(Some(&img));
    btn.set_tooltip_text(Some(tooltip));
    btn.add_css_class("bar-icon-btn");
    btn.connect_clicked(|_| toggle_control_center());
    (btn, img)
}

fn build_brand_wordmark() -> GtkBox {
    let bx = GtkBox::new(Orientation::Horizontal, 0);
    bx.set_valign(Align::Center);
    let mini = Label::new(Some("mini"));
    mini.add_css_class("brand-mini");
    let os = Label::new(Some("OS"));
    os.add_css_class("brand-os");
    bx.append(&mini);
    bx.append(&os);
    bx
}


fn find_enclosing_object(bytes: &[u8], pos: usize) -> Option<&[u8]> {
    let mut depth = 0i32;
    let mut start = None;
    for i in (0..=pos).rev() {
        match bytes[i] {
            b'}' => depth += 1,
            b'{' => {
                if depth == 0 {
                    start = Some(i);
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    let s = start?;
    let mut depth = 0i32;
    for (offset, &b) in bytes[s..].iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&bytes[s..=s + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

fn app_label_from_tree(json: &str) -> Option<String> {
    let compact: String = json.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = compact.as_bytes();
    for (idx, _) in compact.match_indices(r#""focused":true"#) {
        let Some(obj_bytes) = find_enclosing_object(bytes, idx) else { continue; };
        let Ok(obj) = std::str::from_utf8(obj_bytes) else { continue; };
        let raw = obj
            .split_once(r#""app_id":""#)
            .and_then(|(_, t)| t.split('"').next())
            .filter(|v| !v.is_empty())
            .or_else(|| {
                obj.split_once(r#""class":""#)
                    .and_then(|(_, t)| t.split('"').next())
                    .filter(|v| !v.is_empty())
            });
        if let Some(raw) = raw {
            let raw_low = raw.to_lowercase();
            let label = match raw_low.as_str() {
                s if s.contains("minios-monitor") => "Monitor",
                s if s.contains("foot") => "Terminal",
                s if s.contains("firefox") => "Firefox",
                s if s.contains("pcmanfm") => "Files",
                other => other,
            };
            return Some(label.to_string());
        }
    }
    None
}

fn focused_app_label() -> Option<String> {
    let out = std::process::Command::new("swaymsg")
        .args(["-t", "get_tree"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    app_label_from_tree(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(test)]
mod win_ctrl_tests {
    use super::app_label_from_tree;

    #[test]
    fn finds_focused_app_across_nested_rects() {
        let tree = r#"{"nodes":[{"app_id":"pcmanfm","rect":{"x":0,"y":0},"focused":true}]}"#;
        assert_eq!(app_label_from_tree(tree).as_deref(), Some("Files"));
    }
}

fn build_ui(app: &Application) {
    load_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Bar")
        .default_height(32)
        .build();
    window.add_css_class("bar-window");

    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_exclusive_zone(32);

    let root = CenterBox::new();
    root.add_css_class("bar-root");

    // === Left: miniOS Wordmark | Version ===
    let left = GtkBox::new(Orientation::Horizontal, 4);
    left.set_valign(Align::Center);

    let apps_btn = Button::new();
    apps_btn.set_child(Some(&build_brand_wordmark()));
    apps_btn.set_tooltip_text(Some("MiniOS Home (⌘0)"));
    apps_btn.add_css_class("bar-brand-btn");
    apps_btn.connect_clicked(|_| spawn_reaped("swaymsg", &["workspace", "number", "0"], false));

    let ver_lbl = Label::new(Some(VERSION_LABEL));
    ver_lbl.add_css_class("bar-ver-text");
    ver_lbl.set_valign(Align::Center);

    left.append(&apps_btn);
    left.append(&bar_sep());
    left.append(&ver_lbl);

    // Compact window controls (shown only when an app window is focused)
    let win_ctrl = GtkBox::new(Orientation::Horizontal, 4);
    win_ctrl.set_valign(Align::Center);
    win_ctrl.add_css_class("bar-win-ctrl");
    win_ctrl.append(&bar_sep());

    let win_app_lbl = Label::new(None);
    win_app_lbl.add_css_class("bar-win-title");
    win_app_lbl.set_valign(Align::Center);

    let min_btn = Button::with_label("−");
    min_btn.add_css_class("bar-win-btn");
    min_btn.set_tooltip_text(Some("Minimize window"));
    min_btn.connect_clicked(|_| spawn_reaped("swaymsg", &["workspace", "number", "9"], false));

    let close_btn = Button::with_label("×");
    close_btn.add_css_class("bar-win-btn");
    close_btn.add_css_class("bar-win-close");
    close_btn.set_tooltip_text(Some("Close window"));
    close_btn.connect_clicked(|_| spawn_reaped("swaymsg", &["kill"], false));

    win_ctrl.append(&win_app_lbl);
    win_ctrl.append(&min_btn);
    win_ctrl.append(&close_btn);
    win_ctrl.set_visible(false);

    let wc_ref = win_ctrl.clone();
    let wl_ref = win_app_lbl.clone();
    let refresh_wc = move || {
        match focused_app_label() {
            Some(name) => {
                wl_ref.set_text(&name);
                wc_ref.set_visible(true);
            }
            None => wc_ref.set_visible(false),
        }
        glib::ControlFlow::Continue
    };
    let _ = refresh_wc();
    glib::timeout_add_local(std::time::Duration::from_millis(400), refresh_wc);

    // === Center: Clock ===
    let clock_label = Label::new(Some("--:--"));
    clock_label.add_css_class("bar-clock");
    clock_label.set_valign(Align::Center);

    // === Right: RAM | Input · Wi-Fi · Volume · Battery | Power ===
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
    ram_btn.connect_clicked(|_| spawn_reaped("foot", &["-e", "top"], false));

    let lang_cache: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let lang_lbl = Label::new(Some("EN"));
    lang_lbl.add_css_class("bar-lang-text");
    let lang_btn = Button::new();
    lang_btn.set_child(Some(&lang_lbl));
    lang_btn.set_tooltip_text(Some("Keyboard Layout (Caps Lock / Click to switch)"));
    lang_btn.add_css_class("bar-lang-btn");
    let lang_lbl_click = lang_lbl.clone();
    let lang_cache_click = Rc::clone(&lang_cache);
    lang_btn.connect_clicked(move |_| {
        let _ = sway::switch_keyboard_layout_next(&SystemRunner);
        refresh_layout(&lang_lbl_click, &lang_cache_click);
    });

    let (wifi_btn, wifi_img) = icon_button("network-wireless-signal-none-symbolic", "Wi-Fi");
    let (vol_btn, vol_img) = icon_button("audio-volume-medium-symbolic", "Volume");

    let bat_box = GtkBox::new(Orientation::Horizontal, 4);
    let bat_img = Image::from_icon_name("battery-missing-symbolic");
    bat_img.set_pixel_size(15);
    let bat_lbl = Label::new(Some("--%"));
    bat_lbl.add_css_class("bar-bat-text");
    bat_box.append(&bat_img);
    bat_box.append(&bat_lbl);
    let bat_btn = Button::new();
    bat_btn.set_child(Some(&bat_box));
    bat_btn.set_tooltip_text(Some("Battery"));
    bat_btn.add_css_class("bar-icon-btn");
    bat_btn.connect_clicked(|_| toggle_control_center());

    let pwr_btn = build_power_menu_button();

    right.append(&ram_btn);
    right.append(&bar_sep());
    right.append(&lang_btn);
    right.append(&wifi_btn);
    right.append(&vol_btn);
    right.append(&bat_btn);
    right.append(&bar_sep());
    right.append(&pwr_btn);

    root.set_start_widget(Some(&left));
    root.set_center_widget(Some(&clock_label));
    right.append(&win_ctrl);
    root.set_end_widget(Some(&right));
    window.set_child(Some(&root));

    refresh_clock(&clock_label);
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

    let sub_cell: Rc<RefCell<Option<gio::Subprocess>>> = Rc::new(RefCell::new(None));
    let sub_kill = Rc::clone(&sub_cell);
    window.connect_destroy(move |_| {
        if let Some(sub) = sub_kill.borrow_mut().take() {
            sub.force_exit();
        }
    });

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

    window.present();
}

fn refresh_clock(label: &Label) {
    if let Ok(now) = glib::DateTime::now_local() {
        if let Ok(text) = now.format("%a %d %b  ·  %H:%M") {
            label.set_text(&text);
        }
    }
}

fn refresh_layout(label: &Label, cache: &RefCell<String>) {
    if let Ok(code) = sway::get_keyboard_layout(&SystemRunner) {
        if *cache.borrow() != code {
            label.set_text(&code);
            *cache.borrow_mut() = code;
        }
    }
}

fn refresh_wifi(wifi_btn: &Button, wifi_img: &Image) {
    let runner = SystemRunner;
    let (icon, tip) = match wifi::is_enabled(&runner) {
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
