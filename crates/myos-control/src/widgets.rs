use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Image, Label, Orientation, Scale};
use myos_core::battery;

pub(crate) fn make_card(spacing: i32) -> GtkBox {
    let c = GtkBox::new(Orientation::Vertical, spacing);
    c.add_css_class("card");
    c
}

pub(crate) fn make_bento_tile(icon_name: &str, title: &str, subtitle: &str) -> (Button, GtkBox, Image, Label) {
    let btn = Button::new();
    btn.add_css_class("bento-tile");

    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.set_valign(Align::Center);

    let badge = GtkBox::new(Orientation::Horizontal, 0);
    badge.add_css_class("bento-badge");
    badge.set_halign(Align::Center);
    badge.set_valign(Align::Center);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    icon.set_hexpand(true);
    icon.set_halign(Align::Center);
    icon.set_valign(Align::Center);
    badge.append(&icon);

    let text_col = GtkBox::new(Orientation::Vertical, 1);
    text_col.set_valign(Align::Center);
    text_col.set_hexpand(true);

    let t = Label::new(Some(title));
    t.add_css_class("bento-title");
    t.set_xalign(0.0);

    let sub = Label::new(Some(subtitle));
    sub.add_css_class("bento-sub");
    sub.set_xalign(0.0);
    sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    text_col.append(&t);
    text_col.append(&sub);

    row.append(&badge);
    row.append(&text_col);
    btn.set_child(Some(&row));

    (btn, badge, icon, sub)
}

pub(crate) fn slider_block(icon_name: &str, title: &str, initial: u8, min: f64) -> (GtkBox, Scale, Label) {
    let wrap = GtkBox::new(Orientation::Vertical, 6);

    let head = GtkBox::new(Orientation::Horizontal, 8);
    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(15);

    let lbl = Label::new(Some(title));
    lbl.add_css_class("ctrl-label");
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);

    let val = Label::new(Some(&format!("{initial}%")));
    val.add_css_class("ctrl-val");

    head.append(&icon);
    head.append(&lbl);
    head.append(&val);

    let scale = Scale::with_range(Orientation::Horizontal, min, 100.0, 1.0);
    scale.set_draw_value(false);
    scale.set_value(f64::from(initial).max(min));

    wrap.append(&head);
    wrap.append(&scale);
    (wrap, scale, val)
}

pub(crate) fn power_button(icon_name: &str, label: &str) -> (Button, Label) {
    let btn = Button::new();
    btn.add_css_class("power-btn");

    let bx = GtkBox::new(Orientation::Horizontal, 6);
    bx.set_halign(Align::Center);
    bx.set_valign(Align::Center);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(14);
    let lbl = Label::new(Some(label));
    bx.append(&img);
    bx.append(&lbl);
    btn.set_child(Some(&bx));
    (btn, lbl)
}

pub(crate) fn build_battery_pill() -> GtkBox {
    let bx = GtkBox::new(Orientation::Horizontal, 5);
    bx.add_css_class("ctrl-bat-pill");
    bx.set_valign(Align::Center);
    let (icon_name, text) = match battery::read_default() {
        Ok(b) => {
            let icon = match b.status {
                battery::BatteryStatus::Charging => "battery-good-charging-symbolic",
                battery::BatteryStatus::Full => "battery-full-charged-symbolic",
                _ => "battery-good-symbolic",
            };
            (icon, format!("{}%", b.capacity))
        }
        Err(_) => ("ac-adapter-symbolic", "AC".to_string()),
    };
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(13);
    let lbl = Label::new(Some(&text));
    bx.append(&img);
    bx.append(&lbl);
    bx
}

