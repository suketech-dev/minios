use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CenterBox, Image, Label, MenuButton, Orientation, Popover,
};
use myos_core::power::{self, PowerAction};
use myos_core::{memory, proc, sysinfo, vault, SystemRunner};

use crate::VERSION_LABEL;

pub(crate) fn format_hero_meta(ram_pct: Option<u8>, uptime: &str) -> String {
    match ram_pct {
        Some(p) => format!("RAM {p}% · Up {uptime}"),
        None => format!("Up {uptime}"),
    }
}

fn confirm_power_action(title: &str, body: &str, action_lbl: &str, action: PowerAction) {
    let win = gtk4::Window::builder()
        .title(title)
        .default_width(340)
        .resizable(false)
        .decorated(false)
        .modal(true)
        .build();
    win.add_css_class("bar-confirm-win");

    let card = GtkBox::new(Orientation::Vertical, 10);
    card.add_css_class("bar-confirm-card");

    let h = Label::new(Some(title));
    h.add_css_class("bar-confirm-title");
    h.set_xalign(0.0);
    let b = Label::new(Some(body));
    b.add_css_class("bar-confirm-body");
    b.set_xalign(0.0);
    b.set_wrap(true);

    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.add_css_class("bar-confirm-actions");
    row.set_halign(Align::End);
    let cancel = Button::with_label("Cancel");
    cancel.add_css_class("bar-confirm-btn");
    let ok = Button::with_label(action_lbl);
    ok.add_css_class("bar-confirm-btn");
    ok.add_css_class("danger");

    let w1 = win.clone();
    cancel.connect_clicked(move |_| w1.close());
    let w2 = win.clone();
    ok.connect_clicked(move |_| {
        w2.close();
        let _ = power::execute(&SystemRunner, action);
    });

    let keys = gtk4::EventControllerKey::new();
    let w_esc = win.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk4::gdk::Key::Escape {
            w_esc.close();
            gtk4::glib::Propagation::Stop
        } else {
            gtk4::glib::Propagation::Proceed
        }
    });
    win.add_controller(keys);

    row.append(&cancel);
    row.append(&ok);
    card.append(&h);
    card.append(&b);
    card.append(&row);
    win.set_child(Some(&card));
    win.present();
}

fn menu_action_row(icon_name: &str, label: &str, hint: Option<&str>) -> (Button, Option<Label>) {
    let btn = Button::new();
    btn.add_css_class("bar-power-item");
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.set_valign(Align::Center);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(15);
    let lbl = Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    row.append(&img);
    row.append(&lbl);
    let hint_lbl = hint.map(|h| {
        let hl = Label::new(Some(h));
        hl.add_css_class("bar-menu-hint");
        row.append(&hl);
        hl
    });
    btn.set_child(Some(&row));
    (btn, hint_lbl)
}

fn power_dock_btn(icon_name: &str, label: &str, danger: bool) -> Button {
    let btn = Button::new();
    btn.add_css_class("bar-power-dock-btn");
    if danger {
        btn.add_css_class("danger");
    }
    btn.set_hexpand(true);
    let col = GtkBox::new(Orientation::Vertical, 4);
    col.set_halign(Align::Center);
    col.set_valign(Align::Center);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(15);
    let lbl = Label::new(Some(label));
    lbl.add_css_class("bar-power-tile-label");
    col.append(&img);
    col.append(&lbl);
    btn.set_child(Some(&col));
    btn
}

pub(crate) fn build_system_menu_button() -> MenuButton {
    let popover = Popover::new();
    popover.add_css_class("bar-power-popover");
    popover.set_has_arrow(false);
    popover.set_offset(0, 8);

    let menu = GtkBox::new(Orientation::Vertical, 8);
    menu.add_css_class("bar-power-menu");
    menu.set_size_request(256, -1);

    // 1. Identity & Live Status Hero
    let hero = GtkBox::new(Orientation::Horizontal, 10);
    hero.add_css_class("bar-menu-hero");
    hero.set_valign(Align::Center);

    let badge = CenterBox::new();
    badge.add_css_class("bar-menu-badge");
    badge.set_size_request(34, 34);
    badge.set_halign(Align::Center);
    badge.set_valign(Align::Center);
    let logo = Image::from_icon_name("minios-logo-symbolic");
    logo.set_pixel_size(16);
    badge.set_center_widget(Some(&logo));

    let hero_col = GtkBox::new(Orientation::Vertical, 2);
    hero_col.set_hexpand(true);
    let top_line = GtkBox::new(Orientation::Horizontal, 6);
    let hdr_title = Label::new(Some("Minos"));
    hdr_title.add_css_class("bar-menu-title");
    hdr_title.set_xalign(0.0);
    hdr_title.set_hexpand(true);
    let hdr_ver = Label::new(Some(VERSION_LABEL));
    hdr_ver.add_css_class("bar-menu-ver");
    top_line.append(&hdr_title);
    top_line.append(&hdr_ver);

    let meta_lbl = Label::new(Some("RAM --% · Up --"));
    meta_lbl.add_css_class("bar-menu-meta");
    meta_lbl.set_xalign(0.0);
    hero_col.append(&top_line);
    hero_col.append(&meta_lbl);

    hero.append(&badge);
    hero.append(&hero_col);

    // 2. Inset Action Card
    let card = GtkBox::new(Orientation::Vertical, 2);
    card.add_css_class("bar-menu-card");

    let (settings_btn, _) = menu_action_row("emblem-system-symbolic", "System Settings", None);
    let (term_btn, _) = menu_action_row("utilities-terminal-symbolic", "Terminal", Some("⌘↩"));
    let (vault_btn, vault_hint) = menu_action_row("changes-prevent-symbolic", "Encrypted Vault", Some("Locked"));
    let (home_btn, _) = menu_action_row("go-home-symbolic", "Show Desktop", None);
    let (about_btn, _) = menu_action_row("minios-logo-symbolic", "About Minos", None);

    for b in [&settings_btn, &term_btn, &vault_btn, &home_btn, &about_btn] {
        card.append(b);
    }

    // 3. Compact 4-Column Power Dock
    let dock = GtkBox::new(Orientation::Horizontal, 6);
    dock.add_css_class("bar-power-dock");
    dock.set_homogeneous(true);

    let lock_btn = power_dock_btn("system-lock-screen-symbolic", "Lock", false);
    let sleep_btn = power_dock_btn("sleep-symbolic", "Sleep", false);
    let reboot_btn = power_dock_btn("view-refresh-symbolic", "Reboot", false);
    let shutdown_btn = power_dock_btn("system-shutdown-symbolic", "Power", true);

    for b in [&lock_btn, &sleep_btn, &reboot_btn, &shutdown_btn] {
        dock.append(b);
    }

    // Refresh live RAM, Uptime & Vault status whenever menu opens
    let meta_c = meta_lbl.clone();
    let vhint_c = vault_hint.clone();
    popover.connect_show(move |_| {
        let ram = memory::read_default().ok().map(|m| m.percent);
        let up = sysinfo::uptime();
        meta_c.set_text(&format_hero_meta(ram, &up));
        if let Some(ref lbl) = vhint_c {
            let unlocked = vault::is_unlocked();
            lbl.set_text(if unlocked { "Unlocked" } else { "Locked" });
            if unlocked {
                lbl.add_css_class("unlocked");
            } else {
                lbl.remove_css_class("unlocked");
            }
        }
    });

    let ps = popover.clone();
    settings_btn.connect_clicked(move |_| { ps.popdown(); proc::spawn_detached("myos-settings", &[], None); });
    let pt = popover.clone();
    term_btn.connect_clicked(move |_| { pt.popdown(); proc::spawn_detached("myos-term", &[], None); });
    let pv = popover.clone();
    vault_btn.connect_clicked(move |_| {
        pv.popdown();
        if vault::is_unlocked() { vault::lock(); } else { vault::open_in_terminal(); }
    });
    let ph = popover.clone();
    home_btn.connect_clicked(move |_| {
        ph.popdown();
        if std::env::var_os("SWAYSOCK").is_some() {
            proc::spawn_detached("swaymsg", &["workspace", "number", "0"], None);
        } else {
            proc::spawn_detached("wlrctl", &["toplevel", "minimize"], None);
        }
    });
    let pa = popover.clone();
    about_btn.connect_clicked(move |_| { pa.popdown(); proc::spawn_detached("myos-settings", &["--page", "about"], None); });
    let pl = popover.clone();
    lock_btn.connect_clicked(move |_| { pl.popdown(); proc::spawn_detached("minios-lock", &[], None); });
    let p1 = popover.clone();
    sleep_btn.connect_clicked(move |_| {
        p1.popdown();
        let _ = std::process::Command::new("minios-lock").arg("--daemonize").status();
        let _ = power::execute(&SystemRunner, PowerAction::Suspend);
    });
    let p2 = popover.clone();
    reboot_btn.connect_clicked(move |_| {
        p2.popdown();
        confirm_power_action("Restart Minos?", "Unsaved work will be lost.", "Restart", PowerAction::Reboot);
    });
    let p3 = popover.clone();
    shutdown_btn.connect_clicked(move |_| {
        p3.popdown();
        confirm_power_action("Shut Down Minos?", "Unsaved work will be lost.", "Shut Down", PowerAction::PowerOff);
    });

    menu.append(&hero);
    menu.append(&card);
    menu.append(&dock);
    popover.set_child(Some(&menu));

    let btn = MenuButton::new();
    let logo_img = Image::from_icon_name("minios-logo-symbolic");
    logo_img.set_pixel_size(18);
    logo_img.add_css_class("bar-logo-img");
    btn.set_property("child", logo_img);
    btn.set_tooltip_text(Some("Minos Menu"));
    btn.add_css_class("bar-brand-btn");
    btn.add_css_class("bar-sys-menu-btn");
    btn.set_popover(Some(&popover));
    btn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_hero_meta_cleanly() {
        assert_eq!(format_hero_meta(Some(32), "1h 5m"), "RAM 32% · Up 1h 5m");
        assert_eq!(format_hero_meta(None, "12m"), "Up 12m");
    }
}
