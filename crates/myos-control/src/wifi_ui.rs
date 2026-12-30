use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, Image, Label, Orientation};
use myos_core::{wifi, SystemRunner};

use crate::system::saved_wifi_names;

pub(crate) fn set_status(label: &Label, msg: &str) {
    label.set_text(msg);
    label.set_visible(!msg.is_empty());
}

thread_local!(static SCAN_GEN: Cell<u32> = const { Cell::new(0) });

fn connect_network(list: GtkBox, status_lbl: Label, ssid: String, pw: Option<String>) {
    list.set_sensitive(false);
    set_status(&status_lbl, &format!("Connecting to {ssid}…"));
    glib::spawn_future_local(async move {
        let name = ssid.clone();
        let res = gtk4::gio::spawn_blocking(move || {
            wifi::connect(&SystemRunner, &name, pw.as_deref()).map_err(|e| e.to_string())
        })
        .await;
        list.set_sensitive(true);
        match res {
            Ok(Ok(())) => {
                set_status(&status_lbl, &format!("Connected to {ssid}"));
                populate_wifi(&list, &status_lbl, None, false);
            }
            Ok(Err(e)) => set_status(&status_lbl, &e),
            Err(_) => set_status(&status_lbl, "Connect task failed"),
        }
    });
}

pub(crate) fn populate_wifi(list: &GtkBox, status_lbl: &Label, scan_btn: Option<Button>, force_rescan: bool) {
    let (list, status_lbl) = (list.clone(), status_lbl.clone());
    if let Some(ref b) = scan_btn {
        b.set_sensitive(false);
        b.set_label("Scanning…");
    }
    let id = SCAN_GEN.with(|g| {
        let next = g.get() + 1;
        g.set(next);
        next
    });
    while let Some(c) = list.first_child() {
        list.remove(&c);
    }
    let scanning = Label::new(Some("Scanning…"));
    scanning.add_css_class("wifi-hint");
    list.append(&scanning);

    glib::spawn_future_local(async move {
        let res = gtk4::gio::spawn_blocking(move || {
            if force_rescan {
                let _ = Command::new("nmcli").args(["dev", "wifi", "rescan"]).status();
            }
            let nets = wifi::list_networks(&SystemRunner).map_err(|e| e.to_string())?;
            let saved = saved_wifi_names();
            Ok::<_, String>((nets, saved))
        })
        .await;
        if let Some(ref b) = scan_btn {
            b.set_sensitive(true);
            b.set_label("Scan");
        }
        if SCAN_GEN.with(Cell::get) != id {
            return;
        }
        while let Some(c) = list.first_child() {
            list.remove(&c);
        }
        let (nets, saved) = match res {
            Ok(Ok(data)) => data,
            Ok(Err(e)) => return set_status(&status_lbl, &e),
            Err(_) => return set_status(&status_lbl, "Scan failed"),
        };

        if nets.is_empty() {
            let empty = Label::new(Some("No Wi-Fi networks found"));
            empty.add_css_class("launcher-item-sub");
            list.append(&empty);
            return;
        }

        let open_pw_box: Rc<RefCell<Option<GtkBox>>> = Rc::new(RefCell::new(None));

        for net in nets.into_iter().take(16) {
            let item_wrap = GtkBox::new(Orientation::Vertical, 6);

            let row = GtkBox::new(Orientation::Horizontal, 8);
            let level = match net.signal {
                75.. => "excellent",
                50.. => "good",
                25.. => "ok",
                _ => "weak",
            };
            row.append(&Image::from_icon_name(&format!(
                "network-wireless-signal-{level}-symbolic"
            )));
            let name = Label::new(Some(&net.ssid));
            name.set_xalign(0.0);
            name.set_hexpand(true);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row.append(&name);

            let sig = Label::new(Some(&format!("{}%", net.signal)));
            sig.add_css_class("wifi-sig");
            row.append(&sig);

            let needs_pw = !net.security.is_empty() && !saved.contains(&net.ssid);
            if !net.security.is_empty() {
                row.append(&Image::from_icon_name("changes-prevent-symbolic"));
            }
            if net.active {
                row.append(&Image::from_icon_name("object-select-symbolic"));
            }

            let btn = Button::new();
            btn.set_child(Some(&row));
            btn.add_css_class("launcher-item");
            if net.active {
                btn.add_css_class("ws-active");
            }
            item_wrap.append(&btn);

            if !net.active && needs_pw {
                let pw_row = GtkBox::new(Orientation::Horizontal, 6);
                pw_row.add_css_class("wifi-pw-row");
                pw_row.set_visible(false);

                let pw_entry = Entry::builder()
                    .placeholder_text("Enter password")
                    .visibility(false)
                    .hexpand(true)
                    .build();
                pw_entry.add_css_class("launcher-entry");

                let join_btn = Button::with_label("Join");
                join_btn.add_css_class("ctrl-pill-btn");

                pw_row.append(&pw_entry);
                pw_row.append(&join_btn);
                item_wrap.append(&pw_row);

                let ssid_enter = net.ssid.clone();
                let (l_e, s_e) = (list.clone(), status_lbl.clone());
                pw_entry.connect_activate(move |e| {
                    let pw = Some(e.text().to_string()).filter(|t| !t.is_empty());
                    connect_network(l_e.clone(), s_e.clone(), ssid_enter.clone(), pw);
                });

                let ssid_join = net.ssid.clone();
                let (l_j, s_j, e_j) = (list.clone(), status_lbl.clone(), pw_entry.clone());
                join_btn.connect_clicked(move |_| {
                    let pw = Some(e_j.text().to_string()).filter(|t| !t.is_empty());
                    connect_network(l_j.clone(), s_j.clone(), ssid_join.clone(), pw);
                });

                let pw_row_c = pw_row.clone();
                let pw_entry_c = pw_entry.clone();
                let open_ref = Rc::clone(&open_pw_box);
                btn.connect_clicked(move |_| {
                    let mut cur = open_ref.borrow_mut();
                    let was_visible = pw_row_c.is_visible();
                    if let Some(prev) = cur.take() {
                        prev.set_visible(false);
                    }
                    if !was_visible {
                        pw_row_c.set_visible(true);
                        pw_entry_c.grab_focus();
                        *cur = Some(pw_row_c.clone());
                    }
                });
            } else if !net.active {
                let ssid = net.ssid.clone();
                let (l, s) = (list.clone(), status_lbl.clone());
                btn.connect_clicked(move |_| {
                    connect_network(l.clone(), s.clone(), ssid.clone(), None);
                });
            }

            list.append(&item_wrap);
        }
        if !force_rescan && list.first_child().and_then(|c| c.next_sibling()).is_none() {
            let hint = Label::new(Some("Press Scan to find nearby networks"));
            hint.add_css_class("wifi-hint");
            hint.set_halign(Align::Center);
            list.append(&hint);
        }
    });
}

