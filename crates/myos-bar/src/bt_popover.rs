use std::cell::Cell;
use std::process::Command;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Image, Label, MenuButton, Orientation, Popover, ScrolledWindow, Switch};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BtDevice {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
}

use myos_core::proc::cmd_out;

pub(crate) fn parse_bt_devices(all: &str, paired_out: &str, connected_out: &str) -> Vec<BtDevice> {
    fn macs_from(out: &str) -> Vec<&str> {
        out.lines()
            .filter_map(|l| l.strip_prefix("Device ").and_then(|r| r.split_whitespace().next()))
            .collect()
    }
    let paired_macs = macs_from(paired_out);
    let conn_macs = macs_from(connected_out);
    let mut devs: Vec<BtDevice> = all
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("Device ")?;
            let (mac, name) = rest.split_once(' ')?;
            let connected = conn_macs.contains(&mac);
            let paired = connected || paired_macs.contains(&mac);
            Some(BtDevice {
                mac: mac.to_string(),
                name: name.trim().to_string(),
                paired,
                connected,
            })
        })
        .collect();
    devs.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    devs
}

pub(crate) fn bt_icon_name(powered: bool, connected_count: usize) -> &'static str {
    if !powered {
        "bluetooth-disabled-symbolic"
    } else if connected_count > 0 {
        "bluetooth-active-symbolic"
    } else {
        "bluetooth-symbolic"
    }
}

fn probe_bt() -> (bool, Vec<BtDevice>) {
    let powered = cmd_out("bluetoothctl", &["show"]).contains("Powered: yes");
    let devs = if powered {
        parse_bt_devices(
            &cmd_out("bluetoothctl", &["devices"]),
            &cmd_out("bluetoothctl", &["devices", "Paired"]),
            &cmd_out("bluetoothctl", &["devices", "Connected"]),
        )
    } else {
        Vec::new()
    };
    (powered, devs)
}

pub(crate) fn refresh_bt_icon_async(btn: &MenuButton, img: &Image, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let (b, im, fl) = (btn.clone(), img.clone(), Rc::clone(busy));
    glib::spawn_future_local(async move {
        let res = gio::spawn_blocking(probe_bt).await;
        fl.set(false);
        if let Ok((powered, devs)) = res {
            let cnt = devs.iter().filter(|d| d.connected).count();
            im.set_icon_name(Some(bt_icon_name(powered, cnt)));
            if b.popover().is_none_or(|p| !p.is_visible()) {
                let tip = if !powered {
                    "Bluetooth: Off".to_string()
                } else if cnt > 0 {
                    format!("Bluetooth: {cnt} connected")
                } else {
                    "Bluetooth: On".to_string()
                };
                b.set_tooltip_text(Some(&tip));
            }
        }
    });
}

pub(crate) fn build_bt_menu_button() -> (MenuButton, Image) {
    let img = Image::from_icon_name("bluetooth-symbolic");
    img.set_pixel_size(16);

    let popover = Popover::new();
    popover.add_css_class("bar-sys-popover");
    popover.set_has_arrow(false);
    popover.set_position(gtk4::PositionType::Bottom);
    popover.set_offset(0, 8);

    let root = GtkBox::new(Orientation::Vertical, 8);
    root.add_css_class("bar-pop-body");
    root.set_width_request(292);

    let hdr = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Bluetooth"));
    title.add_css_class("bar-pop-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let ref_btn = Button::with_label("Scan");
    ref_btn.add_css_class("bar-pop-pill");
    let sw = Switch::new();
    sw.set_valign(Align::Center);

    hdr.append(&title);
    hdr.append(&ref_btn);
    hdr.append(&sw);

    let status_lbl = Label::new(Some("Ready"));
    status_lbl.add_css_class("bar-pop-status");
    status_lbl.set_xalign(0.0);

    let list_box = GtkBox::new(Orientation::Vertical, 3);
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(240)
        .child(&list_box)
        .build();

    root.append(&hdr);
    root.append(&status_lbl);
    root.append(&scroll);
    root.append(&crate::quick_popovers::build_settings_footer("Bluetooth Settings…", "network", &popover));
    popover.set_child(Some(&root));

    let btn = MenuButton::new();
    btn.add_css_class("bar-icon-btn");
    btn.set_property("child", &img);
    btn.set_popover(Some(&popover));
    btn.set_tooltip_text(Some("Bluetooth"));

    let busy = Rc::new(Cell::new(false));
    let syncing_sw = Rc::new(Cell::new(false));

    let populate: Rc<dyn Fn()> = {
        let (lb, sl, sw_c, im_c, fl, sy) = (
            list_box.clone(), status_lbl.clone(), sw.clone(), img.clone(),
            Rc::clone(&busy), Rc::clone(&syncing_sw),
        );
        Rc::new(move || {
            if fl.replace(true) { return; }
            sl.set_text("Refreshing…");
            let (lb, sl, sw_c, im_c, fl, sy) = (
                lb.clone(), sl.clone(), sw_c.clone(), im_c.clone(), Rc::clone(&fl), Rc::clone(&sy),
            );
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(probe_bt).await;
                fl.set(false);
                while let Some(c) = lb.first_child() { lb.remove(&c); }
                let Ok((powered, devs)) = res else {
                    sl.set_text("Bluetooth unavailable");
                    return;
                };
                sy.set(true);
                sw_c.set_active(powered);
                sy.set(false);
                let cnt = devs.iter().filter(|d| d.connected).count();
                im_c.set_icon_name(Some(bt_icon_name(powered, cnt)));
                if !powered {
                    sl.set_text("Bluetooth is off");
                    return;
                }
                sl.set_text(&if cnt > 0 { format!("{cnt} connected") } else { "Paired devices".to_string() });
                if devs.is_empty() {
                    let e = Label::new(Some("No devices found — click Scan"));
                    e.add_css_class("bar-pop-status");
                    e.set_xalign(0.0);
                    lb.append(&e);
                    return;
                }
                for d in devs {
                    let row_b = Button::new();
                    row_b.add_css_class("bar-pop-row");
                    let r = GtkBox::new(Orientation::Horizontal, 8);
                    let nm = Label::new(Some(&d.name));
                    nm.set_xalign(0.0);
                    nm.set_hexpand(true);
                    nm.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    let st = Label::new(Some(if d.connected { "Connected" } else if d.paired { "Connect" } else { "Pair" }));
                    st.add_css_class("bar-pop-status");
                    r.append(&nm);
                    r.append(&st);
                    row_b.set_child(Some(&r));
                    let (mac, paired, conn, sl2, im2, st_lbl) = (d.mac.clone(), d.paired, d.connected, sl.clone(), im_c.clone(), st.clone());
                    row_b.connect_clicked(move |_| {
                        let msg = if conn { "Disconnecting…" } else if paired { "Connecting…" } else { "Pairing…" };
                        sl2.set_text(msg);
                        let (m, sl3, im3, stl) = (mac.clone(), sl2.clone(), im2.clone(), st_lbl.clone());
                        glib::spawn_future_local(async move {
                            let ok = gio::spawn_blocking(move || {
                                if conn {
                                    Command::new("bluetoothctl").args(["disconnect", &m]).status().map(|s| s.success()).unwrap_or(false)
                                } else if paired {
                                    Command::new("bluetoothctl").args(["connect", &m]).status().map(|s| s.success()).unwrap_or(false)
                                } else {
                                    let p_ok = Command::new("bluetoothctl").args(["pair", &m]).status().map(|s| s.success()).unwrap_or(false);
                                    if p_ok {
                                        let _ = Command::new("bluetoothctl").args(["trust", &m]).status();
                                        Command::new("bluetoothctl").args(["connect", &m]).status().map(|s| s.success()).unwrap_or(false)
                                    } else {
                                        false
                                    }
                                }
                            }).await.unwrap_or(false);
                            if ok {
                                let next_conn = !conn;
                                stl.set_text(if next_conn { "Connected" } else { "Connect" });
                                sl3.set_text(if next_conn { "Connected" } else { "Disconnected" });
                                im3.set_icon_name(Some(bt_icon_name(true, usize::from(next_conn))));
                            } else {
                                sl3.set_text(if !paired { "Pair failed" } else { "Action failed" });
                            }
                        });
                    });
                    lb.append(&row_b);
                }
            });
        })
    };

    {
        let pop_fn = Rc::clone(&populate);
        let b_c = btn.clone();
        popover.connect_show(move |_| {
            b_c.set_has_tooltip(false);
            pop_fn();
        });
    }
    {
        let b_c = btn.clone();
        popover.connect_closed(move |_| b_c.set_has_tooltip(true));
    }
    {
        let pop_fn = Rc::clone(&populate);
        let sl_scan = status_lbl.clone();
        ref_btn.connect_clicked(move |b| {
            b.set_sensitive(false);
            sl_scan.set_text("Scanning (5s)…");
            let (b2, pop_c) = (b.clone(), Rc::clone(&pop_fn));
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(|| {
                    let _ = Command::new("bluetoothctl").args(["--timeout", "5", "scan", "on"]).status();
                }).await;
                b2.set_sensitive(true);
                pop_c();
            });
        });
    }
    {
        let sy = Rc::clone(&syncing_sw);
        let pop_fn = Rc::clone(&populate);
        let im_c = img.clone();
        sw.connect_state_set(move |_, active| {
            if sy.get() { return glib::Propagation::Proceed; }
            let arg = if active { "on" } else { "off" };
            im_c.set_icon_name(Some(bt_icon_name(active, 0)));
            let pop_c = Rc::clone(&pop_fn);
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let _ = Command::new("bluetoothctl").args(["power", arg]).status();
                }).await;
                pop_c();
            });
            glib::Propagation::Proceed
        });
    }

    (btn, img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bt_devices_and_sorts_connected_first() {
        let all = "Device AA:BB:CC:11:22:33 AirPods Pro\nDevice DD:EE:FF:44:55:66 MX Master 3\n";
        let conn = "Device DD:EE:FF:44:55:66 MX Master 3\n";
        let paired = "Device AA:BB:CC:11:22:33 AirPods Pro
Device DD:EE:FF:44:55:66 MX Master 3
";
        let list = parse_bt_devices(&format!("{all}Device 11:22:33:44:55:66 New Speaker
"), paired, conn);
        assert_eq!(list.len(), 3);
        assert!(list[1].paired && !list[1].connected);
        assert_eq!(list[2].name, "New Speaker");
        assert!(!list[2].paired);
        assert_eq!(list[0].name, "MX Master 3");
        assert!(list[0].connected);
        assert_eq!(list[1].name, "AirPods Pro");
        assert!(!list[1].connected);
    }

    #[test]
    fn maps_bt_icons() {
        assert_eq!(bt_icon_name(false, 0), "bluetooth-disabled-symbolic");
        assert_eq!(bt_icon_name(true, 0), "bluetooth-symbolic");
        assert_eq!(bt_icon_name(true, 2), "bluetooth-active-symbolic");
    }
}
