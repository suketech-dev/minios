//! Minos Home view (GTK4) — Ambient Zen Greeting, Centered Spotlight & Quick Action Chips.
use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use std::fs;
use std::process::{Command, Stdio};

pub struct HomeView {
    pub root: gtk::Overlay,
    pub greeting: gtk::Label,
    pub subtitle: gtk::Label,
    pub search: gtk::SearchEntry,
    pub chips_rev: gtk::Revealer,
    pub results_box: gtk::Box,
}

fn read_ram_pct() -> Option<u8> {
    let txt = fs::read_to_string("/proc/meminfo").ok()?;
    let (mut total, mut avail) = (0u64, 0u64);
    for line in txt.lines() {
        if let Some(v) = line.strip_prefix("MemTotal:") {
            total = v.split_whitespace().next()?.parse().ok()?;
        } else if let Some(v) = line.strip_prefix("MemAvailable:") {
            avail = v.split_whitespace().next()?.parse().ok()?;
        }
    }
    if total == 0 { return None; }
    let used = total.saturating_sub(avail);
    Some(((used * 100) / total).min(100) as u8)
}

fn read_bat() -> Option<(u8, bool)> {
    let cap = fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
        .ok()?
        .trim()
        .parse::<u8>()
        .ok()?;
    let st = fs::read_to_string("/sys/class/power_supply/BAT0/status").unwrap_or_default();
    Some((cap.min(100), st.trim().eq_ignore_ascii_case("charging")))
}

pub fn format_ambient_sub(date: &str, ram: Option<u8>, bat: Option<(u8, bool)>) -> String {
    let mut parts = vec![date.to_string()];
    if let Some(r) = ram {
        parts.push(format!("RAM {r}%"));
    }
    if let Some((b, chg)) = bat {
        parts.push(if chg { format!("Charging {b}%") } else { format!("Battery {b}%") });
    }
    parts.join("  ·  ")
}

pub fn refresh_subtitle(lbl: &gtk::Label) {
    let date = glib::DateTime::now_local()
        .ok()
        .and_then(|d| d.format("%a %d %b").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Today".to_string());
    lbl.set_text(&format_ambient_sub(&date, read_ram_pct(), read_bat()));
}

fn make_chip(icon_name: &str, text: &str) -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    b.set_valign(gtk::Align::Center);
    let ic = gtk::Image::from_icon_name(icon_name);
    ic.set_pixel_size(13);
    ic.add_css_class("home-chip-icon");
    let lb = gtk::Label::new(Some(text));
    lb.add_css_class("home-chip-lbl");
    b.append(&ic);
    b.append(&lb);
    let btn = gtk::Button::new();
    btn.add_css_class("home-chip");
    btn.set_child(Some(&b));
    btn
}

fn prefill_search(search: &gtk::SearchEntry, text: &str) {
    search.set_text(text);
    search.grab_focus();
    search.set_position(-1);
}

pub fn build() -> HomeView {
    let base = gtk::Box::new(gtk::Orientation::Vertical, 0);
    base.add_css_class("home-root");
    base.set_hexpand(true);
    base.set_vexpand(true);

    let hero = gtk::Box::new(gtk::Orientation::Vertical, 0);
    hero.add_css_class("home-zen-hero");
    hero.set_halign(gtk::Align::Center);
    hero.set_valign(gtk::Align::Start);
    hero.set_margin_top(138);

    let greeting = gtk::Label::new(Some("Welcome"));
    greeting.add_css_class("home-zen-greeting");
    greeting.set_halign(gtk::Align::Center);
    greeting.set_xalign(0.5);
    greeting.set_margin_bottom(6);

    let subtitle = gtk::Label::new(None);
    subtitle.add_css_class("home-zen-sub");
    subtitle.set_halign(gtk::Align::Center);
    subtitle.set_xalign(0.5);
    subtitle.set_margin_bottom(22);
    refresh_subtitle(&subtitle);

    let search = gtk::SearchEntry::new();
    search.add_css_class("home-search");
    search.add_css_class("home-zen-search");
    search.set_placeholder_text(Some("Search apps, files, or commands"));
    search.set_halign(gtk::Align::Center);
    search.set_size_request(460, 46);

    let chips = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    chips.add_css_class("home-chips-row");
    chips.set_halign(gtk::Align::Center);
    chips.set_margin_top(14);

    for (icon, label, prefill) in [
        ("system-search-symbolic", "Ask AI", Some("@sys ")),
        ("alarm-symbolic", "Work", Some("work")),
        ("weather-clear-night-symbolic", "Chill", Some("chill")),
        ("utilities-system-monitor-symbolic", "Status", Some("status")),
        ("emblem-system-symbolic", "Settings", None),
    ] {
        let btn = make_chip(icon, label);
        let se = search.clone();
        btn.connect_clicked(move |_| {
            if let Some(q) = prefill {
                prefill_search(&se, q);
            } else {
                let _ = Command::new("myos-settings")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            }
        });
        chips.append(&btn);
    }

    let chips_rev = gtk::Revealer::new();
    chips_rev.set_transition_type(gtk::RevealerTransitionType::Crossfade);
    chips_rev.set_transition_duration(180);
    chips_rev.set_reveal_child(true);
    chips_rev.set_child(Some(&chips));

    hero.append(&greeting);
    hero.append(&subtitle);
    hero.append(&search);
    hero.append(&chips_rev);
    base.append(&hero);

    let root = gtk::Overlay::new();
    root.set_child(Some(&base));

    let results_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    results_box.add_css_class("home-results");
    results_box.add_css_class("home-zen-results");
    results_box.set_size_request(460, -1);
    results_box.set_halign(gtk::Align::Start);
    results_box.set_valign(gtk::Align::Start);
    results_box.set_visible(false);

    root.add_overlay(&results_box);
    root.set_measure_overlay(&results_box, false);

    HomeView { root, greeting, subtitle, search, chips_rev, results_box }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_ambient_subtitle_cleanly() {
        assert_eq!(
            format_ambient_sub("Sat 02 Jan", Some(17), Some((58, false))),
            "Sat 02 Jan  ·  RAM 17%  ·  Battery 58%"
        );
        assert_eq!(
            format_ambient_sub("Sat 02 Jan", None, Some((80, true))),
            "Sat 02 Jan  ·  Charging 80%"
        );
    }
}
