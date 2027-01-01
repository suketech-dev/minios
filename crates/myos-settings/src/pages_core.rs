use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use gtk4::glib::Propagation;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, Scale, Switch};
use myos_core::{SystemRunner, audio, brightness, memory};

use crate::style::{make_card, make_info_row, make_page_title, make_row, make_section_title};

fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn parse_scale_override(raw: &str) -> Option<f64> {
    let val: f64 = raw.trim().parse().ok()?;
    (0.5..=3.0).contains(&val).then_some(val)
}

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 { format!("{days}d {hours}h {mins}m") } else { format!("{hours}h {mins}m") }
}

fn scale_override_path() -> Option<PathBuf> {
    std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config/myos/hw-scale-override"))
}

fn read_scale_override() -> f64 {
    scale_override_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| parse_scale_override(&s))
        .unwrap_or(1.0)
}

fn apply_scale(scale: f64) {
    if let Some(p) = scale_override_path() {
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(p, format!("{scale:.2}\n"));
    }
    let _ = Command::new("minios-hw-profile")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

fn read_kbd_percent() -> Option<u8> {
    let cur: u32 = read_trimmed("/sys/class/leds/smc::kbd_backlight/brightness")?.parse().ok()?;
    let max: u32 = read_trimmed("/sys/class/leds/smc::kbd_backlight/max_brightness")?.parse().ok()?;
    (max > 0).then(|| ((cur * 100) / max).min(100) as u8)
}

fn make_slider_box(min: f64, max: f64, init: u8, on_change: impl Fn(u8) + 'static) -> GtkBox {
    let wrap = GtkBox::new(Orientation::Horizontal, 10);
    wrap.set_valign(Align::Center);
    let val_lbl = Label::new(Some(&format!("{init}%")));
    val_lbl.add_css_class("settings-value");
    val_lbl.set_width_chars(4);
    let scale = Scale::with_range(Orientation::Horizontal, min, max, 1.0);
    scale.set_draw_value(false);
    scale.set_width_request(180);
    scale.set_value(f64::from(init));
    let lbl_c = val_lbl.clone();
    scale.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(min, max) as u8;
        lbl_c.set_text(&format!("{pct}%"));
        on_change(pct);
    });
    wrap.append(&scale);
    wrap.append(&val_lbl);
    wrap
}

pub fn build_display_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 0);
    page.append(&make_page_title("Display & Appearance"));

    page.append(&make_section_title("Brightness"));
    let bl_card = make_card();
    let cur_bl = brightness::get_state(&SystemRunner).map(|b| b.percent).unwrap_or(50);
    let bl_ctrl = make_slider_box(5.0, 100.0, cur_bl, |pct| {
        let _ = brightness::set_percent(&SystemRunner, pct);
    });
    bl_card.append(&make_row("Screen Brightness", Some("MacBook internal panel"), &bl_ctrl));
    if let Some(kbd) = read_kbd_percent() {
        let kbd_ctrl = make_slider_box(0.0, 100.0, kbd, |pct| {
            let _ = Command::new("brightnessctl")
                .args(["-d", "smc::kbd_backlight", "set", &format!("{pct}%")])
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        });
        bl_card.append(&make_row("Keyboard Backlight", Some("smc::kbd_backlight"), &kbd_ctrl));
    }
    page.append(&bl_card);

    page.append(&make_section_title("Display Scale (HiDPI)"));
    let sc_card = make_card();
    let pills = GtkBox::new(Orientation::Horizontal, 6);
    let cur_scale = read_scale_override();
    let mut btns: Vec<(f64, Button)> = Vec::new();
    for val in [1.0, 1.25, 1.5, 2.0] {
        let b = Button::with_label(&format!("{val:.2}x").replace(".00x", ".0x"));
        b.add_css_class("settings-pill-btn");
        if (cur_scale - val).abs() < 0.05 { b.add_css_class("active"); }
        pills.append(&b);
        btns.push((val, b));
    }
    for (val, b) in &btns {
        let v = *val;
        let all: Vec<Button> = btns.iter().map(|(_, x)| x.clone()).collect();
        b.connect_clicked(move |clicked| {
            for other in &all { other.remove_css_class("active"); }
            clicked.add_css_class("active");
            apply_scale(v);
        });
    }
    sc_card.append(&make_row("UI Scale Factor", Some("Applied via minios-hw-profile"), &pills));
    page.append(&sc_card);

    page.append(&make_section_title("Appearance"));
    let ap_card = make_card();
    ap_card.append(&make_info_row("Theme", "Dark Glass (Fixed)"));
    ap_card.append(&make_info_row("Renderer", "GTK4 NGL (GPU)"));
    page.append(&ap_card);
    page
}

pub fn build_sound_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 0);
    page.append(&make_page_title("Sound"));
    let st = audio::get_state(&SystemRunner).unwrap_or(audio::AudioState { volume_percent: 50, muted: false });

    page.append(&make_section_title("Output Volume"));
    let vol_card = make_card();
    let vol_ctrl = make_slider_box(0.0, 100.0, st.volume_percent, |pct| {
        let _ = audio::set_volume(&SystemRunner, pct);
    });
    vol_card.append(&make_row("Master Volume", Some("PipeWire default sink"), &vol_ctrl));
    let mute_sw = Switch::new();
    mute_sw.set_active(st.muted);
    mute_sw.set_valign(Align::Center);
    mute_sw.connect_state_set(|_, active| {
        let _ = audio::set_mute(&SystemRunner, active);
        Propagation::Proceed
    });
    vol_card.append(&make_row("Mute Output", Some("Silence all desktop audio"), &mute_sw));
    page.append(&vol_card);

    page.append(&make_section_title("Output Devices"));
    let dev_card = make_card();
    let sinks = audio::list_sinks(&SystemRunner).unwrap_or_default();
    if sinks.is_empty() {
        dev_card.append(&make_info_row("Devices", "No PipeWire sinks found"));
    } else {
        let mut btns: Vec<(u32, Button)> = Vec::new();
        for s in sinks {
            let btn = Button::with_label(if s.is_default { "Active" } else { "Select" });
            btn.add_css_class("settings-pill-btn");
            if s.is_default { btn.add_css_class("active"); }
            dev_card.append(&make_row(&s.name, Some(&format!("Sink #{}", s.id)), &btn));
            btns.push((s.id, btn));
        }
        for (id, btn) in &btns {
            let sink_id = *id;
            let all: Vec<Button> = btns.iter().map(|(_, x)| x.clone()).collect();
            btn.connect_clicked(move |clicked| {
                if audio::set_default_sink(&SystemRunner, sink_id).is_ok() {
                    for other in &all {
                        other.remove_css_class("active");
                        other.set_label("Select");
                    }
                    clicked.add_css_class("active");
                    clicked.set_label("Active");
                }
            });
        }
    }
    page.append(&dev_card);
    page
}

pub fn build_about_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 0);
    page.append(&make_page_title("System & About"));

    let os_name = fs::read_to_string("/etc/os-release").ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("PRETTY_NAME=")).map(|l| l.trim_start_matches("PRETTY_NAME=").trim_matches('"').to_string()))
        .unwrap_or_else(|| "Debian GNU/Linux".into());
    let kernel = read_trimmed("/proc/sys/kernel/osrelease").unwrap_or_else(|| "Unknown".into());
    let uptime = read_trimmed("/proc/uptime")
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map(|v| format_uptime(v as u64)).unwrap_or_else(|| "—".into());

    page.append(&make_section_title("Minos Desktop"));
    let sys_card = make_card();
    sys_card.append(&make_info_row("Desktop", &format!("Minos v{}", env!("CARGO_PKG_VERSION"))));
    sys_card.append(&make_info_row("Base OS", &os_name));
    sys_card.append(&make_info_row("Kernel", &kernel));
    sys_card.append(&make_info_row("Uptime", &uptime));
    page.append(&sys_card);

    let product = read_trimmed("/sys/class/dmi/id/product_name").unwrap_or_else(|| "Linux PC".into());
    let cpu = fs::read_to_string("/proc/cpuinfo").ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split(':').nth(1)).map(|v| v.trim().to_string()))
        .unwrap_or_else(|| "Unknown CPU".into());
    let ram = memory::read_default()
        .map(|m| format!("{} / {} MB ({}%)", m.used_mb, m.total_mb, m.percent))
        .unwrap_or_else(|_| "Unknown".into());

    page.append(&make_section_title("Hardware"));
    let hw_card = make_card();
    hw_card.append(&make_info_row("Device", &product));
    hw_card.append(&make_info_row("Processor", &cpu));
    hw_card.append(&make_info_row("Memory", &ram));
    page.append(&hw_card);
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_override_bounds() {
        assert_eq!(parse_scale_override("1.5\n"), Some(1.5));
        assert_eq!(parse_scale_override("0.2"), None);
        assert_eq!(parse_scale_override("4.0"), None);
        assert_eq!(parse_scale_override("abc"), None);
    }

    #[test]
    fn uptime_formatting() {
        assert_eq!(format_uptime(3_660), "1h 1m");
        assert_eq!(format_uptime(90_060), "1d 1h 1m");
    }
}
