//! miniOS Home view (GTK4) — Bento Dashboard layout with floating Overlay Search Dropdown.
use std::path::PathBuf;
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

fn quick_tile(icon_file: &str, fallback: &str, label: &str, shortcut: &str) -> gtk::Button {
    let btn = gtk::Button::new();
    btn.add_css_class("home-quick-btn");
    btn.set_can_focus(false);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.set_valign(gtk::Align::Center);

    let custom = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/icons").join(icon_file));
    let img = if let Some(path) = custom.filter(|p| p.exists()) {
        gtk::Image::from_file(&path)
    } else {
        gtk::Image::from_icon_name(fallback)
    };
    img.set_pixel_size(24);

    let col = gtk::Box::new(gtk::Orientation::Vertical, 1);
    col.set_valign(gtk::Align::Center);
    col.set_hexpand(true);

    let title = gtk::Label::new(Some(label));
    title.add_css_class("home-quick-title");
    title.set_xalign(0.0);

    let hint = gtk::Label::new(Some(shortcut));
    hint.add_css_class("home-quick-hint");
    hint.set_xalign(0.0);

    col.append(&title);
    col.append(&hint);
    row.append(&img);
    row.append(&col);
    btn.set_child(Some(&row));
    btn
}

pub fn build() -> HomeView {
    let base = gtk::Box::new(gtk::Orientation::Vertical, 0);
    base.add_css_class("home-root");
    base.set_hexpand(true);
    base.set_vexpand(true);

    // 2-Column Bento Dashboard positioned in the upper-middle sky zone
    let bento = gtk::Box::new(gtk::Orientation::Horizontal, 36);
    bento.add_css_class("home-bento-grid");
    bento.set_halign(gtk::Align::Center);
    bento.set_valign(gtk::Align::Center);
    bento.set_vexpand(true);
    bento.set_margin_bottom(210);

    // === Left Column: Clock + Date + Spotlight Search ===
    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.add_css_class("home-left-col");
    left.set_valign(gtk::Align::Center);
    left.set_size_request(460, -1);

    let clock = gtk::Label::new(Some("--:--"));
    clock.add_css_class("home-clock");
    clock.set_xalign(0.0);

    let date = gtk::Label::new(Some(""));
    date.add_css_class("home-date");
    date.set_xalign(0.0);

    let search = gtk::SearchEntry::new();
    search.add_css_class("home-search");
    search.set_placeholder_text(Some("Search apps or web"));
    search.set_size_request(440, 48);
    search.set_halign(gtk::Align::Start);

    left.append(&clock);
    left.append(&date);
    left.append(&search);

    // === Right Column: System Health Card + Quick Launch 2x2 Card ===
    let right = gtk::Box::new(gtk::Orientation::Vertical, 12);
    right.add_css_class("home-right-col");
    right.set_valign(gtk::Align::Center);
    right.set_size_request(340, -1);

    // Card 1: System Status
    let sys_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    sys_card.add_css_class("home-bento-card");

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

    // Card 2: Quick Launch 2x2
    let ql_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    ql_card.add_css_class("home-bento-card");

    let ql_hdr = gtk::Label::new(Some("QUICK LAUNCH"));
    ql_hdr.add_css_class("home-card-title");
    ql_hdr.set_xalign(0.0);

    let quick_terminal = quick_tile("terminal.svg", "utilities-terminal-symbolic", "Terminal", "⌘1");
    let quick_browser = quick_tile("browser.svg", "web-browser-symbolic", "Firefox", "⌘2");
    let quick_files = quick_tile("files.svg", "system-file-manager-symbolic", "Files", "⌘3");
    let quick_monitor = quick_tile("monitor.svg", "utilities-system-monitor-symbolic", "Monitor", "⌘4");

    let ql_row1 = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    ql_row1.set_homogeneous(true);
    ql_row1.append(&quick_terminal);
    ql_row1.append(&quick_browser);

    let ql_row2 = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    ql_row2.set_homogeneous(true);
    ql_row2.append(&quick_files);
    ql_row2.append(&quick_monitor);

    ql_card.append(&ql_hdr);
    ql_card.append(&ql_row1);
    ql_card.append(&ql_row2);

    right.append(&sys_card);
    right.append(&ql_card);

    bento.append(&left);
    bento.append(&right);
    base.append(&bento);

    // Floating Layer-3 Search Dropdown aligned dynamically under left-column SearchEntry
    let root = gtk::Overlay::new();
    root.set_child(Some(&base));

    let results_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    results_box.add_css_class("home-results");
    results_box.set_size_request(440, -1);
    results_box.set_halign(gtk::Align::Start);
    results_box.set_valign(gtk::Align::Start);
    results_box.set_visible(false);

    root.add_overlay(&results_box);
    root.set_measure_overlay(&results_box, false);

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
