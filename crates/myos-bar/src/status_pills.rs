use std::cell::Cell;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Image, Label, Orientation};


pub(crate) fn build_vault_pill() -> Button {
    let img = Image::from_icon_name("lock-symbolic");
    img.set_pixel_size(14);
    let btn = Button::new();
    btn.set_child(Some(&img));
    btn.add_css_class("bar-vault-btn");
    btn.set_tooltip_text(Some("Vault Unlocked — Click to Lock"));
    btn.set_visible(false);
    let click_btn = btn.clone();
    btn.connect_clicked(move |_| {
        click_btn.set_visible(false);
        myos_core::proc::spawn_detached("sh", &["-c", "minios-vault lock && notify-send -a Minos -t 2200 Vault Locked"], None);
    });
    btn
}

pub(crate) fn build_focus_pill() -> (Button, Label) {
    let box_w = GtkBox::new(Orientation::Horizontal, 4);
    box_w.set_valign(Align::Center);
    let img = Image::from_icon_name("weather-clear-night-symbolic");
    img.set_pixel_size(13);
    let lbl = Label::new(Some("00:00"));
    lbl.add_css_class("bar-focus-text");
    box_w.append(&img);
    box_w.append(&lbl);
    let btn = Button::new();
    btn.set_child(Some(&box_w));
    btn.add_css_class("bar-focus-btn");
    btn.set_tooltip_text(Some("Focus Timer — Click to Stop"));
    btn.set_visible(false);
    let click_btn = btn.clone();
    btn.connect_clicked(move |_| {
        let _ = std::fs::remove_file(myos_core::focus_timer_path());
        click_btn.set_visible(false);
        myos_core::proc::spawn_detached("sh", &["-c", "makoctl mode -r do-not-disturb && notify-send -a Minos -t 2200 'Focus Timer' 'Stopped'"], None);
    });
    (btn, lbl)
}

pub(crate) fn refresh_focus_timer(btn: &Button, lbl: &Label) {
    let path = myos_core::focus_timer_path();
    let Ok(raw) = std::fs::read_to_string(&path) else { btn.set_visible(false); return; };
    let Ok(until) = raw.trim().parse::<u64>() else { btn.set_visible(false); return; };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if until > now {
        let rem = until - now;
        let text = if rem >= 3600 { format!("{}:{:02}:{:02}", rem / 3600, (rem % 3600) / 60, rem % 60) }
                   else { format!("{:02}:{:02}", rem / 60, rem % 60) };
        lbl.set_text(&text);
        btn.set_visible(true);
    } else {
        let _ = std::fs::remove_file(&path);
        btn.set_visible(false);
        myos_core::proc::spawn_detached("sh", &["-c", "makoctl mode -r do-not-disturb && notify-send -a Minos -t 4000 'Focus Complete' 'Time is up'"], None);
    }
}

pub(crate) fn refresh_vault_async(vault_btn: &Button, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let btn = vault_btn.clone();
    let flag = Rc::clone(busy);
    glib::spawn_future_local(async move {
        if let Ok(u) = gio::spawn_blocking(|| myos_core::proc::cmd_out("minios-vault", &["status"]).trim() == "UNLOCKED").await {
            btn.set_visible(u);
        }
        flag.set(false);
    });
}
