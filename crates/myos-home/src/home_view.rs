//! miniOS Home view (GTK4) — 8-Color Sunset layout.
use gtk4::prelude::*;
use gtk4 as gtk;

pub struct HomeView {
    pub root: gtk::Box,
    pub clock: gtk::Label,
    pub date: gtk::Label,
    pub search: gtk::SearchEntry,
    pub search_hint: gtk::Label,
    pub mem_value: gtk::Label,
    pub disk_value: gtk::Label,
    pub wifi_name: gtk::Label,
    pub wifi_pct: gtk::Label,
}

fn stat_pair(key: &str, val_class: &str) -> (gtk::Box, gtk::Label, gtk::Label) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let k = gtk::Label::new(Some(key));
    k.add_css_class("home-stat-key");
    let v = gtk::Label::new(Some("—"));
    v.add_css_class(val_class);
    row.append(&k);
    row.append(&v);
    (row, k, v)
}

pub fn build() -> HomeView {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.add_css_class("home-root");
    root.set_hexpand(true);
    root.set_vexpand(true);

    let hero = gtk::Box::new(gtk::Orientation::Vertical, 0);
    hero.add_css_class("home-hero");
    hero.set_halign(gtk::Align::Center);
    hero.set_valign(gtk::Align::Center);
    hero.set_vexpand(true);

    let clock = gtk::Label::new(Some("--:--"));
    clock.add_css_class("home-clock");

    let date = gtk::Label::new(Some(""));
    date.add_css_class("home-date");

    let search = gtk::SearchEntry::new();
    search.add_css_class("home-search");
    search.set_placeholder_text(Some("Search apps or web"));
    search.set_size_request(480, 52);
    search.set_halign(gtk::Align::Center);

    let search_hint = gtk::Label::new(None);
    search_hint.add_css_class("home-search-hint");
    search_hint.set_halign(gtk::Align::Center);
    search_hint.set_visible(false);

    hero.append(&clock);
    hero.append(&date);
    hero.append(&search);
    hero.append(&search_hint);

    let status = gtk::Box::new(gtk::Orientation::Horizontal, 28);
    status.add_css_class("home-status-pill");
    status.set_halign(gtk::Align::Center);
    status.set_valign(gtk::Align::End);
    status.set_margin_bottom(116);

    let (mem_row, _, mem_value) = stat_pair("Memory", "home-stat-val");
    let (disk_row, _, disk_value) = stat_pair("Storage", "home-stat-val");
    let (wifi_row, wifi_name, wifi_pct) = stat_pair("Wi-Fi", "home-stat-ok");

    status.append(&mem_row);
    status.append(&disk_row);
    status.append(&wifi_row);

    root.append(&hero);
    root.append(&status);

    HomeView {
        root,
        clock,
        date,
        search,
        search_hint,
        mem_value,
        disk_value,
        wifi_name,
        wifi_pct,
    }
}
