//! miniOS Home view (GTK4) — Left Widget Rail (Option C) with floating Overlay Search Dropdown.
use std::process::{Command, Stdio};
use gtk4::prelude::*;
use gtk4 as gtk;

pub struct HomeView {
    pub root: gtk::Overlay,
    pub clock: gtk::Label,
    pub date: gtk::Label,
    pub search: gtk::SearchEntry,
    pub results_box: gtk::Box,
    pub mem_value: gtk::Label,
    pub disk_value: gtk::Label,
    pub wifi_name: gtk::Label,
    pub wifi_pct: gtk::Label,
    pub quick_terminal: gtk::Button,
    pub quick_browser: gtk::Button,
    pub quick_files: gtk::Button,
    pub quick_monitor: gtk::Button,
}

fn spawn_bg(bin: &str, args: &[&str]) {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn stat_row(key: &str, val_class: &str) -> (gtk::Box, gtk::Label, gtk::Label) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.add_css_class("home-stat-row");
    let k = gtk::Label::new(Some(key));
    k.add_css_class("home-stat-key");
    k.set_xalign(0.0);
    k.set_hexpand(true);
    let v = gtk::Label::new(Some("—"));
    v.add_css_class(val_class);
    v.set_xalign(1.0);
    row.append(&k);
    row.append(&v);
    (row, k, v)
}

fn workspace_row(icon_name: &str, title: &str, sub: &str, badge_class: &str) -> gtk::Button {
    let btn = gtk::Button::new();
    btn.add_css_class("home-ws-btn");
    btn.set_can_focus(false);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.set_valign(gtk::Align::Center);
    row.set_hexpand(true);

    let badge = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    badge.add_css_class("home-ws-badge");
    badge.add_css_class(badge_class);
    badge.set_halign(gtk::Align::Center);
    badge.set_valign(gtk::Align::Center);

    let img = gtk::Image::from_icon_name(icon_name);
    img.set_pixel_size(15);
    img.set_hexpand(true);
    img.set_halign(gtk::Align::Center);
    img.set_valign(gtk::Align::Center);
    badge.append(&img);

    let col = gtk::Box::new(gtk::Orientation::Vertical, 1);
    col.set_valign(gtk::Align::Center);
    col.set_hexpand(true);

    let t = gtk::Label::new(Some(title));
    t.add_css_class("home-quick-title");
    t.set_halign(gtk::Align::Start);
    t.set_xalign(0.0);

    let s = gtk::Label::new(Some(sub));
    s.add_css_class("home-quick-hint");
    s.set_halign(gtk::Align::Start);
    s.set_xalign(0.0);

    col.append(&t);
    col.append(&s);

    let arrow = gtk::Image::from_icon_name("go-next-symbolic");
    arrow.set_pixel_size(12);
    arrow.add_css_class("home-ws-arrow");

    row.append(&badge);
    row.append(&col);
    row.append(&arrow);
    btn.set_child(Some(&row));
    btn
}

pub fn build() -> HomeView {
    let base = gtk::Box::new(gtk::Orientation::Vertical, 0);
    base.add_css_class("home-root");
    base.set_hexpand(true);
    base.set_vexpand(true);

    // === Left Widget Rail (Option C): leaves ~75% sky/horizon/orb open ===
    let rail = gtk::Box::new(gtk::Orientation::Vertical, 12);
    rail.add_css_class("home-rail");
    rail.set_halign(gtk::Align::Start);
    rail.set_valign(gtk::Align::Start);
    rail.set_size_request(320, -1);
    rail.set_margin_start(36);
    rail.set_margin_top(66);

    // Card 1: Clock + Date + Spotlight Search
    let hero_card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    hero_card.add_css_class("home-bento-card");
    hero_card.add_css_class("home-rail-card");
    hero_card.add_css_class("home-rail-hero");

    let clock = gtk::Label::new(Some("--:--"));
    clock.add_css_class("home-clock");
    clock.add_css_class("home-rail-clock");
    clock.set_xalign(0.0);

    let date = gtk::Label::new(Some(""));
    date.add_css_class("home-date");
    date.add_css_class("home-rail-date");
    date.set_xalign(0.0);

    let search = gtk::SearchEntry::new();
    search.add_css_class("home-search");
    search.add_css_class("home-rail-search");
    search.set_placeholder_text(Some("Search apps or web"));
    search.set_size_request(288, 40);
    search.set_hexpand(true);

    hero_card.append(&clock);
    hero_card.append(&date);
    hero_card.append(&search);

    // Card 2: System Health
    let sys_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    sys_card.add_css_class("home-bento-card");
    sys_card.add_css_class("home-rail-card");

    let sys_hdr = gtk::Label::new(Some("SYSTEM"));
    sys_hdr.add_css_class("home-card-title");
    sys_hdr.set_xalign(0.0);

    let (mem_row, _, mem_value) = stat_row("Memory", "home-stat-val");
    let (disk_row, _, disk_value) = stat_row("Storage", "home-stat-val");
    let (wifi_row, wifi_name, wifi_pct) = stat_row("Wi-Fi", "home-stat-ok");

    sys_card.append(&sys_hdr);
    sys_card.append(&mem_row);
    sys_card.append(&disk_row);
    sys_card.append(&wifi_row);

    // Card 3: Quick Workspace (non-duplicate shortcuts complementing the Win11 Taskbar)
    let ws_card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    ws_card.add_css_class("home-bento-card");
    ws_card.add_css_class("home-rail-card");

    let ws_hdr = gtk::Label::new(Some("WORKSPACE"));
    ws_hdr.add_css_class("home-card-title");
    ws_hdr.set_xalign(0.0);

    let orderdesk_btn = workspace_row(
        "web-browser-symbolic",
        "OrderDesk",
        "Store Order Manager",
        "badge-orange",
    );
    orderdesk_btn.connect_clicked(|_| {
        spawn_bg("firefox-esr", &["https://storeordermanager.vercel.app/#/home"]);
    });

    let downloads_btn = workspace_row(
        "folder-download-symbolic",
        "Downloads",
        "Recent files & imports",
        "badge-purple",
    );
    downloads_btn.connect_clicked(|_| {
        if let Some(home) = std::env::var_os("HOME") {
            let dl = format!("{}/Downloads", home.to_string_lossy());
            spawn_bg("pcmanfm", &[&dl]);
        } else {
            spawn_bg("pcmanfm", &[]);
        }
    });

    let ctrl_btn = workspace_row(
        "control-symbolic",
        "Control Center",
        "Wi-Fi, sound, display",
        "badge-blue",
    );
    ctrl_btn.connect_clicked(|_| {
        spawn_bg("myos-control", &[]);
    });

    ws_card.append(&ws_hdr);
    ws_card.append(&orderdesk_btn);
    ws_card.append(&downloads_btn);
    ws_card.append(&ctrl_btn);

    rail.append(&hero_card);
    rail.append(&sys_card);
    rail.append(&ws_card);
    base.append(&rail);

    // Floating Layer-3 Search Dropdown aligned dynamically under SearchEntry
    let root = gtk::Overlay::new();
    root.set_child(Some(&base));

    let results_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    results_box.add_css_class("home-results");
    results_box.set_size_request(296, -1);
    results_box.set_halign(gtk::Align::Start);
    results_box.set_valign(gtk::Align::Start);
    results_box.set_visible(false);

    root.add_overlay(&results_box);
    root.set_measure_overlay(&results_box, false);

    // Keep HomeView struct fields for main.rs compatibility (taskbar hosts those apps now)
    let quick_terminal = gtk::Button::new();
    let quick_browser = gtk::Button::new();
    let quick_files = gtk::Button::new();
    let quick_monitor = gtk::Button::new();

    HomeView {
        root,
        clock,
        date,
        search,
        results_box,
        mem_value,
        disk_value,
        wifi_name,
        wifi_pct,
        quick_terminal,
        quick_browser,
        quick_files,
        quick_monitor,
    }
}
