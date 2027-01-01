use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    gio, glib, Align, Box as GtkBox, Button, Image, Label, MenuButton, Orientation, PasswordEntry,
    Popover, ScrolledWindow, Switch,
};
use myos_core::wifi::{self, WifiNetwork};
use myos_core::SystemRunner;

pub(crate) fn wifi_signal_icon(signal: u8) -> &'static str {
    if signal >= 75 {
        "network-wireless-signal-excellent-symbolic"
    } else if signal >= 50 {
        "network-wireless-signal-good-symbolic"
    } else if signal >= 25 {
        "network-wireless-signal-ok-symbolic"
    } else {
        "network-wireless-signal-weak-symbolic"
    }
}


fn populate_wifi_list(
    list_box: &GtkBox,
    status_lbl: &Label,
    pw_box: &GtkBox,
    pw_entry: &PasswordEntry,
    pw_ssid: &Rc<RefCell<String>>,
    scan_btn: Option<&Button>,
    bar_img: &Image,
) {
    populate_wifi_list_opts(list_box, status_lbl, pw_box, pw_entry, pw_ssid, scan_btn, bar_img, false);
}

#[allow(clippy::too_many_arguments)]
fn populate_wifi_list_opts(
    list_box: &GtkBox,
    status_lbl: &Label,
    pw_box: &GtkBox,
    pw_entry: &PasswordEntry,
    pw_ssid: &Rc<RefCell<String>>,
    scan_btn: Option<&Button>,
    bar_img: &Image,
    rescan: bool,
) {
    if let Some(b) = scan_btn {
        b.set_sensitive(false);
        if rescan {
            b.set_label("Scanning…");
        }
    }
    status_lbl.set_text("Scanning…");
    let list_c = list_box.clone();
    let st_c = status_lbl.clone();
    let pw_box_c = pw_box.clone();
    let pw_entry_c = pw_entry.clone();
    let pw_ssid_c = Rc::clone(pw_ssid);
    let scan_c = scan_btn.cloned();
    let bar_img_c = bar_img.clone();

    glib::spawn_future_local(async move {
        let res = gio::spawn_blocking(move || {
            let enabled = wifi::is_enabled(&SystemRunner).unwrap_or(false);
            if !enabled {
                return Ok::<(bool, Vec<WifiNetwork>), String>((false, Vec::new()));
            }
            let nets = if rescan {
                wifi::rescan_and_list(&SystemRunner)
            } else {
                wifi::list_networks(&SystemRunner)
            }
            .map_err(|e| e.to_string())?;
            Ok((true, nets))
        })
        .await;

        if let Some(b) = scan_c {
            b.set_label("Scan");
            b.set_sensitive(true);
        }

        while let Some(child) = list_c.first_child() {
            list_c.remove(&child);
        }

        match res {
            Ok(Ok((false, _))) => {
                bar_img_c.set_icon_name(Some("network-wireless-offline-symbolic"));
                st_c.set_text("Wi-Fi is turned off");
            }
            Ok(Ok((true, nets))) => {
                if nets.is_empty() {
                    bar_img_c.set_icon_name(Some("network-wireless-signal-none-symbolic"));
                    st_c.set_text("No networks found");
                    return;
                }
                let active_net = nets.iter().find(|n| n.active).map(|n| (n.ssid.clone(), n.signal));
                match active_net {
                    Some((name, sig)) => {
                        bar_img_c.set_icon_name(Some(wifi_signal_icon(sig)));
                        st_c.set_text(&format!("Connected: {name}"));
                    }
                    None => {
                        bar_img_c.set_icon_name(Some("network-wireless-signal-none-symbolic"));
                        st_c.set_text(&format!("{} networks available", nets.len()));
                    }
                }
                for net in nets.into_iter().take(12) {
                    let row_btn = Button::new();
                    row_btn.add_css_class("bar-pop-row");
                    if net.active {
                        row_btn.add_css_class("is-active");
                    }
                    let row = GtkBox::new(Orientation::Horizontal, 8);
                    let sig = Image::from_icon_name(wifi_signal_icon(net.signal));
                    sig.set_pixel_size(14);
                    let lbl = Label::new(Some(&net.ssid));
                    lbl.set_xalign(0.0);
                    lbl.set_hexpand(true);
                    lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    row.append(&sig);
                    row.append(&lbl);
                    if !net.security.trim().is_empty() && net.security.trim() != "--" {
                        let lock = Image::from_icon_name("channel-secure-symbolic");
                        lock.set_pixel_size(12);
                        lock.add_css_class("bar-pop-muted");
                        row.append(&lock);
                    }
                    if net.active {
                        let check = Image::from_icon_name("object-select-symbolic");
                        check.set_pixel_size(13);
                        row.append(&check);
                    }
                    row_btn.set_child(Some(&row));

                    let ssid = net.ssid.clone();
                    let secured = !net.security.trim().is_empty() && net.security.trim() != "--";
                    let st_click = st_c.clone();
                    let pw_b = pw_box_c.clone();
                    let list_r = list_c.clone();
                    let pw_b2 = pw_box_c.clone();
                    let pw_e2 = pw_entry_c.clone();
                    let pw_s2 = Rc::clone(&pw_ssid_c);
                    let bar_i2 = bar_img_c.clone();
                    row_btn.connect_clicked(move |_| {
                        if net.active {
                            st_click.set_text(&format!("Already connected to {ssid}"));
                            return;
                        }
                        pw_b.set_visible(false);
                        st_click.set_text(&format!("Connecting to {ssid}…"));
                        let s_task = ssid.clone();
                        let st_done = st_click.clone();
                        let pw_b_d = pw_b2.clone();
                        let pw_e_d = pw_e2.clone();
                        let pw_s_d = Rc::clone(&pw_s2);
                        let list_d = list_r.clone();
                        let bar_i_d = bar_i2.clone();
                        glib::spawn_future_local(async move {
                            let s_bg = s_task.clone();
                            let conn = gio::spawn_blocking(move || {
                                wifi::connect(&SystemRunner, &s_bg, None).map_err(|e| e.to_string())
                            })
                            .await;
                            match conn {
                                Ok(Ok(())) => {
                                    st_done.set_text(&format!("Connected: {s_task}"));
                                    populate_wifi_list(
                                        &list_d, &st_done, &pw_b_d, &pw_e_d, &pw_s_d, None, &bar_i_d,
                                    );
                                }
                                _ if secured => {
                                    *pw_s_d.borrow_mut() = s_task.clone();
                                    pw_e_d.set_text("");
                                    pw_b_d.set_visible(true);
                                    pw_e_d.grab_focus();
                                    st_done.set_text(&format!("Enter password for {s_task}"));
                                }
                                Ok(Err(e)) => st_done.set_text(&e),
                                Err(_) => st_done.set_text("Connection failed"),
                            }
                        });
                    });
                    list_c.append(&row_btn);
                }
            }
            Ok(Err(e)) => st_c.set_text(&e),
            Err(_) => st_c.set_text("Scan failed"),
        }
    });
}

pub(crate) fn build_wifi_menu_button() -> (MenuButton, Image) {
    let img = Image::from_icon_name("network-wireless-signal-none-symbolic");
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
    let title = Label::new(Some("Wi-Fi"));
    title.add_css_class("bar-pop-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let scan_btn = Button::with_label("Scan");
    scan_btn.add_css_class("bar-pop-pill");
    let sw = Switch::new();
    sw.set_valign(Align::Center);

    hdr.append(&title);
    hdr.append(&scan_btn);
    hdr.append(&sw);

    let status_lbl = Label::new(Some("Ready"));
    status_lbl.add_css_class("bar-pop-status");
    status_lbl.set_xalign(0.0);
    status_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    let pw_box = GtkBox::new(Orientation::Horizontal, 6);
    pw_box.set_visible(false);
    let pw_entry = PasswordEntry::new();
    pw_entry.set_hexpand(true);
    pw_entry.set_show_peek_icon(true);
    pw_entry.set_property("placeholder-text", "Password");
    let pw_join = Button::with_label("Join");
    pw_join.add_css_class("bar-pop-pill");
    pw_box.append(&pw_entry);
    pw_box.append(&pw_join);

    let list_box = GtkBox::new(Orientation::Vertical, 3);
    let placeholder = Label::new(Some("Loading networks…"));
    placeholder.add_css_class("bar-pop-status");
    placeholder.set_xalign(0.0);
    list_box.append(&placeholder);

    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(260)
        .child(&list_box)
        .build();

    root.append(&hdr);
    root.append(&status_lbl);
    root.append(&pw_box);
    root.append(&scroll);
    popover.set_child(Some(&root));

    let pw_ssid: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let syncing_sw = Rc::new(Cell::new(false));

    let btn = MenuButton::new();
    btn.set_property("child", &img);
    btn.set_tooltip_text(Some("Wi-Fi"));
    btn.add_css_class("bar-icon-btn");
    btn.set_popover(Some(&popover));

    // Refresh whenever popover opens & hide tooltip so it never overlaps popover
    {
        let (lb, st, pb, pe, ps, sb, sw_c, sync_c, bi, btn_c) = (
            list_box.clone(),
            status_lbl.clone(),
            pw_box.clone(),
            pw_entry.clone(),
            Rc::clone(&pw_ssid),
            scan_btn.clone(),
            sw.clone(),
            Rc::clone(&syncing_sw),
            img.clone(),
            btn.clone(),
        );
        popover.connect_show(move |_| {
            btn_c.set_has_tooltip(false);
            pb.set_visible(false);
            let (sw_d, sync_d) = (sw_c.clone(), Rc::clone(&sync_c));
            glib::spawn_future_local(async move {
                if let Ok(on) = gio::spawn_blocking(|| wifi::is_enabled(&SystemRunner).unwrap_or(false)).await {
                    sync_d.set(true);
                    sw_d.set_active(on);
                    sync_d.set(false);
                }
            });
            populate_wifi_list(&lb, &st, &pb, &pe, &ps, Some(&sb), &bi);
        });
    }
    {
        let btn_c = btn.clone();
        popover.connect_closed(move |_| {
            btn_c.set_has_tooltip(true);
        });
    }

    // Scan button
    {
        let (lb, st, pb, pe, ps, sb, bi) = (
            list_box.clone(),
            status_lbl.clone(),
            pw_box.clone(),
            pw_entry.clone(),
            Rc::clone(&pw_ssid),
            scan_btn.clone(),
            img.clone(),
        );
        scan_btn.connect_clicked(move |_| {
            populate_wifi_list_opts(&lb, &st, &pb, &pe, &ps, Some(&sb), &bi, true);
        });
    }

    // Toggle Wi-Fi switch
    {
        let (lb, st, pb, pe, ps, sb, sync_c, bi) = (
            list_box.clone(),
            status_lbl.clone(),
            pw_box.clone(),
            pw_entry.clone(),
            Rc::clone(&pw_ssid),
            scan_btn.clone(),
            Rc::clone(&syncing_sw),
            img.clone(),
        );
        sw.connect_state_set(move |sw_w, active| {
            if sync_c.get() {
                return glib::Propagation::Proceed;
            }
            sw_w.set_sensitive(false);
            let (sw_d, lb_d, st_d, pb_d, pe_d, ps_d, sb_d, bi_d) = (
                sw_w.clone(),
                lb.clone(),
                st.clone(),
                pb.clone(),
                pe.clone(),
                Rc::clone(&ps),
                sb.clone(),
                bi.clone(),
            );
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || wifi::set_enabled(&SystemRunner, active)).await;
                sw_d.set_sensitive(true);
                populate_wifi_list(&lb_d, &st_d, &pb_d, &pe_d, &ps_d, Some(&sb_d), &bi_d);
            });
            glib::Propagation::Proceed
        });
    }

    // Inline password join
    {
        let (pe, pb, ps, st, lb, bi) = (
            pw_entry.clone(),
            pw_box.clone(),
            Rc::clone(&pw_ssid),
            status_lbl.clone(),
            list_box.clone(),
            img.clone(),
        );
        pw_join.connect_clicked(move |_| {
            let ssid = ps.borrow().clone();
            let pw = pe.text().to_string();
            if ssid.is_empty() || pw.is_empty() {
                return;
            }
            st.set_text(&format!("Connecting to {ssid}…"));
            let (st_d, pb_d, pe_d, ps_d, lb_d, bi_d) = (
                st.clone(),
                pb.clone(),
                pe.clone(),
                Rc::clone(&ps),
                lb.clone(),
                bi.clone(),
            );
            glib::spawn_future_local(async move {
                let s_bg = ssid.clone();
                let res = gio::spawn_blocking(move || {
                    wifi::connect(&SystemRunner, &s_bg, Some(&pw)).map_err(|e| e.to_string())
                })
                .await;
                match res {
                    Ok(Ok(())) => {
                        pb_d.set_visible(false);
                        st_d.set_text(&format!("Connected: {ssid}"));
                        populate_wifi_list(&lb_d, &st_d, &pb_d, &pe_d, &ps_d, None, &bi_d);
                    }
                    Ok(Err(e)) => st_d.set_text(&e),
                    Err(_) => st_d.set_text("Connection failed"),
                }
            });
        });
    }

    (btn, img)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_wifi_signal_icons() {
        assert_eq!(wifi_signal_icon(90), "network-wireless-signal-excellent-symbolic");
        assert_eq!(wifi_signal_icon(60), "network-wireless-signal-good-symbolic");
        assert_eq!(wifi_signal_icon(30), "network-wireless-signal-ok-symbolic");
        assert_eq!(wifi_signal_icon(10), "network-wireless-signal-weak-symbolic");
    }
}
