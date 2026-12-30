use std::cell::RefCell;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Application, ApplicationWindow, Box as GtkBox, Button, Label, Orientation, Overlay};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use myos_core::power::{self, PowerAction};
use myos_core::SystemRunner;

use crate::blur::capture_blurred_backdrop;

pub(crate) fn parse_preview_modal(mode: &str) -> Option<(PowerAction, &'static str, &'static str)> {
    match mode.trim().to_ascii_lowercase().as_str() {
        "reboot" => Some((PowerAction::Reboot, "Reboot MiniOS?", "Reboot")),
        "shutdown" => Some((PowerAction::PowerOff, "Shut Down MiniOS?", "Shut Down")),
        _ => None,
    }
}

pub(crate) fn run_power_modal(app: &Application) {
    let blurred_bg = capture_blurred_backdrop();
    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Power")
        .build();
    window.add_css_class("dim");
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(e, true);
    }
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    let mode = std::env::var("MINIOS_PREVIEW_MODAL").unwrap_or_default();
    let (action, title_txt, ok_txt) =
        parse_preview_modal(&mode).unwrap_or((PowerAction::PowerOff, "Shut Down MiniOS?", "Shut Down"));

    let card = GtkBox::new(Orientation::Vertical, 10);
    card.add_css_class("confirm-dialog");
    card.set_halign(Align::Center);
    card.set_valign(Align::Center);
    card.set_size_request(360, -1);

    let title = Label::new(Some(title_txt));
    title.add_css_class("confirm-title");
    title.set_xalign(0.0);
    let body = Label::new(Some("Unsaved work will be lost."));
    body.add_css_class("confirm-body");
    body.set_xalign(0.0);

    let btns = GtkBox::new(Orientation::Horizontal, 10);
    btns.add_css_class("confirm-actions");
    btns.set_homogeneous(true);
    let cancel_btn = Button::with_label("Cancel");
    cancel_btn.add_css_class("confirm-cancel-btn");
    let ok_btn = Button::with_label(ok_txt);
    ok_btn.add_css_class("confirm-danger-btn");
    btns.append(&cancel_btn);
    btns.append(&ok_btn);

    card.append(&title);
    card.append(&body);
    card.append(&btns);

    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("confirm-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);
    backdrop.append(&card);

    let pending = Rc::new(RefCell::new(Some(action)));
    let wc = window.clone();
    cancel_btn.connect_clicked(move |_| wc.close());
    let (wo, po) = (window.clone(), Rc::clone(&pending));
    ok_btn.connect_clicked(move |_| {
        if let Some(act) = po.borrow_mut().take() {
            let _ = power::execute(&SystemRunner, act);
        }
        wo.close();
    });

    let key = gtk4::EventControllerKey::new();
    let wk = window.clone();
    key.connect_key_pressed(move |_, k, _, _| {
        if k == gtk4::gdk::Key::Escape {
            wk.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key);

    if let Some(tex) = blurred_bg {
        let root = Overlay::new();
        let bg = gtk4::Picture::for_paintable(&tex);
        bg.set_hexpand(true);
        bg.set_vexpand(true);
        bg.set_can_shrink(true);
        bg.set_can_target(false);
        let scrim = GtkBox::new(Orientation::Vertical, 0);
        scrim.add_css_class("ctrl-blur-scrim");
        scrim.set_hexpand(true);
        scrim.set_vexpand(true);
        scrim.set_can_target(false);
        root.set_child(Some(&bg));
        root.add_overlay(&scrim);
        root.add_overlay(&backdrop);
        window.set_child(Some(&root));
    } else {
        window.set_child(Some(&backdrop));
    }
    window.present();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_modal_parses_reboot_and_shutdown() {
        let (a1, t1, c1) = parse_preview_modal("reboot").unwrap();
        assert_eq!(a1, PowerAction::Reboot);
        assert!(t1.contains("Reboot"));
        assert_eq!(c1, "Reboot");
        let (a2, t2, c2) = parse_preview_modal("SHUTDOWN").unwrap();
        assert_eq!(a2, PowerAction::PowerOff);
        assert!(t2.contains("Shut Down"));
        assert_eq!(c2, "Shut Down");
        assert!(parse_preview_modal("").is_none());
    }
}
