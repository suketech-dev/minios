//! MiniOS Home view (GTK4) — Ultra-Minimal Centered Spotlight.
use gtk4::prelude::*;
use gtk4 as gtk;

pub struct HomeView {
    pub root: gtk::Overlay,
    pub clock: gtk::Label,
    pub date: gtk::Label,
    pub search: gtk::SearchEntry,
    pub results_box: gtk::Box,
}

pub fn build() -> HomeView {
    let base = gtk::Box::new(gtk::Orientation::Vertical, 0);
    base.add_css_class("home-root");
    base.set_hexpand(true);
    base.set_vexpand(true);

    let hero = gtk::Box::new(gtk::Orientation::Vertical, 4);
    hero.add_css_class("home-zen-hero");
    hero.set_halign(gtk::Align::Center);
    hero.set_valign(gtk::Align::Start);
    hero.set_margin_top(132);

    let clock = gtk::Label::new(Some("--:--"));
    clock.add_css_class("home-clock");
    clock.add_css_class("home-zen-clock");
    clock.set_halign(gtk::Align::Center);
    clock.set_xalign(0.5);

    let date = gtk::Label::new(Some(""));
    date.add_css_class("home-date");
    date.add_css_class("home-zen-date");
    date.set_halign(gtk::Align::Center);
    date.set_xalign(0.5);
    date.set_margin_bottom(24);

    let search = gtk::SearchEntry::new();
    search.add_css_class("home-search");
    search.add_css_class("home-zen-search");
    search.set_placeholder_text(Some("Search apps or web"));
    search.set_halign(gtk::Align::Center);
    search.set_size_request(440, 46);

    hero.append(&clock);
    hero.append(&date);
    hero.append(&search);
    base.append(&hero);

    let root = gtk::Overlay::new();
    root.set_child(Some(&base));

    let results_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    results_box.add_css_class("home-results");
    results_box.add_css_class("home-zen-results");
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
    }
}
