use std::cell::Cell;
use std::process::Command;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, ApplicationWindow, Box as GtkBox, Button, Image, Label, Orientation, Overlay};
use myos_core::{brightness, SystemRunner};

use crate::system::{
    bt_is_powered, bt_set_powered, current_wallpaper_path, latest_sender, load_hero_texture,
    mic_is_muted, mic_toggle_mute, read_kbd_backlight, set_kbd_backlight,
};
use crate::widgets::{make_bento_tile, make_card, slider_block};
use crate::{display_ui, personalize_ui, settings_ui};

pub(crate) fn page_shell(icon: &str, tone: &str, title: &str, subtitle: &str) -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 14);
    page.add_css_class("sys-page");
    let hdr = GtkBox::new(Orientation::Horizontal, 12);
    hdr.set_valign(gtk4::Align::Center);
    let badge = GtkBox::new(Orientation::Horizontal, 0);
    badge.add_css_class("sys-page-badge");
    badge.add_css_class(tone);
    badge.set_halign(gtk4::Align::Center);
    badge.set_valign(gtk4::Align::Center);
    let ic = gtk4::Image::from_icon_name(icon);
    ic.set_pixel_size(18);
    ic.set_size_request(36, 36);
    ic.set_halign(gtk4::Align::Center);
    ic.set_valign(gtk4::Align::Center);
    badge.append(&ic);
    let txt = GtkBox::new(Orientation::Vertical, 2);
    let t = Label::new(Some(title));
    t.add_css_class("sys-page-title");
    t.set_xalign(0.0);
    let s = Label::new(Some(subtitle));
    s.add_css_class("sys-page-sub");
    s.set_xalign(0.0);
    txt.append(&t);
    txt.append(&s);
    hdr.append(&badge);
    hdr.append(&txt);
    page.append(&hdr);
    page
}

pub(crate) fn build_appearance_page(window: &ApplicationWindow, status_lbl: &Label, sidebar_av: &Image, is_light: bool) -> GtkBox {
    let page = page_shell("minios-settings-appearance-symbolic", "tone-indigo", "Appearance", "Theme, wallpaper, and profile identity");

    let hero_wrap = Overlay::new();
    hero_wrap.add_css_class("ctrl-hero");
    hero_wrap.set_overflow(gtk4::Overflow::Hidden);
    hero_wrap.set_size_request(-1, 108);

    let hero_bg = gtk4::Picture::new();
    if let Some(tex) = load_hero_texture(&current_wallpaper_path()) {
        hero_bg.set_paintable(Some(&tex));
    }
    hero_bg.set_can_shrink(true);
    #[allow(deprecated)]
    hero_bg.set_keep_aspect_ratio(false);
    hero_bg.set_size_request(-1, 108);
    hero_wrap.set_hexpand(true);
    hero_wrap.set_child(Some(&hero_bg));

    let hero_scrim = GtkBox::new(Orientation::Horizontal, 12);
    hero_scrim.add_css_class("ctrl-hero-scrim");
    hero_scrim.set_hexpand(true);
    hero_scrim.set_vexpand(true);
    hero_scrim.set_valign(Align::Fill);

    let av_path = format!("{}/.config/myos/icons/minios-avatar.svg", std::env::var("HOME").unwrap_or_default());
    let av_img = Image::from_file(&av_path);
    av_img.set_pixel_size(52);
    av_img.add_css_class("ctrl-hero-avatar");

    let meta = GtkBox::new(Orientation::Vertical, 2);
    meta.set_valign(Align::Center);
    meta.set_hexpand(true);
    let user = Label::new(Some(&std::env::var("USER").unwrap_or_else(|_| "user".into())));
    user.add_css_class("ctrl-hero-name");
    user.set_xalign(0.0);
    let sub = Label::new(Some(if is_light { "MiniOS · Light Glass" } else { "MiniOS · Dark Glass" }));
    sub.add_css_class("ctrl-hero-sub");
    sub.set_xalign(0.0);
    meta.append(&user);
    meta.append(&sub);

    let actions = GtkBox::new(Orientation::Horizontal, 6);
    actions.set_valign(Align::Center);
    let av_btn = Button::with_label("Photo");
    av_btn.add_css_class("ctrl-hero-btn");
    let wp_btn = Button::with_label("Wallpaper");
    wp_btn.add_css_class("ctrl-hero-btn");
    let rst_btn = Button::with_label("Reset");
    rst_btn.add_css_class("ctrl-hero-btn-ghost");
    actions.append(&av_btn);
    actions.append(&wp_btn);
    actions.append(&rst_btn);

    hero_scrim.append(&av_img);
    hero_scrim.append(&meta);
    hero_scrim.append(&actions);
    hero_wrap.add_overlay(&hero_scrim);
    page.append(&hero_wrap);

    {
        let (wc, sc, ic, sa, pc) = (window.clone(), status_lbl.clone(), av_img.clone(), sidebar_av.clone(), av_path.clone());
        av_btn.connect_clicked(move |_| {
            let (s2, i2, sa2, p2) = (sc.clone(), ic.clone(), sa.clone(), pc.clone());
            personalize_ui::pick_image(wc.clone(), "Choose Profile Photo", move |chosen| {
                let (i3, sa3, p3) = (i2.clone(), sa2.clone(), p2.clone());
                personalize_ui::run_personalize(
                    vec!["avatar".into(), chosen.to_string_lossy().into_owned()],
                    s2.clone(),
                    move || {
                        i3.clear();
                        i3.set_from_file(Some(&p3));
                        sa3.clear();
                        sa3.set_from_file(Some(&p3));
                    },
                );
            });
        });
    }
    {
        let (wc, sc, bc) = (window.clone(), status_lbl.clone(), hero_bg.clone());
        wp_btn.connect_clicked(move |_| {
            let (s2, b2) = (sc.clone(), bc.clone());
            personalize_ui::pick_image(wc.clone(), "Choose Wallpaper", move |chosen| {
                let b3 = b2.clone();
                personalize_ui::run_personalize(
                    vec!["wallpaper".into(), chosen.to_string_lossy().into_owned()],
                    s2.clone(),
                    move || if let Some(t) = load_hero_texture(&current_wallpaper_path()) { b3.set_paintable(Some(&t)); },
                );
            });
        });
    }
    {
        let (sc, ic, sa, pc, bc) = (status_lbl.clone(), av_img, sidebar_av.clone(), av_path, hero_bg.clone());
        rst_btn.connect_clicked(move |_| {
            let sa2 = sa.clone();
            let (s2, i2, p2, b2) = (sc.clone(), ic.clone(), pc.clone(), bc.clone());
            personalize_ui::run_personalize(vec!["avatar-reset".into()], s2.clone(), move || {
                i2.clear(); i2.set_from_file(Some(&p2)); sa2.clear(); sa2.set_from_file(Some(&p2));
                let b3 = b2.clone();
                personalize_ui::run_personalize(vec!["wallpaper-reset".into()], s2.clone(), move || {
                    if let Some(t) = load_hero_texture(&current_wallpaper_path()) { b3.set_paintable(Some(&t)); }
                });
            });
        });
    }

    // Theme Mode Card (0-flicker Live Sync)
    let theme_card = make_card(10);
    let tt = Label::new(Some("Theme Mode"));
    tt.add_css_class("section-title");
    tt.set_xalign(0.0);
    let ts = Label::new(Some("Switch system-wide Zen Glass between Dark and Light"));
    ts.add_css_class("bento-sub");
    ts.set_xalign(0.0);
    let seg = GtkBox::new(Orientation::Horizontal, 6);
    seg.add_css_class("ctrl-seg");
    seg.set_homogeneous(true);
    let dark_btn = Button::with_label("Dark Glass");
    dark_btn.add_css_class("ctrl-seg-btn");
    let light_btn = Button::with_label("Light Glass");
    light_btn.add_css_class("ctrl-seg-btn");
    if is_light { light_btn.add_css_class("active"); } else { dark_btn.add_css_class("active"); }

    let cur_light = Rc::new(Cell::new(is_light));
    let switch_theme: Rc<dyn Fn(bool)> = {
        let (cl, db, lb, hs, hb, st) = (
            Rc::clone(&cur_light), dark_btn.clone(), light_btn.clone(),
            sub.clone(), hero_bg.clone(), status_lbl.clone(),
        );
        Rc::new(move |target_light: bool| {
            if target_light == cl.get() { return; }
            cl.set(target_light);
            if target_light {
                lb.add_css_class("active");
                db.remove_css_class("active");
                hs.set_text("MiniOS · Light Glass");
            } else {
                db.add_css_class("active");
                lb.remove_css_class("active");
                hs.set_text("MiniOS · Dark Glass");
            }
            let mode = if target_light { "light" } else { "dark" };
            let (hb2, st2) = (hb.clone(), st.clone());
            glib::spawn_future_local(async move {
                let _ = gtk4::gio::spawn_blocking(move || {
                    let _ = Command::new("minios-theme").arg(mode).status();
                }).await;
                if let Some(t) = load_hero_texture(&current_wallpaper_path()) {
                    hb2.set_paintable(Some(&t));
                }
                st2.set_text(if target_light { "Switched to Light Glass" } else { "Switched to Dark Glass" });
                st2.set_visible(true);
            });
        })
    };
    { let f = Rc::clone(&switch_theme); dark_btn.connect_clicked(move |_| f(false)); }
    { let f = Rc::clone(&switch_theme); light_btn.connect_clicked(move |_| f(true)); }
    seg.append(&dark_btn);
    seg.append(&light_btn);
    theme_card.append(&tt);
    theme_card.append(&ts);
    theme_card.append(&seg);
    page.append(&theme_card);

    // Accent Color Card (6 Shibui Swatches)
    let acc_card = make_card(10);
    let at = Label::new(Some("Accent Color"));
    at.add_css_class("section-title");
    at.set_xalign(0.0);
    let asub = Label::new(Some("Highlight color for active tabs, sliders, and switches"));
    asub.add_css_class("bento-sub");
    asub.set_xalign(0.0);
    let sw_row = GtkBox::new(Orientation::Horizontal, 12);
    let acc_path = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join(".config/myos/accent");
    let cur_acc = std::fs::read_to_string(&acc_path).unwrap_or_else(|_| "blue".into()).trim().to_string();
    let specs: [(&str, &str, &str); 6] = [
        ("blue", "tone-blue", "Slate Blue"),
        ("indigo", "tone-indigo", "Indigo"),
        ("green", "tone-green", "Sage Green"),
        ("amber", "tone-amber", "Amber"),
        ("rose", "tone-rose", "Rose"),
        ("slate", "tone-slate", "Graphite"),
    ];
    let mut sw_btns: Vec<(String, Button)> = Vec::new();
    for (id, tone, tip) in specs {
        let b = Button::new();
        b.add_css_class("accent-swatch");
        b.add_css_class(tone);
        b.set_tooltip_text(Some(tip));
        if cur_acc == id || (cur_acc.is_empty() && id == "blue") { b.add_css_class("active"); }
        sw_row.append(&b);
        sw_btns.push((id.to_string(), b));
    }
    let sw_rc = Rc::new(sw_btns);
    for (id, b) in sw_rc.iter() {
        let (id_c, all_c, ap_c, cl_c, st_c) = (
            id.clone(), Rc::clone(&sw_rc), acc_path.clone(),
            Rc::clone(&cur_light), status_lbl.clone(),
        );
        b.connect_clicked(move |_| {
            for (oid, ob) in all_c.iter() {
                if oid == &id_c { ob.add_css_class("active"); } else { ob.remove_css_class("active"); }
            }
            if let Some(dir) = ap_c.parent() { let _ = std::fs::create_dir_all(dir); }
            let _ = std::fs::write(&ap_c, format!("{id_c}\n"));
            let mode = if cl_c.get() { "light" } else { "dark" };
            let st2 = st_c.clone();
            glib::spawn_future_local(async move {
                let _ = gtk4::gio::spawn_blocking(move || {
                    let _ = Command::new("minios-theme").arg(mode).status();
                }).await;
                st2.set_text("Accent color updated");
                st2.set_visible(true);
            });
        });
    }
    acc_card.append(&at);
    acc_card.append(&asub);
    acc_card.append(&sw_row);
    page.append(&acc_card);
    page.append(&crate::pages_extra::build_wallpaper_gallery_card(window, &hero_bg, status_lbl));
    page.append(&crate::pages_extra::build_font_size_card(&cur_light, status_lbl));
    page.append(&build_desktop_taskbar_card(status_lbl));
    page
}

pub(crate) fn build_display_page(status_lbl: &Label) -> GtkBox {
    let page = page_shell("minios-settings-display-symbolic", "tone-sky", "Display", "Screen brightness, HiDPI scaling, and monitors");
    let br_card = make_card(12);
    let br_pct = brightness::get_state(&SystemRunner).map(|b| b.percent).unwrap_or(50);
    let (br_wrap, br_scale, br_val) = slider_block("display-brightness-symbolic", "Screen Brightness", br_pct.max(1), 1.0);
    let br_tx = latest_sender(|v| { let _ = brightness::set_percent(&SystemRunner, v); });
    br_scale.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(1.0, 100.0) as u8;
        br_val.set_text(&format!("{pct}%"));
        let _ = br_tx.send(pct);
    });
    br_scale.add_css_class("slider-orange");
    br_card.append(&br_wrap);
    let br_presets = GtkBox::new(Orientation::Horizontal, 6);
    br_presets.add_css_class("ctrl-seg");
    br_presets.set_homogeneous(true);
    for pct in [25u8, 50, 75, 100] {
        let b = Button::with_label(&format!("{pct}%"));
        b.add_css_class("ctrl-seg-btn");
        let sc = br_scale.clone();
        b.connect_clicked(move |_| sc.set_value(f64::from(pct)));
        br_presets.append(&b);
    }
    br_card.append(&br_presets);
    page.append(&br_card);
    page.append(&display_ui::build_display_card(status_lbl));
    page.append(&display_ui::build_night_shift_card(status_lbl));
    page
}

pub(crate) fn build_power_page(status_lbl: &Label) -> GtkBox {
    let page = page_shell("minios-settings-power-symbolic", "tone-amber", "Power & Lock", "Screen lock timeout, suspend, and system resources");
    page.append(&settings_ui::build_autolock_card(status_lbl));

    let sys_card = make_card(10);
    let head = GtkBox::new(Orientation::Horizontal, 8);
    let st = Label::new(Some("System Snapshot"));
    st.add_css_class("section-title");
    st.set_xalign(0.0);
    st.set_hexpand(true);
    let mon_btn = Button::with_label("Open System Monitor");
    mon_btn.add_css_class("ctrl-pill-btn");
    mon_btn.connect_clicked(|_| {
        if let Ok(mut ch) = Command::new("env").args(["GSK_RENDERER=cairo", "myos-monitor"]).spawn() {
            std::thread::spawn(move || { let _ = ch.wait(); });
        }
    });
    head.append(&st);
    head.append(&mon_btn);

    let (mem_big, mem_sub, mem_frac) = match myos_core::memory::read_default().ok() {
        Some(m) => (format!("{}%", m.percent), format!("{:.1}/{:.1} GB", m.used_mb as f64 / 1024.0, m.total_mb as f64 / 1024.0), f64::from(m.percent) / 100.0),
        None => ("--".into(), "--".into(), 0.0),
    };
    let (disk_big, disk_sub) = Command::new("df").args(["-BG", "--output=used,size", "/"]).output().ok().and_then(|o| {
        let s = String::from_utf8_lossy(&o.stdout);
        let mut it = s.lines().nth(1)?.split_whitespace();
        Some((format!("{} GB", it.next()?.trim_end_matches('G')), format!("of {} GB", it.next()?.trim_end_matches('G'))))
    }).unwrap_or_else(|| ("--".into(), "--".into()));
    let uptime_big = std::fs::read_to_string("/proc/uptime").ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map(|secs| { let m = (secs as u64) / 60; if m >= 60 { format!("{}h {}m", m / 60, m % 60) } else { format!("{m}m") } })
        .unwrap_or_else(|| "--".into());

    let kpi = GtkBox::new(Orientation::Horizontal, 8);
    kpi.set_homogeneous(true);
    for (k, v, sub) in [("MEMORY", mem_big, mem_sub), ("STORAGE", disk_big, disk_sub), ("UPTIME", uptime_big, "Active".into())] {
        let bx = GtkBox::new(Orientation::Vertical, 2);
        bx.add_css_class("ctrl-kpi-box");
        for (txt, cls) in [(k, "ctrl-kpi-title"), (v.as_str(), "ctrl-kpi-big"), (sub.as_str(), "ctrl-kpi-sub")] {
            let l = Label::new(Some(txt));
            l.add_css_class(cls);
            l.set_xalign(0.0);
            bx.append(&l);
        }
        kpi.append(&bx);
    }
    let bar = gtk4::ProgressBar::new();
    bar.add_css_class("ctrl-sys-bar");
    bar.set_fraction(mem_frac);
    sys_card.append(&head);
    sys_card.append(&kpi);
    sys_card.append(&bar);
    page.append(&sys_card);
    page
}

pub(crate) fn build_privacy_page(status_lbl: &Label) -> GtkBox {
    let page = page_shell("minios-settings-privacy-symbolic", "tone-green", "Privacy & Security", "Firewall, SSH hardening, and Encrypted Vault");
    page.append(&settings_ui::build_security_card(status_lbl));
    page.append(&settings_ui::build_vault_card(status_lbl));
    page.append(&crate::pages_extra::build_privacy_controls_card(status_lbl));
    page
}

pub(crate) fn build_devices_page(status_lbl: &Label) -> GtkBox {
    let page = page_shell("minios-settings-devices-symbolic", "tone-teal", "Devices & Input", "Bluetooth, trackpad, keyboard backlight, and shortcuts");
    let row = GtkBox::new(Orientation::Horizontal, 12);
    row.set_homogeneous(true);

    let bt_on = bt_is_powered();
    let (bt_tile, bt_badge, bt_icon, bt_sub) = make_bento_tile(
        if bt_on { "bluetooth-active-symbolic" } else { "bluetooth-disabled-symbolic" },
        "Bluetooth",
        if bt_on { "On" } else { "Off" },
    );
    bt_badge.add_css_class(if bt_on { "is-blue" } else { "is-off" });
    if bt_on { bt_tile.add_css_class("is-active-blue"); }
    let bt_state = Rc::new(Cell::new(bt_on));
    bt_tile.connect_clicked(move |btn| {
        let next = !bt_state.get();
        btn.set_sensitive(false);
        bt_sub.set_text(if next { "Turning on…" } else { "Turning off…" });
        let (btn, st, badge, icon, sub) = (btn.clone(), Rc::clone(&bt_state), bt_badge.clone(), bt_icon.clone(), bt_sub.clone());
        glib::spawn_future_local(async move {
            let actual = gtk4::gio::spawn_blocking(move || bt_set_powered(next)).await.unwrap_or(next);
            btn.set_sensitive(true);
            st.set(actual);
            badge.remove_css_class("is-blue");
            badge.remove_css_class("is-off");
            btn.remove_css_class("is-active-blue");
            if actual {
                btn.add_css_class("is-active-blue");
                badge.add_css_class("is-blue");
                icon.set_icon_name(Some("bluetooth-active-symbolic"));
                sub.set_text("On");
            } else {
                badge.add_css_class("is-off");
                icon.set_icon_name(Some("bluetooth-disabled-symbolic"));
                sub.set_text("Off");
            }
        });
    });

    let mic_muted = mic_is_muted();
    let (mic_tile, mic_badge, mic_icon, mic_sub) = make_bento_tile(
        if mic_muted { "microphone-sensitivity-muted-symbolic" } else { "audio-input-microphone-symbolic" },
        "Microphone",
        if mic_muted { "Off" } else { "On" },
    );
    mic_badge.add_css_class(if mic_muted { "is-off" } else { "is-purple" });
    if !mic_muted { mic_tile.add_css_class("is-active-purple"); }
    let mt_c = mic_tile.clone();
    mic_tile.connect_clicked(move |_| {
        let muted = mic_toggle_mute();
        mic_badge.remove_css_class("is-purple");
        mic_badge.remove_css_class("is-off");
        mt_c.remove_css_class("is-active-purple");
        if muted {
            mic_badge.add_css_class("is-off");
            mic_icon.set_icon_name(Some("microphone-sensitivity-muted-symbolic"));
            mic_sub.set_text("Off");
        } else {
            mt_c.add_css_class("is-active-purple");
            mic_badge.add_css_class("is-purple");
            mic_icon.set_icon_name(Some("audio-input-microphone-symbolic"));
            mic_sub.set_text("On");
        }
    });
    row.append(&bt_tile);
    row.append(&mic_tile);
    page.append(&row);

    if let Some(kbd_pct) = read_kbd_backlight() {
        let kcard = make_card(10);
        let (kw, ks, kv) = slider_block("keyboard-brightness-symbolic", "Keyboard Backlight", kbd_pct, 0.0);
        let tx = latest_sender(set_kbd_backlight);
        ks.connect_value_changed(move |s| {
            let pct = s.value().round().clamp(0.0, 100.0) as u8;
            kv.set_text(&format!("{pct}%"));
            let _ = tx.send(pct);
        });
        ks.add_css_class("slider-purple");
        kcard.append(&kw);
        page.append(&kcard);
    }

    page.append(&crate::pages_extra::build_trackpad_card(status_lbl));
    page.append(&settings_ui::build_keyboard_shortcuts_card(status_lbl));
    page
}

fn desktop_conf_path() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join(".config/myos/desktop.conf")
}

fn parse_desktop_conf(text: &str) -> (bool, bool) {
    let (mut greet, mut compact) = (true, false);
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("show_home_greeting=") { greet = v.trim() != "0"; }
        if let Some(v) = l.strip_prefix("taskbar_size=") { compact = v.trim() == "compact"; }
    }
    (greet, compact)
}

fn write_desktop_conf(path: &std::path::Path, greet: bool, compact: bool) {
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    let body = format!(
        "show_home_greeting={}\ntaskbar_size={}\n",
        if greet { "1" } else { "0" },
        if compact { "compact" } else { "normal" }
    );
    let _ = std::fs::write(path, body);
}

fn build_desktop_taskbar_card(status_lbl: &Label) -> GtkBox {
    let card = make_card(10);
    let title = Label::new(Some("Desktop & Taskbar"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    let sub = Label::new(Some("Customize Home greeting and Slim Taskbar density"));
    sub.add_css_class("bento-sub");
    sub.set_xalign(0.0);
    card.append(&title);
    card.append(&sub);

    let conf_path = desktop_conf_path();
    let (init_greet, init_compact) = std::fs::read_to_string(&conf_path)
        .map(|t| parse_desktop_conf(&t))
        .unwrap_or((true, false));
    let state_greet = Rc::new(Cell::new(init_greet));
    let state_compact = Rc::new(Cell::new(init_compact));

    // Row 1: Home Greeting toggle
    let r1 = GtkBox::new(Orientation::Horizontal, 10);
    r1.add_css_class("settings-row");
    let r1_txt = GtkBox::new(Orientation::Vertical, 2);
    r1_txt.set_hexpand(true);
    let r1_lbl = Label::new(Some("Home Greeting"));
    r1_lbl.add_css_class("ctrl-label");
    r1_lbl.set_xalign(0.0);
    let r1_sub = Label::new(Some("Show time-of-day greeting above Spotlight search"));
    r1_sub.add_css_class("bento-sub");
    r1_sub.set_xalign(0.0);
    r1_txt.append(&r1_lbl);
    r1_txt.append(&r1_sub);
    let sw = gtk4::Switch::new();
    sw.set_active(init_greet);
    sw.set_valign(Align::Center);
    {
        let (sg, sc, cp, st) = (Rc::clone(&state_greet), Rc::clone(&state_compact), conf_path.clone(), status_lbl.clone());
        sw.connect_state_set(move |_, active| {
            sg.set(active);
            write_desktop_conf(&cp, active, sc.get());
            st.set_text(if active { "Home greeting enabled" } else { "Home greeting hidden" });
            st.set_visible(true);
            glib::Propagation::Proceed
        });
    }
    r1.append(&r1_txt);
    r1.append(&sw);
    card.append(&r1);

    // Row 2: Slim Taskbar size
    let r2 = GtkBox::new(Orientation::Horizontal, 10);
    r2.add_css_class("settings-row");
    let r2_txt = GtkBox::new(Orientation::Vertical, 2);
    r2_txt.set_hexpand(true);
    let r2_lbl = Label::new(Some("Slim Taskbar Size"));
    r2_lbl.add_css_class("ctrl-label");
    r2_lbl.set_xalign(0.0);
    let r2_sub = Label::new(Some("Adjust bottom dock icon size (20px Compact / 24px Normal)"));
    r2_sub.add_css_class("bento-sub");
    r2_sub.set_xalign(0.0);
    r2_txt.append(&r2_lbl);
    r2_txt.append(&r2_sub);

    let seg = GtkBox::new(Orientation::Horizontal, 6);
    seg.add_css_class("ctrl-seg");
    seg.set_valign(Align::Center);
    let b_cmp = Button::with_label("Compact");
    b_cmp.add_css_class("ctrl-seg-btn");
    let b_nrm = Button::with_label("Normal");
    b_nrm.add_css_class("ctrl-seg-btn");
    if init_compact { b_cmp.add_css_class("active"); } else { b_nrm.add_css_class("active"); }
    let apply_tb: Rc<dyn Fn(bool)> = {
        let (sg, sc, cp, st, bc, bn) = (
            Rc::clone(&state_greet), Rc::clone(&state_compact), conf_path.clone(),
            status_lbl.clone(), b_cmp.clone(), b_nrm.clone(),
        );
        Rc::new(move |compact: bool| {
            if compact == sc.get() { return; }
            sc.set(compact);
            if compact { bc.add_css_class("active"); bn.remove_css_class("active"); }
            else { bn.add_css_class("active"); bc.remove_css_class("active"); }
            write_desktop_conf(&cp, sg.get(), compact);
            st.set_text(if compact { "Taskbar set to Compact (20px)" } else { "Taskbar set to Normal (24px)" });
            st.set_visible(true);
        })
    };
    { let f = Rc::clone(&apply_tb); b_cmp.connect_clicked(move |_| f(true)); }
    { let f = Rc::clone(&apply_tb); b_nrm.connect_clicked(move |_| f(false)); }
    seg.append(&b_cmp);
    seg.append(&b_nrm);
    r2.append(&r2_txt);
    r2.append(&seg);
    card.append(&r2);
    card
}

#[cfg(test)]
mod desktop_conf_tests {
    use super::{parse_desktop_conf, write_desktop_conf};
    #[test]
    fn roundtrips_desktop_conf() {
        let tmp = std::env::temp_dir().join("minios_test_desktop.conf");
        write_desktop_conf(&tmp, false, true);
        let raw = std::fs::read_to_string(&tmp).unwrap_or_default();
        assert_eq!(parse_desktop_conf(&raw), (false, true));
        let _ = std::fs::remove_file(&tmp);
    }
}
