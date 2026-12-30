use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, Switch};
use myos_core::proc::{cmd_out, cmd_out_any, home_dir};
use myos_core::{audio, SystemRunner};

use crate::pages::page_shell;
use crate::system::{latest_sender, mic_is_muted, mic_toggle_mute};
use crate::widgets::{make_card, set_status, slider_block};

pub(crate) fn rewrite_xml_bool(xml: &str, tag: &str, enabled: bool) -> String {
    let val = if enabled { "yes" } else { "no" };
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let (Some(a), Some(b)) = (xml.find(&open), xml.find(&close)) {
        if a < b {
            let mut out = String::with_capacity(xml.len() + 4);
            out.push_str(&xml[..a + open.len()]);
            out.push_str(val);
            out.push_str(&xml[b..]);
            return out;
        }
    }
    xml.to_string()
}

fn read_xml_bool(xml: &str, tag: &str, default_val: bool) -> bool {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let (Some(a), Some(b)) = (xml.find(&open), xml.find(&close)) {
        if a < b {
            return xml[a + open.len()..b].trim().eq_ignore_ascii_case("yes");
        }
    }
    default_val
}

pub(crate) fn build_trackpad_card(status_lbl: &Label) -> GtkBox {
    let card = make_card(10);
    let t = Label::new(Some("Trackpad"));
    t.add_css_class("section-title");
    t.set_xalign(0.0);
    card.append(&t);

    let rc_path: PathBuf = home_dir().join(".config/labwc/rc.xml");
    let xml = std::fs::read_to_string(&rc_path).unwrap_or_default();

    for (title, sub, tag, def) in [
        ("Natural Scrolling", "Content tracks finger movement", "naturalScroll", true),
        ("Tap to Click", "Tap trackpad with one finger to click", "tap", true),
    ] {
        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.add_css_class("settings-row");
        row.set_valign(Align::Center);
        let col = GtkBox::new(Orientation::Vertical, 1);
        col.set_hexpand(true);
        let l1 = Label::new(Some(title));
        l1.set_xalign(0.0);
        let l2 = Label::new(Some(sub));
        l2.add_css_class("bento-sub");
        l2.set_xalign(0.0);
        col.append(&l1);
        col.append(&l2);
        let sw = Switch::new();
        sw.set_active(read_xml_bool(&xml, tag, def));
        sw.set_valign(Align::Center);
        let (rp, st) = (rc_path.clone(), status_lbl.clone());
        sw.connect_state_set(move |_, active| {
            if let Ok(cur) = std::fs::read_to_string(&rp) {
                let updated = rewrite_xml_bool(&cur, tag, active);
                if std::fs::write(&rp, updated).is_ok() {
                    let _ = Command::new("labwc").arg("--reconfigure").status();
                    set_status(&st, &format!("{title}: {}", if active { "On" } else { "Off" }));
                }
            }
            glib::Propagation::Proceed
        });
        row.append(&col);
        row.append(&sw);
        card.append(&row);
    }
    card
}

pub(crate) fn build_network_page(status_lbl: &Label) -> GtkBox {
    let page = page_shell("minios-settings-network-symbolic", "tone-blue", "Network & Bluetooth", "Active IP address, saved Wi-Fi profiles, and paired devices");

    let ip_card = make_card(8);
    let ip_t = Label::new(Some("Active Connection"));
    ip_t.add_css_class("section-title");
    ip_t.set_xalign(0.0);
    let ip_lbl = Label::new(Some("Loading…"));
    ip_lbl.add_css_class("bento-sub");
    ip_lbl.set_xalign(0.0);
    ip_card.append(&ip_t);
    ip_card.append(&ip_lbl);
    {
        let l = ip_lbl.clone();
        glib::spawn_future_local(async move {
            let txt = gio::spawn_blocking(|| {
                let raw = cmd_out("ip", &["-brief", "addr", "show", "up"]);
                let lines: Vec<String> = raw.lines()
                    .filter(|x| !x.starts_with("lo "))
                    .map(|x| {
                        let parts: Vec<&str> = x.split_whitespace().collect();
                        let iface = parts.first().copied().unwrap_or("?");
                        let ipv4 = parts.iter().skip(2).find(|a| a.contains('.')).copied().unwrap_or("No IPv4");
                        format!("{iface}  ·  {ipv4}")
                    })
                    .collect();
                if lines.is_empty() { "No active network interface".into() } else { lines.join("\n") }
            }).await.unwrap_or_else(|_| "Unavailable".into());
            l.set_text(&txt);
        });
    }
    page.append(&ip_card);

    let wifi_card = make_card(8);
    let wh = GtkBox::new(Orientation::Horizontal, 8);
    let wt = Label::new(Some("Saved Wi-Fi Networks"));
    wt.add_css_class("section-title");
    wt.set_xalign(0.0);
    wt.set_hexpand(true);
    let wref = Button::with_label("Refresh");
    wref.add_css_class("ctrl-pill-btn");
    wh.append(&wt);
    wh.append(&wref);
    let wlist = GtkBox::new(Orientation::Vertical, 6);
    wifi_card.append(&wh);
    wifi_card.append(&wlist);

    let load_saved: Rc<dyn Fn()> = {
        let (wl, st) = (wlist.clone(), status_lbl.clone());
        Rc::new(move || {
            let (wl, st) = (wl.clone(), st.clone());
            glib::spawn_future_local(async move {
                let rows = gio::spawn_blocking(|| {
                    cmd_out("nmcli", &["-t", "-f", "NAME,TYPE,ACTIVE", "con", "show"])
                        .lines()
                        .filter_map(|l| {
                            let p: Vec<&str> = l.split(':').collect();
                            if p.len() >= 3 && p[1] == "802-11-wireless" {
                                Some((p[0].to_string(), p[2] == "yes"))
                            } else { None }
                        })
                        .collect::<Vec<_>>()
                }).await.unwrap_or_default();
                while let Some(c) = wl.first_child() { wl.remove(&c); }
                if rows.is_empty() {
                    let e = Label::new(Some("No saved Wi-Fi profiles"));
                    e.add_css_class("bento-sub");
                    e.set_xalign(0.0);
                    wl.append(&e);
                    return;
                }
                for (name, active) in rows {
                    let r = GtkBox::new(Orientation::Horizontal, 8);
                    r.add_css_class("settings-row");
                    let nl = Label::new(Some(&name));
                    nl.set_xalign(0.0);
                    nl.set_hexpand(true);
                    r.append(&nl);
                    if active {
                        let b = Label::new(Some("Connected"));
                        b.add_css_class("settings-badge");
                        b.add_css_class("badge-ok");
                        r.append(&b);
                    } else {
                        let fbtn = Button::with_label("Forget");
                        fbtn.add_css_class("ctrl-pill-btn");
                        let (nm, st2, rc_row) = (name.clone(), st.clone(), r.clone());
                        fbtn.connect_clicked(move |b| {
                            b.set_sensitive(false);
                            let (nm2, st3, row2) = (nm.clone(), st2.clone(), rc_row.clone());
                            glib::spawn_future_local(async move {
                                let _ = gio::spawn_blocking(move || cmd_out_any("nmcli", &["con", "delete", &nm2])).await;
                                row2.set_visible(false);
                                set_status(&st3, "Saved Wi-Fi profile removed");
                            });
                        });
                        r.append(&fbtn);
                    }
                    wl.append(&r);
                }
            });
        })
    };
    load_saved();
    { let f = Rc::clone(&load_saved); wref.connect_clicked(move |_| f()); }
    page.append(&wifi_card);

    let bt_card = make_card(10);
    let bt_hdr = GtkBox::new(Orientation::Horizontal, 8);
    let bt_t = Label::new(Some("Bluetooth"));
    bt_t.add_css_class("section-title");
    bt_t.set_xalign(0.0);
    bt_t.set_hexpand(true);
    let bt_sw = gtk4::Switch::new();
    bt_sw.set_active(crate::system::bt_is_powered());
    bt_sw.set_valign(Align::Center);
    {
        let st = status_lbl.clone();
        bt_sw.connect_state_set(move |sw, state| {
            sw.set_sensitive(false);
            let (sw_c, st_c) = (sw.clone(), st.clone());
            glib::spawn_future_local(async move {
                let actual = gio::spawn_blocking(move || crate::system::bt_set_powered(state)).await.unwrap_or(state);
                sw_c.set_sensitive(true);
                sw_c.set_state(actual);
                set_status(&st_c, if actual { "Bluetooth turned on" } else { "Bluetooth turned off" });
            });
            glib::Propagation::Stop
        });
    }
    bt_hdr.append(&bt_t);
    bt_hdr.append(&bt_sw);
    bt_card.append(&bt_hdr);

    let bt_list = GtkBox::new(Orientation::Vertical, 4);
    bt_card.append(&bt_list);
    {
        let bl = bt_list.clone();
        glib::spawn_future_local(async move {
            let out = gio::spawn_blocking(|| cmd_out_any("bluetoothctl", &["devices", "Paired"])).await.unwrap_or_default();
            let devs: Vec<String> = out.lines().filter_map(|l| l.splitn(3, ' ').nth(2).map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect();
            if devs.is_empty() {
                let empty = Label::new(Some("No paired Bluetooth devices — pair new devices from Top Bar"));
                empty.add_css_class("bento-sub");
                empty.set_xalign(0.0);
                bl.append(&empty);
            } else {
                for name in devs {
                    let row = GtkBox::new(Orientation::Horizontal, 8);
                    row.add_css_class("settings-row");
                    let nl = Label::new(Some(&name));
                    nl.set_xalign(0.0);
                    nl.set_hexpand(true);
                    let tag = Label::new(Some("Paired"));
                    tag.add_css_class("bento-sub");
                    row.append(&nl);
                    row.append(&tag);
                    bl.append(&row);
                }
            }
        });
    }
    page.append(&bt_card);
    page
}

pub(crate) fn build_sound_page(status_lbl: &Label) -> GtkBox {
    let page = page_shell("minios-settings-sound-symbolic", "tone-rose", "Sound", "Output volume, playback device, and microphone");
    let vol_card = make_card(12);
    let cur = audio::get_state(&SystemRunner).unwrap_or(audio::AudioState { volume_percent: 50, muted: false });
    let (vw, vs, vv) = slider_block("audio-volume-high-symbolic", "Output Volume", cur.volume_percent, 0.0);
    let tx = latest_sender(|v| { let _ = audio::set_volume(&SystemRunner, v); });
    vs.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(0.0, 100.0) as u8;
        vv.set_text(&format!("{pct}%"));
        let _ = tx.send(pct);
    });
    vs.add_css_class("slider-blue");
    vol_card.append(&vw);

    let mute_row = GtkBox::new(Orientation::Horizontal, 8);
    mute_row.add_css_class("settings-row");
    let ml = Label::new(Some("Mute Output"));
    ml.set_xalign(0.0);
    ml.set_hexpand(true);
    let msw = Switch::new();
    msw.set_active(cur.muted);
    let st_m = status_lbl.clone();
    msw.connect_state_set(move |_, active| {
        let _ = audio::set_mute(&SystemRunner, active);
        set_status(&st_m, if active { "Output muted" } else { "Output unmuted" });
        glib::Propagation::Proceed
    });
    mute_row.append(&ml);
    mute_row.append(&msw);
    vol_card.append(&mute_row);
    page.append(&vol_card);

    let dev_card = make_card(8);
    let dt = Label::new(Some("Output Device"));
    dt.add_css_class("section-title");
    dt.set_xalign(0.0);
    dev_card.append(&dt);
    let sinks = audio::list_sinks(&SystemRunner).unwrap_or_default();
    if sinks.is_empty() {
        let e = Label::new(Some("No output devices detected"));
        e.add_css_class("bento-sub");
        e.set_xalign(0.0);
        dev_card.append(&e);
    } else {
        let btns: Rc<Vec<(u32, Button)>> = Rc::new(sinks.iter().map(|sk| {
            let b = Button::with_label(&sk.name);
            b.add_css_class("audio-sink-pill");
            if sk.is_default { b.add_css_class("is-active"); }
            dev_card.append(&b);
            (sk.id, b)
        }).collect());
        for (sid, b) in btns.iter() {
            let (all, id, st) = (Rc::clone(&btns), *sid, status_lbl.clone());
            b.connect_clicked(move |_| {
                if audio::set_default_sink(&SystemRunner, id).is_ok() {
                    for (oid, ob) in all.iter() {
                        if *oid == id { ob.add_css_class("is-active"); } else { ob.remove_css_class("is-active"); }
                    }
                    set_status(&st, "Output device switched");
                }
            });
        }
    }
    page.append(&dev_card);

    let mic_card = make_card(8);
    let mr = GtkBox::new(Orientation::Horizontal, 8);
    let mt = Label::new(Some("Microphone Input"));
    mt.add_css_class("section-title");
    mt.set_xalign(0.0);
    mt.set_hexpand(true);
    let mic_sw = Switch::new();
    mic_sw.set_active(!mic_is_muted());
    let st_i = status_lbl.clone();
    mic_sw.connect_state_set(move |_, active| {
        if mic_is_muted() == active { let _ = mic_toggle_mute(); }
        set_status(&st_i, if active { "Microphone enabled" } else { "Microphone muted" });
        glib::Propagation::Proceed
    });
    mr.append(&mt);
    mr.append(&mic_sw);
    mic_card.append(&mr);
    page.append(&mic_card);
    page
}

pub(crate) fn calc_battery_health_pct(full: u64, design: u64) -> Option<u8> {
    if design == 0 { return None; }
    Some(((full.saturating_mul(100)) / design).min(100) as u8)
}

fn read_bat_field(name: &str) -> Option<String> {
    for bat in ["BAT0", "BAT1"] {
        let p = format!("/sys/class/power_supply/{bat}/{name}");
        if let Ok(v) = std::fs::read_to_string(&p) {
            return Some(v.trim().to_string());
        }
    }
    None
}

pub(crate) fn build_system_page(status_lbl: &Label) -> GtkBox {
    let page = page_shell("minios-settings-system-symbolic", "tone-slate", "System", "Hardware identity, battery health, and maintenance");

    let about = make_card(8);
    let at = Label::new(Some("About MiniOS"));
    at.add_css_class("section-title");
    at.set_xalign(0.0);
    about.append(&at);
    let kernel = cmd_out("uname", &["-sr"]);
    let host = cmd_out("hostname", &[]);
    for (k, v) in [
        ("OS", "MiniOS (Debian 13 trixie · labwc)"),
        ("Kernel", if kernel.is_empty() { "Linux" } else { &kernel }),
        ("Hostname", if host.is_empty() { "minios" } else { &host }),
    ] {
        let r = GtkBox::new(Orientation::Horizontal, 8);
        r.add_css_class("settings-row");
        let kl = Label::new(Some(k));
        kl.add_css_class("bento-sub");
        kl.set_xalign(0.0);
        kl.set_hexpand(true);
        let vl = Label::new(Some(v));
        vl.set_xalign(1.0);
        r.append(&kl);
        r.append(&vl);
        about.append(&r);
    }
    page.append(&about);

    let bat = make_card(8);
    let bt = Label::new(Some("Battery Health"));
    bt.add_css_class("section-title");
    bt.set_xalign(0.0);
    bat.append(&bt);
    let cap = read_bat_field("capacity").map(|c| format!("{c}%")).unwrap_or_else(|| "--".into());
    let st = read_bat_field("status").unwrap_or_else(|| "Unknown".into());
    let cyc = read_bat_field("cycle_count").unwrap_or_else(|| "--".into());
    let health = read_bat_field("charge_full").and_then(|f| f.parse::<u64>().ok())
        .zip(read_bat_field("charge_full_design").and_then(|d| d.parse::<u64>().ok()))
        .and_then(|(f, d)| calc_battery_health_pct(f, d))
        .map(|h| format!("{h}%"))
        .unwrap_or_else(|| "--".into());
    for (k, v) in [("Charge", format!("{cap} ({st})")), ("Maximum Capacity", health), ("Cycle Count", cyc)] {
        let r = GtkBox::new(Orientation::Horizontal, 8);
        r.add_css_class("settings-row");
        let kl = Label::new(Some(k));
        kl.add_css_class("bento-sub");
        kl.set_xalign(0.0);
        kl.set_hexpand(true);
        let vl = Label::new(Some(&v));
        vl.set_xalign(1.0);
        r.append(&kl);
        r.append(&vl);
        bat.append(&r);
    }
    page.append(&bat);

    let maint = make_card(8);
    let mh = GtkBox::new(Orientation::Horizontal, 8);
    let mt = Label::new(Some("Maintenance"));
    mt.add_css_class("section-title");
    mt.set_xalign(0.0);
    mt.set_hexpand(true);
    let mon = Button::with_label("System Monitor");
    mon.add_css_class("ctrl-pill-btn");
    mon.connect_clicked(|_| {
        myos_core::proc::spawn_detached_env("myos-monitor", &[], None, &[("GSK_RENDERER", "cairo")]);
    });
    let upd = Button::with_label("Check Updates");
    upd.add_css_class("ctrl-pill-btn");
    let st_u = status_lbl.clone();
    upd.connect_clicked(move |b| {
        b.set_sensitive(false);
        set_status(&st_u, "Checking package updates…");
        let (b2, st2) = (b.clone(), st_u.clone());
        glib::spawn_future_local(async move {
            let cnt = gio::spawn_blocking(|| {
                cmd_out_any("apt", &["list", "--upgradable"])
                    .lines()
                    .filter(|l| l.contains("[upgradable"))
                    .count()
            }).await.unwrap_or(0);
            b2.set_sensitive(true);
            set_status(&st2, &if cnt == 0 { "System is up to date".into() } else { format!("{cnt} package updates available") });
        });
    });
    mh.append(&mt);
    mh.append(&mon);
    mh.append(&upd);
    maint.append(&mh);
    page.append(&maint);
    page
}


fn privacy_conf_path() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join(".config/myos/privacy.conf")
}

pub(crate) fn parse_privacy_bool(content: &str, key: &str, default_val: bool) -> bool {
    let prefix = format!("{key}=");
    for line in content.lines() {
        if let Some(v) = line.trim().strip_prefix(&prefix) {
            return matches!(v.trim(), "1" | "true" | "yes");
        }
    }
    default_val
}

pub(crate) fn set_privacy_bool(content: &str, key: &str, enabled: bool) -> String {
    let val = if enabled { "1" } else { "0" };
    let prefix = format!("{key}=");
    let mut found = false;
    let mut lines: Vec<String> = content
        .lines()
        .map(|l| {
            if l.trim().starts_with(&prefix) {
                found = true;
                format!("{key}={val}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        lines.push(format!("{key}={val}"));
    }
    lines.join("\n") + "\n"
}

pub(crate) fn build_privacy_controls_card(status_lbl: &Label) -> GtkBox {
    let card = make_card(10);
    let title = Label::new(Some("Privacy Controls"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    card.append(&title);

    let conf_text = std::fs::read_to_string(privacy_conf_path()).unwrap_or_default();
    let add_toggle = |name: &str, sub: &str, key: &'static str, init: bool| {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.add_css_class("settings-row");
        let txt = GtkBox::new(Orientation::Vertical, 2);
        txt.set_hexpand(true);
        let l = Label::new(Some(name));
        l.add_css_class("ctrl-label");
        l.set_xalign(0.0);
        let s = Label::new(Some(sub));
        s.add_css_class("bento-sub");
        s.set_xalign(0.0);
        txt.append(&l);
        txt.append(&s);
        let sw = gtk4::Switch::new();
        sw.set_active(init);
        sw.set_valign(Align::Center);
        let st = status_lbl.clone();
        sw.connect_state_set(move |_, active| {
            let p = privacy_conf_path();
            if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
            let cur = std::fs::read_to_string(&p).unwrap_or_default();
            let updated = set_privacy_bool(&cur, key, active);
            let _ = std::fs::write(&p, updated);
            set_status(&st, if active { "Privacy setting enabled" } else { "Privacy setting disabled" });
            glib::Propagation::Proceed
        });
        row.append(&txt);
        row.append(&sw);
        card.append(&row);
    };

    add_toggle(
        "Auto-Lock Vault on Screen Lock",
        "Unmount ~/Vault automatically whenever screen locks",
        "vault_autolock",
        parse_privacy_bool(&conf_text, "vault_autolock", true),
    );
    add_toggle(
        "Clear Clipboard on Screen Lock",
        "Wipe Wayland clipboard before gtklock activates",
        "clipboard_autoclear",
        parse_privacy_bool(&conf_text, "clipboard_autoclear", true),
    );

    let aa_on = std::fs::read_to_string("/sys/module/apparmor/parameters/enabled")
        .map(|s| s.trim() == "Y")
        .unwrap_or(false);
    let mac_on = std::path::Path::new("/etc/NetworkManager/conf.d/50-minios-privacy.conf").exists();
    for (k, v, ok) in [
        ("AppArmor MAC", if aa_on { "Active" } else { "Inactive" }, aa_on),
        ("Wi-Fi Scan MAC Privacy", if mac_on { "Randomized" } else { "Default" }, mac_on),
    ] {
        let r = GtkBox::new(Orientation::Horizontal, 8);
        r.add_css_class("settings-row");
        let kl = Label::new(Some(k));
        kl.add_css_class("ctrl-label");
        kl.set_xalign(0.0);
        kl.set_hexpand(true);
        let vl = Label::new(Some(v));
        vl.add_css_class("settings-badge");
        vl.add_css_class(if ok { "settings-badge-ok" } else { "settings-badge-off" });
        r.append(&kl);
        r.append(&vl);
        card.append(&r);
    }

    let act = GtkBox::new(Orientation::Horizontal, 8);
    let clr = Button::with_label("Clear Clipboard Now");
    clr.add_css_class("ctrl-pill-btn");
    {
        let st = status_lbl.clone();
        clr.connect_clicked(move |_| {
            let st_c = st.clone();
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(|| cmd_out_any("wl-copy", &["--clear"])).await;
                set_status(&st_c, "Clipboard cleared");
            });
        });
    }
    act.append(&clr);
    card.append(&act);
    card
}


pub(crate) fn is_wallpaper_image(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|s| matches!(s.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
        .unwrap_or(false)
}

fn load_thumb_texture(path: &std::path::Path) -> Option<gtk4::gdk::Texture> {
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 140, -1, true).ok()?;
    let (w, h) = (pb.width(), pb.height());
    let cropped = if h > 86 {
        pb.new_subpixbuf(0, (h - 86) / 2, w.min(140), 86)
    } else {
        pb
    };
    Some(gtk4::gdk::Texture::for_pixbuf(&cropped))
}

pub(crate) fn build_wallpaper_gallery_card(
    window: &gtk4::ApplicationWindow,
    hero_bg: &gtk4::Picture,
    status_lbl: &Label,
) -> GtkBox {
    let card = make_card(10);
    let hdr = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Wallpaper Gallery"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let add_btn = Button::with_label("+ Add Image…");
    add_btn.add_css_class("ctrl-pill-btn");
    hdr.append(&title);
    hdr.append(&add_btn);
    card.append(&hdr);

    let sub = Label::new(Some("Built-in Zen wallpapers and ~/Pictures/Wallpapers"));
    sub.add_css_class("bento-sub");
    sub.set_xalign(0.0);
    card.append(&sub);

    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    let mut items: Vec<(String, std::path::PathBuf)> = Vec::new();
    for (lbl, rel) in [
        ("MiniOS Dark", "myos/config/theme/wallpaper.png"),
        ("MiniOS Light", "myos/config/theme/wallpaper-light.png"),
    ] {
        let p = home.join(rel);
        if p.exists() { items.push((lbl.to_string(), p)); }
    }
    let user_dir = home.join("Pictures/Wallpapers");
    if let Ok(rd) = std::fs::read_dir(&user_dir) {
        let mut user_imgs: Vec<std::path::PathBuf> = rd
            .flatten()
            .map(|de| de.path())
            .filter(|p| p.is_file() && is_wallpaper_image(p))
            .collect();
        user_imgs.sort();
        for p in user_imgs.into_iter().take(6) {
            let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Wallpaper").to_string();
            items.push((name, p));
        }
    }

    let grid = gtk4::FlowBox::new();
    grid.set_selection_mode(gtk4::SelectionMode::None);
    grid.set_max_children_per_line(4);
    grid.set_min_children_per_line(2);
    grid.set_column_spacing(10);
    grid.set_row_spacing(10);
    grid.set_homogeneous(true);

    let cur_wall = crate::system::current_wallpaper_path();
    let mut thumb_btns: Vec<(std::path::PathBuf, Button)> = Vec::new();
    for (name, path) in items {
        let btn = Button::new();
        btn.add_css_class("wall-thumb-btn");
        btn.set_tooltip_text(Some(&name));
        if path == cur_wall { btn.add_css_class("active"); }
        let pic = gtk4::Picture::new();
        pic.add_css_class("wall-thumb-pic");
        pic.set_size_request(140, 86);
        pic.set_can_shrink(true);
        if let Some(tex) = load_thumb_texture(&path) {
            pic.set_paintable(Some(&tex));
        }
        btn.set_child(Some(&pic));
        grid.insert(&btn, -1);
        thumb_btns.push((path, btn));
    }

    let btns_rc = Rc::new(thumb_btns);
    for (path, btn) in btns_rc.iter() {
        let (p_c, all_c, hb_c, st_c) = (path.clone(), Rc::clone(&btns_rc), hero_bg.clone(), status_lbl.clone());
        btn.connect_clicked(move |_| {
            for (op, ob) in all_c.iter() {
                if op == &p_c { ob.add_css_class("active"); } else { ob.remove_css_class("active"); }
            }
            let (hb2, p_arg) = (hb_c.clone(), p_c.to_string_lossy().into_owned());
            crate::personalize_ui::run_personalize(
                vec!["wallpaper".into(), p_arg],
                st_c.clone(),
                move || {
                    if let Some(t) = crate::system::load_hero_texture(&crate::system::current_wallpaper_path()) {
                        hb2.set_paintable(Some(&t));
                    }
                },
            );
        });
    }

    {
        let (wc, hb_c, st_c, ud) = (window.clone(), hero_bg.clone(), status_lbl.clone(), user_dir);
        add_btn.connect_clicked(move |_| {
            let (hb2, st2, ud2) = (hb_c.clone(), st_c.clone(), ud.clone());
            crate::personalize_ui::pick_image(wc.clone(), "Add Wallpaper", move |chosen| {
                let _ = std::fs::create_dir_all(&ud2);
                let target = chosen
                    .file_name()
                    .map(|n| ud2.join(n))
                    .filter(|dst| std::fs::copy(&chosen, dst).is_ok())
                    .unwrap_or(chosen);
                let hb3 = hb2.clone();
                crate::personalize_ui::run_personalize(
                    vec!["wallpaper".into(), target.to_string_lossy().into_owned()],
                    st2.clone(),
                    move || {
                        if let Some(t) = crate::system::load_hero_texture(&crate::system::current_wallpaper_path()) {
                            hb3.set_paintable(Some(&t));
                        }
                    },
                );
            });
        });
    }

    card.append(&grid);
    card
}

pub(crate) fn build_font_size_card(
    cur_light: &Rc<std::cell::Cell<bool>>,
    status_lbl: &Label,
) -> GtkBox {
    let card = make_card(10);
    let title = Label::new(Some("Interface Font Size"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    let sub = Label::new(Some("Adjust text size across MiniOS apps and System Settings"));
    sub.add_css_class("bento-sub");
    sub.set_xalign(0.0);

    let seg = GtkBox::new(Orientation::Horizontal, 6);
    seg.add_css_class("ctrl-seg");
    seg.set_homogeneous(true);

    let fs_path = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join(".config/myos/font_size");
    let cur = std::fs::read_to_string(&fs_path).unwrap_or_else(|_| "default".into()).trim().to_string();
    let opts: [(&str, &str); 3] = [
        ("compact", "Compact (12px)"),
        ("default", "Default (13px)"),
        ("comfortable", "Comfortable (14px)"),
    ];
    let mut btns: Vec<(String, Button)> = Vec::new();
    for (id, label) in opts {
        let b = Button::with_label(label);
        b.add_css_class("ctrl-seg-btn");
        if cur == id || (cur.is_empty() && id == "default") { b.add_css_class("active"); }
        seg.append(&b);
        btns.push((id.to_string(), b));
    }
    let btns_rc = Rc::new(btns);
    for (id, b) in btns_rc.iter() {
        let (id_c, all_c, fp_c, cl_c, st_c) = (
            id.clone(), Rc::clone(&btns_rc), fs_path.clone(),
            Rc::clone(cur_light), status_lbl.clone(),
        );
        b.connect_clicked(move |_| {
            for (oid, ob) in all_c.iter() {
                if oid == &id_c { ob.add_css_class("active"); } else { ob.remove_css_class("active"); }
            }
            if let Some(dir) = fp_c.parent() { let _ = std::fs::create_dir_all(dir); }
            let _ = std::fs::write(&fp_c, format!("{id_c}\n"));
            let mode = if cl_c.get() { "light" } else { "dark" };
            let st2 = st_c.clone();
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let _ = std::process::Command::new("minios-theme").arg(mode).status();
                }).await;
                set_status(&st2, "Font size updated");
            });
        });
    }

    card.append(&title);
    card.append(&sub);
    card.append(&seg);
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_labwc_bool_tags() {
        let xml = "<device><naturalScroll>yes</naturalScroll><tap>no</tap></device>";
        let u = rewrite_xml_bool(xml, "naturalScroll", false);
        assert!(u.contains("<naturalScroll>no</naturalScroll>"));
        assert!(!read_xml_bool(&u, "naturalScroll", true));
        assert!(!read_xml_bool(&u, "tap", true));
    }

    #[test]
    fn computes_battery_health_percentage() {
        assert_eq!(calc_battery_health_pct(4_386_000, 7_150_000), Some(61));
        assert_eq!(calc_battery_health_pct(100, 0), None);
    }

    #[test]
    fn updates_privacy_conf_keys() {
        let s = set_privacy_bool("vault_autolock=1\n", "clipboard_autoclear", false);
        assert!(parse_privacy_bool(&s, "vault_autolock", false));
        assert!(!parse_privacy_bool(&s, "clipboard_autoclear", true));
        let s2 = set_privacy_bool(&s, "vault_autolock", false);
        assert!(!parse_privacy_bool(&s2, "vault_autolock", true));
    }

    #[test]
    fn filters_wallpaper_image_extensions() {
        assert!(is_wallpaper_image(std::path::Path::new("a.png")));
        assert!(is_wallpaper_image(std::path::Path::new("b.JPG")));
        assert!(!is_wallpaper_image(std::path::Path::new("notes.txt")));
    }
}
