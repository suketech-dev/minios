use std::fs;
use std::process::{Command, Stdio};

use gtk4::glib::Propagation;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Orientation, Switch};
use myos_core::battery::{self, BatteryStatus};
use myos_core::{SystemRunner, bluetooth, proc, wifi};

use crate::style::{make_card, make_info_row, make_page_title, make_row, make_section_title};

pub fn parse_millicelsius(raw: &str) -> Option<u32> {
    let val: u32 = raw.trim().parse().ok()?;
    (val > 0 && val < 150_000).then_some(val / 1000)
}

pub fn format_battery_status(status: BatteryStatus) -> &'static str {
    match status {
        BatteryStatus::Charging => "Charging",
        BatteryStatus::Discharging => "Discharging",
        BatteryStatus::Full => "Full",
        BatteryStatus::NotCharging => "Plugged In",
        BatteryStatus::Unknown => "Unknown",
    }
}

fn is_swayidle_running() -> bool {
    Command::new("pgrep")
        .args(["-x", "swayidle"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn set_swayidle(enable: bool) {
    let _ = Command::new("pkill").args(["-x", "swayidle"]).status();
    if enable {
        proc::spawn_detached(
            "swayidle",
            &[
                "-w", "timeout", "300", "brightnessctl -s set 0",
                "resume", "brightnessctl -r",
                "timeout", "600", "gtklock -d",
                "before-sleep", "gtklock -d",
            ], None);
    }
}

fn read_max_temp_c() -> Option<u32> {
    (0..6)
        .filter_map(|i| fs::read_to_string(format!("/sys/class/thermal/thermal_zone{i}/temp")).ok())
        .filter_map(|s| parse_millicelsius(&s))
        .max()
}

fn read_fan_rpm() -> Option<u32> {
    fs::read_to_string("/sys/devices/platform/applesmc.768/fan1_input")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
}

pub fn build_network_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 0);
    page.append(&make_page_title("Network & Bluetooth"));

    page.append(&make_section_title("Wi-Fi"));
    let wifi_card = make_card();
    let wifi_on = wifi::is_enabled(&SystemRunner).unwrap_or(false);
    let wifi_sw = Switch::new();
    wifi_sw.set_active(wifi_on);
    wifi_sw.set_valign(Align::Center);
    wifi_sw.connect_state_set(|_, active| {
        let _ = wifi::set_enabled(&SystemRunner, active);
        Propagation::Proceed
    });
    let ip = proc::cmd_out("hostname", &["-I"]).split_whitespace().next().map(str::to_string)
        .unwrap_or_else(|| "Disconnected".into());
    wifi_card.append(&make_row("Wi-Fi Radio", Some(&format!("IP: {ip}")), &wifi_sw));

    let nets = wifi::list_networks(&SystemRunner).unwrap_or_default();
    for net in nets.into_iter().take(6) {
        let label = if net.active { "Connected" } else { "Connect" };
        let btn = Button::with_label(label);
        btn.add_css_class("settings-pill-btn");
        if net.active { btn.add_css_class("active"); }
        let ssid = net.ssid.clone();
        btn.connect_clicked(move |b| {
            b.set_label("Connecting...");
            proc::spawn_detached("nmcli", &["device", "wifi", "connect", &ssid], None);
        });
        let sub = format!("{}% • {}", net.signal, if net.security.is_empty() { "Open" } else { &net.security });
        wifi_card.append(&make_row(&net.ssid, Some(&sub), &btn));
    }
    page.append(&wifi_card);

    page.append(&make_section_title("Bluetooth"));
    let bt_card = make_card();
    let (bt_on, devices) = bluetooth::probe();
    let bt_sw = Switch::new();
    bt_sw.set_active(bt_on);
    bt_sw.set_valign(Align::Center);
    bt_sw.connect_state_set(|_, active| {
        proc::spawn_detached("bluetoothctl", &["power", if active { "on" } else { "off" }], None);
        Propagation::Proceed
    });
    bt_card.append(&make_row("Bluetooth Radio", Some("Manage paired audio & input devices"), &bt_sw));

    if devices.is_empty() {
        bt_card.append(&make_info_row("Paired Devices", "None paired"));
    } else {
        for dev in devices.into_iter().take(5) {
            let btn = Button::with_label(if dev.connected { "Connected" } else { "Connect" });
            btn.add_css_class("settings-pill-btn");
            if dev.connected { btn.add_css_class("active"); }
            let mac_c = dev.mac.clone();
            btn.connect_clicked(move |b| {
                b.set_label("Connecting...");
                proc::spawn_detached("bluetoothctl", &["connect", &mac_c], None);
            });
            bt_card.append(&make_row(&dev.name, Some(&dev.mac), &btn));
        }
    }
    page.append(&bt_card);
    page
}

pub fn build_power_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 0);
    page.append(&make_page_title("Power & Lock"));

    page.append(&make_section_title("Battery & Thermals"));
    let bat_card = make_card();
    match battery::read_default() {
        Ok(b) => {
            let mut detail = format!("{}% • {}", b.capacity, format_battery_status(b.status));
            if let Some(mins) = b.time_remaining_mins {
                detail.push_str(&format!(" ({}h {}m)", mins / 60, mins % 60));
            }
            bat_card.append(&make_info_row("Battery", &detail));
        }
        Err(_) => bat_card.append(&make_info_row("Battery", "AC Power / Unavailable")),
    }
    if let Some(temp) = read_max_temp_c() {
        bat_card.append(&make_info_row("CPU Thermal", &format!("{temp}°C (thermald active)")));
    }
    if let Some(rpm) = read_fan_rpm() {
        bat_card.append(&make_info_row("MacBook Fan", &format!("{rpm} RPM (mbpfan active)")));
    }
    page.append(&bat_card);

    page.append(&make_section_title("Screen Idle & Auto-Lock"));
    let lock_card = make_card();
    let idle_sw = Switch::new();
    idle_sw.set_active(is_swayidle_running());
    idle_sw.set_valign(Align::Center);
    idle_sw.connect_state_set(|_, active| {
        set_swayidle(active);
        Propagation::Proceed
    });
    lock_card.append(&make_row(
        "Auto-Lock & Display Sleep",
        Some("Dim at 5m, lock with gtklock at 10m (live session)"),
        &idle_sw,
    ));
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let lock_btn = Button::with_label("Lock Now");
    lock_btn.add_css_class("settings-pill-btn");
    lock_btn.connect_clicked(|_| proc::spawn_detached("gtklock", &["-d"], None));
    let susp_btn = Button::with_label("Suspend");
    susp_btn.add_css_class("settings-pill-btn");
    susp_btn.connect_clicked(|_| proc::spawn_detached("systemctl", &["suspend"], None));
    actions.append(&lock_btn);
    actions.append(&susp_btn);
    lock_card.append(&make_row("Quick Session Actions", Some("Immediate lock or deep sleep"), &actions));
    page.append(&lock_card);
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_thermal_millicelsius() {
        assert_eq!(parse_millicelsius("54000\n"), Some(54));
        assert_eq!(parse_millicelsius("0"), None);
        assert_eq!(parse_millicelsius("bad"), None);
    }
}
