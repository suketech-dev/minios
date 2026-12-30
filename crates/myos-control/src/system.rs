use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;

use gtk4::gdk;

pub(crate) fn latest_sender(apply: fn(u8)) -> std::sync::mpsc::Sender<u8> {
    let (tx, rx) = std::sync::mpsc::channel::<u8>();
    std::thread::spawn(move || {
        let mut last = None;
        while let Ok(mut v) = rx.recv() {
            while let Ok(n) = rx.try_recv() {
                v = n;
            }
            if last != Some(v) {
                apply(v);
                last = Some(v);
            }
        }
    });
    tx
}

pub(crate) fn read_kbd_backlight() -> Option<u8> {
    let out = Command::new("brightnessctl")
        .args(["-d", "smc::kbd_backlight", "-m", "info"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout);
    line.split(',')
        .nth(3)?
        .trim()
        .trim_end_matches('%')
        .parse()
        .ok()
}

pub(crate) fn set_kbd_backlight(pct: u8) {
    let _ = Command::new("brightnessctl")
        .args(["-d", "smc::kbd_backlight", "set", &format!("{pct}%")])
        .status();
}

pub(crate) fn bt_is_powered() -> bool {
    Command::new("bluetoothctl")
        .arg("show")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("Powered: yes"))
        .unwrap_or(false)
}

pub(crate) fn bt_set_powered(on: bool) -> bool {
    let _ = Command::new("bluetoothctl")
        .args(["power", if on { "on" } else { "off" }])
        .status();
    bt_is_powered()
}

pub(crate) fn mic_is_muted() -> bool {
    Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("MUTED"))
        .unwrap_or(false)
}

pub(crate) fn mic_toggle_mute() -> bool {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
        .status();
    mic_is_muted()
}

pub(crate) fn saved_wifi_names() -> HashSet<String> {
    Command::new("nmcli")
        .args(["-t", "-f", "NAME", "connection", "show"])
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}


pub(crate) fn current_wallpaper_path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mode = std::fs::read_to_string(home.join(".config/myos/theme"))
        .map(|s| if s.trim() == "light" { "light" } else { "dark" })
        .unwrap_or("dark");
    let custom = home.join(format!(".config/myos/wallpaper-custom-{mode}"));
    if custom.is_file() {
        return custom;
    }
    if mode == "light" {
        home.join("myos/config/theme/wallpaper-light.png")
    } else {
        home.join("myos/config/theme/wallpaper.png")
    }
}

pub(crate) fn load_hero_texture(path: &PathBuf) -> Option<gdk::Texture> {
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 624, -1, true).ok()?;
    let (w, h) = (pb.width(), pb.height());
    let cropped = if h > 92 {
        pb.new_subpixbuf(0, (h - 92) / 2, w.min(624), 92)
    } else {
        pb
    };
    Some(gdk::Texture::for_pixbuf(&cropped))
}

