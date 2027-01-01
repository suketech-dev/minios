use std::process::Command;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CenterBox, Image, Label, MenuButton, Orientation, Popover,
};
use myos_core::power::{self, PowerAction};
use myos_core::SystemRunner;

use crate::{about_ui, VERSION_LABEL};

pub(crate) fn spawn_reaped(program: &str, args: &[&str], cairo: bool) {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if cairo {
        cmd.env("GSK_RENDERER", "cairo");
    }
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn confirm_power_action(title: &str, body: &str, action_lbl: &str, action: PowerAction) {
    let win = gtk4::Window::builder()
        .title(title)
        .default_width(320)
        .resizable(false)
        .build();
    win.add_css_class("bar-power-popover");
    let bx = GtkBox::new(Orientation::Vertical, 12);
    bx.set_margin_top(18);
    bx.set_margin_bottom(16);
    bx.set_margin_start(18);
    bx.set_margin_end(18);
    let h = Label::new(Some(title));
    h.add_css_class("bar-pop-title");
    h.set_xalign(0.0);
    let b = Label::new(Some(body));
    b.add_css_class("bar-pop-status");
    b.set_xalign(0.0);
    b.set_wrap(true);
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.set_halign(Align::End);
    let cancel = Button::with_label("Cancel");
    cancel.add_css_class("bar-pop-pill");
    let ok = Button::with_label(action_lbl);
    ok.add_css_class("bar-power-tile");
    ok.add_css_class("danger");
    let w1 = win.clone();
    cancel.connect_clicked(move |_| w1.close());
    let w2 = win.clone();
    ok.connect_clicked(move |_| {
        w2.close();
        let _ = power::execute(&SystemRunner, action);
    });
    row.append(&cancel);
    row.append(&ok);
    bx.append(&h);
    bx.append(&b);
    bx.append(&row);
    win.set_child(Some(&bx));
    win.present();
}

fn power_menu_item(icon_name: &str, label: &str, extra_class: Option<&str>) -> Button {
    let btn = Button::new();
    btn.add_css_class("bar-power-item");
    if let Some(cls) = extra_class {
        btn.add_css_class(cls);
    }
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.set_valign(Align::Center);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(16);
    let lbl = Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    row.append(&img);
    row.append(&lbl);
    btn.set_child(Some(&row));
    btn
}

fn power_grid_tile(icon_name: &str, label: &str, extra_class: Option<&str>) -> Button {
    let btn = Button::new();
    btn.add_css_class("bar-power-tile");
    if let Some(cls) = extra_class {
        btn.add_css_class(cls);
    }
    btn.set_hexpand(true);
    let col = GtkBox::new(Orientation::Vertical, 4);
    col.set_halign(Align::Center);
    col.set_valign(Align::Center);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(16);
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

    let menu = GtkBox::new(Orientation::Vertical, 6);
    menu.add_css_class("bar-power-menu");
    menu.set_size_request(236, -1);

    // Zen Identity Header
    let hdr_row = GtkBox::new(Orientation::Horizontal, 10);
    hdr_row.add_css_class("bar-menu-header-row");
    hdr_row.set_valign(Align::Center);

    let hdr_badge = CenterBox::new();
    hdr_badge.add_css_class("bar-menu-badge");
    hdr_badge.set_size_request(30, 30);
    hdr_badge.set_halign(Align::Center);
    hdr_badge.set_valign(Align::Center);
    let hdr_logo = Image::from_icon_name("minios-logo-symbolic");
    hdr_logo.set_pixel_size(14);
    hdr_logo.set_halign(Align::Center);
    hdr_logo.set_valign(Align::Center);
    hdr_badge.set_center_widget(Some(&hdr_logo));

    let hdr_title = Label::new(Some("Minos"));
    hdr_title.add_css_class("bar-menu-title");
    hdr_title.set_xalign(0.0);
    hdr_title.set_hexpand(true);

    let hdr_ver = Label::new(Some(VERSION_LABEL));
    hdr_ver.add_css_class("bar-menu-ver");

    hdr_row.append(&hdr_badge);
    hdr_row.append(&hdr_title);
    hdr_row.append(&hdr_ver);

    // Primary Navigation Group
    let nav_box = GtkBox::new(Orientation::Vertical, 2);
    nav_box.add_css_class("bar-menu-group");

    let about_btn = power_menu_item("minios-logo-symbolic", "About Minos", None);
    let settings_btn = power_menu_item("emblem-system-symbolic", "System Settings", None);
    let ctrl_btn = power_menu_item("changes-prevent-symbolic", "Encrypted Vault", None);
    let home_btn = power_menu_item("go-home-symbolic", "Show Desktop", None);

    nav_box.append(&about_btn);
    nav_box.append(&settings_btn);
    nav_box.append(&ctrl_btn);
    nav_box.append(&home_btn);

    // 2x2 Power Quick-Grid
    let grid = gtk4::Grid::new();
    grid.add_css_class("bar-power-grid");
    grid.set_row_spacing(6);
    grid.set_column_spacing(6);
    grid.set_column_homogeneous(true);

    let lock_btn = power_grid_tile("system-lock-screen-symbolic", "Lock", None);
    let sleep_btn = power_grid_tile("sleep-symbolic", "Sleep", None);
    let reboot_btn = power_grid_tile("view-refresh-symbolic", "Reboot", None);
    let shutdown_btn = power_grid_tile("system-shutdown-symbolic", "Shut Down", Some("danger"));

    grid.attach(&lock_btn, 0, 0, 1, 1);
    grid.attach(&sleep_btn, 1, 0, 1, 1);
    grid.attach(&reboot_btn, 0, 1, 1, 1);
    grid.attach(&shutdown_btn, 1, 1, 1, 1);

    let pa = popover.clone();
    about_btn.connect_clicked(move |_| {
        pa.popdown();
        glib::timeout_add_local_once(Duration::from_millis(40), about_ui::show_about_dialog);
    });
    let ps = popover.clone();
    settings_btn.connect_clicked(move |_| {
        ps.popdown();
        spawn_reaped("myos-settings", &[], false);
    });
    let p0 = popover.clone();
    ctrl_btn.connect_clicked(move |_| {
        p0.popdown();
        if myos_core::proc::cmd_out("minios-vault", &["status"]).trim() == "UNLOCKED" {
            spawn_reaped("minios-vault", &["lock"], false);
        } else {
            spawn_reaped("foot", &["-e", "minios-vault", "open"], false);
        }
    });
    let ph = popover.clone();
    home_btn.connect_clicked(move |_| {
        ph.popdown();
        if std::env::var_os("SWAYSOCK").is_some() {
            spawn_reaped("swaymsg", &["workspace", "number", "0"], false);
        } else {
            spawn_reaped("wlrctl", &["toplevel", "minimize"], false);
        }
    });
    let pl = popover.clone();
    lock_btn.connect_clicked(move |_| {
        pl.popdown();
        spawn_reaped("minios-lock", &[], false);
    });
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

    menu.append(&hdr_row);
    menu.append(&nav_box);
    menu.append(&grid);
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

