use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib, Box as GtkBox, Image, Label, MenuButton};
use myos_core::{audio, battery, sway, wifi, SystemRunner};

use crate::control_popover;

fn friendly_app_name(app_id: &str, title: &str) -> String {
    let id = app_id.trim().to_ascii_lowercase();
    let tl = title.trim().to_ascii_lowercase();
    match id.as_str() {
        "firefox-esr" | "firefox" | "org.mozilla.firefox" => "Firefox".to_string(),
        "pcmanfm" => "Files".to_string(),
        "dev.minos.settings" | "myos-settings" => "Settings".to_string(),
        "foot" | "dev.minos.term" | "myos-term" => {
            if tl.contains("top") || tl.contains("btop") || tl.contains("htop") {
                "Monitor".to_string()
            } else {
                "Terminal".to_string()
            }
        }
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

pub(crate) fn refresh_clock(label: &Label) {
    if let Ok(now) = glib::DateTime::now_local()
        && let Ok(text) = now.format("%a %d %b  ·  %H:%M") {
            label.set_text(&text);
        }
}

pub(crate) fn refresh_focused_app_async(app_lbl: &Label, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let lbl = app_lbl.clone();
    let flag = Rc::clone(busy);
    glib::spawn_future_local(async move {
        if let Ok(name) = gio::spawn_blocking(focused_app_name).await
            && lbl.text().as_str() != name { lbl.set_text(&name); }
        flag.set(false);
    });
}

fn query_layout_code() -> Option<String> {
    if std::env::var_os("SWAYSOCK").is_none() {
        let out = Command::new("minios-layout").arg("get").output().ok()?;
        let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return (code == "EN" || code == "TH").then_some(code);
    }
    sway::get_keyboard_layout(&SystemRunner).ok()
}

pub(crate) fn refresh_layout(label: &Label, cache: &Rc<RefCell<String>>) {
    let lbl = label.clone();
    let c = Rc::clone(cache);
    glib::spawn_future_local(async move {
        if let Ok(Some(code)) = gio::spawn_blocking(query_layout_code).await
            && *c.borrow() != code
        {
            lbl.set_text(&code);
            *c.borrow_mut() = code;
        }
    });
}

pub(crate) fn toggle_layout_async(label: &Label, cache: &Rc<RefCell<String>>) {
    let lbl = label.clone();
    let c = Rc::clone(cache);
    glib::spawn_future_local(async move {
        let res = gio::spawn_blocking(|| {
            if std::env::var_os("SWAYSOCK").is_some() {
                let _ = sway::switch_keyboard_layout_next(&SystemRunner);
                return sway::get_keyboard_layout(&SystemRunner).ok();
            }
            let out = Command::new("minios-layout").arg("toggle").output().ok()?;
            let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
            (code == "EN" || code == "TH").then_some(code)
        }).await;
        if let Ok(Some(code)) = res && *c.borrow() != code {
            lbl.set_text(&code);
            *c.borrow_mut() = code;
        }
    });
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

pub(crate) fn refresh_wifi_async(wifi_btn: &MenuButton, wifi_img: &Image, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let btn = wifi_btn.clone();
    let img = wifi_img.clone();
    let flag = Rc::clone(busy);
    glib::spawn_future_local(async move {
        if let Ok((icon, tip)) = gio::spawn_blocking(query_wifi_state).await {
            img.set_icon_name(Some(icon));
            if !btn.popover().is_some_and(|p| p.is_visible()) {
                btn.set_tooltip_text(Some(&tip));
            }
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

struct SystemStatsSnapshot {
    vol_icon: &'static str,
    vol_tip: String,
    bat_icon: &'static str,
    bat_text: String,
    bat_tip: String,
}

fn query_system_stats() -> SystemStatsSnapshot {
    let (vol_icon, vol_tip) = match audio::get_state(&SystemRunner) {
        Ok(s) if s.muted => (
            control_popover::volume_icon_name(s.volume_percent, true),
            "Volume: Muted".to_string(),
        ),
        Ok(s) => (
            control_popover::volume_icon_name(s.volume_percent, false),
            format!("Volume: {}%", s.volume_percent),
        ),
        Err(_) => ("audio-volume-muted-symbolic", "Volume: --".to_string()),
    };

    let (bat_icon, bat_text, bat_tip) = match battery::read_default() {
        Ok(b) => {
            let charging = matches!(
                b.status,
                battery::BatteryStatus::Charging | battery::BatteryStatus::Full
            );
            let state = match b.status {
                battery::BatteryStatus::Charging => "Charging",
                battery::BatteryStatus::Full => "Full",
                battery::BatteryStatus::NotCharging => "Plugged in",
                _ => "Discharging",
            };
            (
                battery_icon_name(b.capacity, charging),
                format!("{}%", b.capacity),
                format!("Battery: {}% ({state})", b.capacity),
            )
        }
        Err(_) => (
            "ac-adapter-symbolic",
            "AC".to_string(),
            "Power: AC".to_string(),
        ),
    };

    SystemStatsSnapshot {
        vol_icon,
        vol_tip,
        bat_icon,
        bat_text,
        bat_tip,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn refresh_system_stats_async(
    vol_btn: &MenuButton,
    vol_img: &Image,
    bat_box: &GtkBox,
    bat_img: &Image,
    bat_lbl: &Label,
    busy: &Rc<Cell<bool>>,
) {
    if busy.replace(true) {
        return;
    }
    let (vb, vi, bb, bi, bl, flag) = (
        vol_btn.clone(),
        vol_img.clone(),
        bat_box.clone(),
        bat_img.clone(),
        bat_lbl.clone(),
        Rc::clone(busy),
    );
    glib::spawn_future_local(async move {
        if let Ok(snap) = gio::spawn_blocking(query_system_stats).await {
            vi.set_icon_name(Some(snap.vol_icon));
            if !vb.popover().is_some_and(|p| p.is_visible()) {
                vb.set_tooltip_text(Some(&snap.vol_tip));
            }
            bi.set_icon_name(Some(snap.bat_icon));
            if bl.text().as_str() != snap.bat_text {
                bl.set_text(&snap.bat_text);
            }
            bb.set_tooltip_text(Some(&snap.bat_tip));
        }
        flag.set(false);
    });
}



#[cfg(test)]
mod tests {
    use super::{battery_icon_name, friendly_app_name};

    #[test]
    fn maps_known_app_ids() {
        assert_eq!(friendly_app_name("foot", "htop"), "Monitor");
        assert_eq!(friendly_app_name("pcmanfm", "popsuke"), "Files");
        assert_eq!(friendly_app_name("foot", "~"), "Terminal");
        assert_eq!(friendly_app_name("firefox-esr", "New Tab"), "Firefox");
        assert_eq!(friendly_app_name("", ""), "Desktop");
    }

    #[test]
    fn maps_battery_icon_levels() {
        assert_eq!(battery_icon_name(100, true), "battery-level-100-charged-symbolic");
        assert_eq!(battery_icon_name(100, false), "battery-level-100-symbolic");
        assert_eq!(battery_icon_name(84, false), "battery-level-80-symbolic");
        assert_eq!(battery_icon_name(86, true), "battery-level-90-charging-symbolic");
        assert_eq!(battery_icon_name(0, false), "battery-level-0-symbolic");
    }
}
