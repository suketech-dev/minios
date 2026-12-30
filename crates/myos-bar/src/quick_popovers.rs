use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};

use gtk4::prelude::*;
use gtk4::{
    gio, glib, Align, Box as GtkBox, Button, Image, Label, MenuButton, Orientation, PasswordEntry,
    Popover, Scale, ScrolledWindow, Switch,
};
use myos_core::audio::{self, AudioState};
use myos_core::wifi::{self, WifiNetwork};
use myos_core::SystemRunner;

fn latest_sender(action: impl Fn(u8) + Send + 'static) -> Sender<u8> {
    let (tx, rx) = mpsc::channel::<u8>();
    std::thread::spawn(move || {
        while let Ok(mut v) = rx.recv() {
            while let Ok(next) = rx.try_recv() {
                v = next;
            }
            action(v);
        }
    });
    tx
}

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

pub(crate) fn short_sink_name(name: &str) -> String {
    let trimmed = name
        .replace("Built-in Audio ", "")
        .replace("Analog Stereo", "Speakers")
        .replace("Digital Stereo", "Digital");
    let s = trimmed.trim();
    if s.chars().count() > 16 {
        format!("{}…", s.chars().take(15).collect::<String>())
    } else {
        s.to_string()
    }
}

fn populate_wifi_list(
    list_box: &GtkBox,
    status_lbl: &Label,
    pw_box: &GtkBox,
    pw_entry: &PasswordEntry,
    pw_ssid: &Rc<RefCell<String>>,
    scan_btn: Option<&Button>,
) {
    if let Some(b) = scan_btn {
        b.set_sensitive(false);
    }
    status_lbl.set_text("Scanning…");
    let list_c = list_box.clone();
    let st_c = status_lbl.clone();
    let pw_box_c = pw_box.clone();
    let pw_entry_c = pw_entry.clone();
    let pw_ssid_c = Rc::clone(pw_ssid);
    let scan_c = scan_btn.cloned();

    glib::spawn_future_local(async move {
        let res = gio::spawn_blocking(|| {
            let enabled = wifi::is_enabled(&SystemRunner).unwrap_or(false);
            if !enabled {
                return Ok::<(bool, Vec<WifiNetwork>), String>((false, Vec::new()));
            }
            let nets = wifi::list_networks(&SystemRunner).map_err(|e| e.to_string())?;
            Ok((true, nets))
        })
        .await;

        if let Some(b) = scan_c {
            b.set_sensitive(true);
        }

        while let Some(child) = list_c.first_child() {
            list_c.remove(&child);
        }

        match res {
            Ok(Ok((false, _))) => {
                st_c.set_text("Wi-Fi is turned off");
            }
            Ok(Ok((true, nets))) => {
                if nets.is_empty() {
                    st_c.set_text("No networks found");
                    return;
                }
                let active_name = nets.iter().find(|n| n.active).map(|n| n.ssid.clone());
                match active_name {
                    Some(name) => st_c.set_text(&format!("Connected: {name}")),
                    None => st_c.set_text(&format!("{} networks available", nets.len())),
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
                    let pw_e = pw_entry_c.clone();
                    let pw_s = Rc::clone(&pw_ssid_c);
                    let list_r = list_c.clone();
                    let pw_b2 = pw_box_c.clone();
                    let pw_e2 = pw_entry_c.clone();
                    let pw_s2 = Rc::clone(&pw_ssid_c);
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
                                        &list_d, &st_done, &pw_b_d, &pw_e_d, &pw_s_d, None,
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
        .min_content_height(160)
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

    // Refresh whenever popover opens
    {
        let (lb, st, pb, pe, ps, sb, sw_c, sync_c) = (
            list_box.clone(),
            status_lbl.clone(),
            pw_box.clone(),
            pw_entry.clone(),
            Rc::clone(&pw_ssid),
            scan_btn.clone(),
            sw.clone(),
            Rc::clone(&syncing_sw),
        );
        popover.connect_show(move |_| {
            pb.set_visible(false);
            let (sw_d, sync_d) = (sw_c.clone(), Rc::clone(&sync_c));
            glib::spawn_future_local(async move {
                if let Ok(on) = gio::spawn_blocking(|| wifi::is_enabled(&SystemRunner).unwrap_or(false)).await {
                    sync_d.set(true);
                    sw_d.set_active(on);
                    sync_d.set(false);
                }
            });
            populate_wifi_list(&lb, &st, &pb, &pe, &ps, Some(&sb));
        });
    }

    // Scan button
    {
        let (lb, st, pb, pe, ps, sb) = (
            list_box.clone(),
            status_lbl.clone(),
            pw_box.clone(),
            pw_entry.clone(),
            Rc::clone(&pw_ssid),
            scan_btn.clone(),
        );
        scan_btn.connect_clicked(move |_| {
            populate_wifi_list(&lb, &st, &pb, &pe, &ps, Some(&sb));
        });
    }

    // Toggle Wi-Fi switch
    {
        let (lb, st, pb, pe, ps, sb, sync_c) = (
            list_box.clone(),
            status_lbl.clone(),
            pw_box.clone(),
            pw_entry.clone(),
            Rc::clone(&pw_ssid),
            scan_btn.clone(),
            Rc::clone(&syncing_sw),
        );
        sw.connect_state_set(move |sw_w, active| {
            if sync_c.get() {
                return glib::Propagation::Proceed;
            }
            sw_w.set_sensitive(false);
            let (sw_d, lb_d, st_d, pb_d, pe_d, ps_d, sb_d) = (
                sw_w.clone(),
                lb.clone(),
                st.clone(),
                pb.clone(),
                pe.clone(),
                Rc::clone(&ps),
                sb.clone(),
            );
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || wifi::set_enabled(&SystemRunner, active)).await;
                sw_d.set_sensitive(true);
                populate_wifi_list(&lb_d, &st_d, &pb_d, &pe_d, &ps_d, Some(&sb_d));
            });
            glib::Propagation::Proceed
        });
    }

    // Inline password join
    {
        let (pe, pb, ps, st, lb) = (
            pw_entry.clone(),
            pw_box.clone(),
            Rc::clone(&pw_ssid),
            status_lbl.clone(),
            list_box.clone(),
        );
        pw_join.connect_clicked(move |_| {
            let ssid = ps.borrow().clone();
            let pw = pe.text().to_string();
            if ssid.is_empty() || pw.is_empty() {
                return;
            }
            st.set_text(&format!("Connecting to {ssid}…"));
            let (st_d, pb_d, pe_d, ps_d, lb_d) =
                (st.clone(), pb.clone(), pe.clone(), Rc::clone(&ps), lb.clone());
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
                        populate_wifi_list(&lb_d, &st_d, &pb_d, &pe_d, &ps_d, None);
                    }
                    Ok(Err(e)) => st_d.set_text(&e),
                    Err(_) => st_d.set_text("Connection failed"),
                }
            });
        });
    }

    let btn = MenuButton::new();
    btn.set_property("child", &img);
    btn.set_tooltip_text(Some("Wi-Fi"));
    btn.add_css_class("bar-icon-btn");
    btn.set_popover(Some(&popover));
    (btn, img)
}

pub(crate) fn build_audio_menu_button() -> (MenuButton, Image) {
    let img = Image::from_icon_name("audio-volume-medium-symbolic");
    img.set_pixel_size(16);

    let popover = Popover::new();
    popover.add_css_class("bar-sys-popover");
    popover.set_has_arrow(false);
    popover.set_position(gtk4::PositionType::Bottom);
    popover.set_offset(0, 8);

    let root = GtkBox::new(Orientation::Vertical, 10);
    root.add_css_class("bar-pop-body");
    root.set_width_request(272);

    let hdr = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Sound"));
    title.add_css_class("bar-pop-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let val_lbl = Label::new(Some("--%"));
    val_lbl.add_css_class("bar-pop-val");

    let mute_img = Image::from_icon_name("audio-volume-high-symbolic");
    mute_img.set_pixel_size(14);
    let mute_btn = Button::new();
    mute_btn.set_child(Some(&mute_img));
    mute_btn.add_css_class("bar-pop-pill");
    mute_btn.set_tooltip_text(Some("Toggle Mute"));

    hdr.append(&title);
    hdr.append(&val_lbl);
    hdr.append(&mute_btn);

    let scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
    scale.set_draw_value(false);
    scale.set_hexpand(true);
    scale.add_css_class("slider-blue");
    scale.add_css_class("bar-pop-scale");

    let sinks_lbl = Label::new(Some("Output"));
    sinks_lbl.add_css_class("bar-pop-status");
    sinks_lbl.set_xalign(0.0);

    let sinks_box = GtkBox::new(Orientation::Vertical, 4);

    root.append(&hdr);
    root.append(&scale);
    root.append(&sinks_lbl);
    root.append(&sinks_box);
    popover.set_child(Some(&root));

    let syncing = Rc::new(Cell::new(false));
    let vol_tx = latest_sender(|v| {
        let _ = audio::set_volume(&SystemRunner, v);
    });

    {
        let (sync_c, val_c, mute_i) = (Rc::clone(&syncing), val_lbl.clone(), mute_img.clone());
        scale.connect_value_changed(move |s| {
            let pct = s.value().round().clamp(0.0, 100.0) as u8;
            val_c.set_text(&format!("{pct}%"));
            if !sync_c.get() {
                let _ = vol_tx.send(pct);
                if pct == 0 {
                    mute_i.set_icon_name(Some("audio-volume-muted-symbolic"));
                } else {
                    mute_i.set_icon_name(Some("audio-volume-high-symbolic"));
                }
            }
        });
    }

    let refresh_audio = {
        let (sc, vl, mi, sb, sl, sy) = (
            scale.clone(),
            val_lbl.clone(),
            mute_img.clone(),
            sinks_box.clone(),
            sinks_lbl.clone(),
            Rc::clone(&syncing),
        );
        Rc::new(move || {
            let st = audio::get_state(&SystemRunner).unwrap_or(AudioState {
                volume_percent: 50,
                muted: false,
            });
            sy.set(true);
            sc.set_value(st.volume_percent as f64);
            vl.set_text(if st.muted {
                "Muted".to_string()
            } else {
                format!("{}%", st.volume_percent)
            }
            .as_str());
            mi.set_icon_name(Some(if st.muted || st.volume_percent == 0 {
                "audio-volume-muted-symbolic"
            } else {
                "audio-volume-high-symbolic"
            }));
            sy.set(false);

            while let Some(child) = sb.first_child() {
                sb.remove(&child);
            }
            let sinks = audio::list_sinks(&SystemRunner).unwrap_or_default();
            sl.set_visible(!sinks.is_empty());
            for sink in sinks {
                let b = Button::new();
                b.add_css_class("bar-pop-row");
                if sink.is_default {
                    b.add_css_class("is-active");
                }
                let row = GtkBox::new(Orientation::Horizontal, 8);
                let l = Label::new(Some(&short_sink_name(&sink.name)));
                l.set_xalign(0.0);
                l.set_hexpand(true);
                l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                row.append(&l);
                if sink.is_default {
                    let chk = Image::from_icon_name("object-select-symbolic");
                    chk.set_pixel_size(13);
                    row.append(&chk);
                }
                b.set_child(Some(&row));
                b.set_tooltip_text(Some(&sink.name));

                let sink_id = sink.id;
                let (sc2, vl2, sb2, sy2) = (sc.clone(), vl.clone(), sb.clone(), Rc::clone(&sy));
                b.connect_clicked(move |clicked| {
                    let _ = audio::set_default_sink(&SystemRunner, sink_id);
                    if let Ok(nst) = audio::get_state(&SystemRunner) {
                        sy2.set(true);
                        sc2.set_value(nst.volume_percent as f64);
                        vl2.set_text(&format!("{}%", nst.volume_percent));
                        sy2.set(false);
                    }
                    let mut child = sb2.first_child();
                    while let Some(w) = child {
                        w.remove_css_class("is-active");
                        child = w.next_sibling();
                    }
                    clicked.add_css_class("is-active");
                });
                sb.append(&b);
            }
        })
    };

    {
        let r = Rc::clone(&refresh_audio);
        popover.connect_show(move |_| r());
    }
    {
        let r = Rc::clone(&refresh_audio);
        mute_btn.connect_clicked(move |_| {
            let _ = audio::toggle_mute(&SystemRunner);
            r();
        });
    }

    let btn = MenuButton::new();
    btn.set_property("child", &img);
    btn.set_tooltip_text(Some("Sound"));
    btn.add_css_class("bar-icon-btn");
    btn.set_popover(Some(&popover));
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

    #[test]
    fn shortens_sink_names() {
        assert_eq!(short_sink_name("Built-in Audio Analog Stereo"), "Speakers");
        assert_eq!(short_sink_name("HDMI"), "HDMI");
        assert!(short_sink_name("Very Long External Bluetooth Speaker Name").ends_with('…'));
    }
}
