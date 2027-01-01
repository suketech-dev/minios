use std::cell::{Cell};
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};

use gtk4::prelude::*;
use gtk4::{
    gio, glib, Box as GtkBox, Button, Image, Label, MenuButton, Orientation, Popover,
    Scale,
};
use myos_core::audio::{self, AudioState};
use myos_core::brightness;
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


pub(crate) fn volume_icon_name(volume_percent: u8, muted: bool) -> &'static str {
    if muted {
        "audio-volume-muted-symbolic"
    } else {
        match volume_percent {
            67..=100 => "audio-volume-high-symbolic",
            33..=66 => "audio-volume-medium-symbolic",
            _ => "audio-volume-low-symbolic",
        }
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
    root.set_width_request(292);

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

    let br_hdr = GtkBox::new(Orientation::Horizontal, 8);
    br_hdr.set_margin_top(6);
    let br_title = Label::new(Some("Display"));
    br_title.add_css_class("bar-pop-title");
    br_title.set_xalign(0.0);
    br_title.set_hexpand(true);
    let br_val = Label::new(Some("--%"));
    br_val.add_css_class("bar-pop-status");
    br_hdr.append(&br_title);
    br_hdr.append(&br_val);
    let br_scale = Scale::with_range(Orientation::Horizontal, 5.0, 100.0, 1.0);
    br_scale.set_draw_value(false);
    br_scale.set_hexpand(true);
    br_scale.add_css_class("slider-orange");
    br_scale.add_css_class("bar-pop-scale");
    let br_syncing = Rc::new(Cell::new(false));
    let br_tx = latest_sender(|v| {
        let _ = brightness::set_percent(&SystemRunner, v);
    });
    {
        let (sy, vl, tx) = (Rc::clone(&br_syncing), br_val.clone(), br_tx.clone());
        br_scale.connect_value_changed(move |sc| {
            if sy.get() { return; }
            let pct = sc.value().round().clamp(5.0, 100.0) as u8;
            vl.set_text(&format!("{pct}%"));
            let _ = tx.send(pct);
        });
    }
    {
        let (bs, bv, bsy) = (br_scale.clone(), br_val.clone(), Rc::clone(&br_syncing));
        popover.connect_show(move |_| {
            let (bs2, bv2, bsy2) = (bs.clone(), bv.clone(), Rc::clone(&bsy));
            glib::spawn_future_local(async move {
                if let Ok(Ok(st)) = gio::spawn_blocking(|| brightness::get_state(&SystemRunner)).await {
                    bsy2.set(true);
                    bs2.set_value(f64::from(st.percent.max(5)));
                    bv2.set_text(&format!("{}%", st.percent));
                    bsy2.set(false);
                }
            });
        });
    }
    root.append(&hdr);
    root.append(&scale);
    root.append(&br_hdr);
    root.append(&br_scale);
    root.append(&sinks_lbl);
    root.append(&sinks_box);
    popover.set_child(Some(&root));

    let syncing = Rc::new(Cell::new(false));
    let vol_tx = latest_sender(|v| {
        let _ = audio::set_volume(&SystemRunner, v);
    });

    let btn = MenuButton::new();
    btn.set_property("child", &img);
    btn.set_tooltip_text(Some("Sound"));
    btn.add_css_class("bar-icon-btn");
    btn.set_popover(Some(&popover));

    {
        let (sync_c, val_c, mute_i, bar_i) = (
            Rc::clone(&syncing),
            val_lbl.clone(),
            mute_img.clone(),
            img.clone(),
        );
        scale.connect_value_changed(move |s| {
            let pct = s.value().round().clamp(0.0, 100.0) as u8;
            val_c.set_text(&format!("{pct}%"));
            if !sync_c.get() {
                let _ = vol_tx.send(pct);
                let icon = volume_icon_name(pct, pct == 0);
                bar_i.set_icon_name(Some(icon));
                mute_i.set_icon_name(Some(if pct == 0 {
                    "audio-volume-muted-symbolic"
                } else {
                    "audio-volume-high-symbolic"
                }));
            }
        });
    }

    let refresh_audio = {
        let (sc, vl, mi, sb, sl, sy, bi) = (
            scale.clone(),
            val_lbl.clone(),
            mute_img.clone(),
            sinks_box.clone(),
            sinks_lbl.clone(),
            Rc::clone(&syncing),
            img.clone(),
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
            bi.set_icon_name(Some(volume_icon_name(st.volume_percent, st.muted)));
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
                let (sc2, vl2, sb2, sy2, bi2) =
                    (sc.clone(), vl.clone(), sb.clone(), Rc::clone(&sy), bi.clone());
                b.connect_clicked(move |clicked| {
                    let _ = audio::set_default_sink(&SystemRunner, sink_id);
                    if let Ok(nst) = audio::get_state(&SystemRunner) {
                        sy2.set(true);
                        sc2.set_value(nst.volume_percent as f64);
                        vl2.set_text(&format!("{}%", nst.volume_percent));
                        bi2.set_icon_name(Some(volume_icon_name(nst.volume_percent, nst.muted)));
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
        let (r, btn_c) = (Rc::clone(&refresh_audio), btn.clone());
        popover.connect_show(move |_| {
            btn_c.set_has_tooltip(false);
            r();
        });
    }
    {
        let btn_c = btn.clone();
        popover.connect_closed(move |_| {
            btn_c.set_has_tooltip(true);
        });
    }
    {
        let r = Rc::clone(&refresh_audio);
        mute_btn.connect_clicked(move |_| {
            let _ = audio::toggle_mute(&SystemRunner);
            r();
        });
    }

    (btn, img)
}



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_sink_names() {
        assert_eq!(short_sink_name("Built-in Audio Analog Stereo"), "Speakers");
        assert_eq!(short_sink_name("HDMI"), "HDMI");
        assert!(short_sink_name("Very Long External Bluetooth Speaker Name").ends_with('…'));
    }

    #[test]
    fn maps_volume_icons() {
        assert_eq!(volume_icon_name(80, true), "audio-volume-muted-symbolic");
        assert_eq!(volume_icon_name(80, false), "audio-volume-high-symbolic");
        assert_eq!(volume_icon_name(50, false), "audio-volume-medium-symbolic");
        assert_eq!(volume_icon_name(10, false), "audio-volume-low-symbolic");
    }
}
