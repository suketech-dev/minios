//! Minos Home view (GTK4) — Minimal Zen Greeting, Centered Spotlight & Ghost Quick Actions.
use gtk4 as gtk;
use gtk4::prelude::*;

pub const QUICK_ACTIONS: &[(&str, &str, &str)] = &[
    ("system-search-symbolic", "Ask AI", "@sys "),
    ("alarm-symbolic", "Work", "work"),
    ("weather-clear-night-symbolic", "Chill", "chill"),
];

pub struct HomeView {
    pub root: gtk::Overlay,
    pub greeting: gtk::Label,
    pub search: gtk::SearchEntry,
    pub chips_rev: gtk::Revealer,
    pub results_box: gtk::Box,
}

fn make_chip(icon_name: &str, text: &str) -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    b.set_valign(gtk::Align::Center);
    let ic = gtk::Image::from_icon_name(icon_name);
    ic.set_pixel_size(12);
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
    hero.set_margin_top(168);

    let greeting = gtk::Label::new(Some("Welcome"));
    greeting.add_css_class("home-zen-greeting");
    greeting.set_halign(gtk::Align::Center);
    greeting.set_xalign(0.5);
    greeting.set_margin_bottom(22);

    let search = gtk::SearchEntry::new();
    search.add_css_class("home-search");
    search.add_css_class("home-zen-search");
    search.set_placeholder_text(Some("Search apps, files, or commands"));
    search.set_halign(gtk::Align::Center);
    search.set_size_request(460, 46);

    let chips = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    chips.add_css_class("home-chips-row");
    chips.set_halign(gtk::Align::Center);
    chips.set_margin_top(12);

    for &(icon, label, prefill) in QUICK_ACTIONS {
        let btn = make_chip(icon, label);
        let se = search.clone();
        btn.connect_clicked(move |_| prefill_search(&se, prefill));
        chips.append(&btn);
    }

    let chips_rev = gtk::Revealer::new();
    chips_rev.set_transition_type(gtk::RevealerTransitionType::Crossfade);
    chips_rev.set_transition_duration(180);
    chips_rev.set_reveal_child(true);
    chips_rev.set_child(Some(&chips));

    hero.append(&greeting);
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

    HomeView { root, greeting, search, chips_rev, results_box }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_three_minimal_quick_actions() {
        assert_eq!(QUICK_ACTIONS.len(), 3);
        assert_eq!(QUICK_ACTIONS[0].1, "Ask AI");
        assert_eq!(QUICK_ACTIONS[1].1, "Work");
        assert_eq!(QUICK_ACTIONS[2].1, "Chill");
    }
}
