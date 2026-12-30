use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Entry,
    EventControllerKey, Image, Label, Orientation, Overlay, Scale, ScrolledWindow, Switch,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use myos_core::power::PowerAction;
use myos_core::{audio, battery, brightness, power, wifi, SystemRunner};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--blur-wallpaper" {
        return match generate_blurred_wallpaper(&args[2], &args[3]) {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(e) => { eprintln!("blur-wallpaper error: {e}"); glib::ExitCode::FAILURE }
        };
    }
    let app = Application::builder()
        .application_id("dev.minios.control")
        .build();
    app.connect_activate(build_ui);
    app.run()
}

fn latest_sender(apply: fn(u8)) -> std::sync::mpsc::Sender<u8> {
    let (tx, rx) = std::sync::mpsc::channel::<u8>();
    std::thread::spawn(move || {
        let mut last = None;
        while let Ok(mut v) = rx.recv() {
            while let Ok(n) = rx.try_recv() {
                v = n;
            }
            if last != Some(v) {
                apply(v);
                last = Some(v);
            }
        }
    });
    tx
}

fn read_kbd_backlight() -> Option<u8> {
    let out = Command::new("brightnessctl")
        .args(["-d", "smc::kbd_backlight", "-m", "info"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout);
    line.split(',')
        .nth(3)?
        .trim()
        .trim_end_matches('%')
        .parse()
        .ok()
}

fn set_kbd_backlight(pct: u8) {
    let _ = Command::new("brightnessctl")
        .args(["-d", "smc::kbd_backlight", "set", &format!("{pct}%")])
        .status();
}

fn bt_is_powered() -> bool {
    Command::new("bluetoothctl")
        .arg("show")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("Powered: yes"))
        .unwrap_or(false)
}

fn bt_set_powered(on: bool) -> bool {
    let _ = Command::new("bluetoothctl")
        .args(["power", if on { "on" } else { "off" }])
        .status();
    bt_is_powered()
}

fn mic_is_muted() -> bool {
    Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("MUTED"))
        .unwrap_or(false)
}

fn mic_toggle_mute() -> bool {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
        .status();
    mic_is_muted()
}

fn saved_wifi_names() -> HashSet<String> {
    Command::new("nmcli")
        .args(["-t", "-f", "NAME", "connection", "show"])
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn load_css() {
    let provider = CssProvider::new();
    let user_css = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/style.css"));

    if let Some(ref path) = user_css {
        if path.exists() {
            provider.load_from_path(path);
        } else {
            #[allow(deprecated)]
            provider.load_from_data(FALLBACK_CSS);
        }
        // minios_css_watch: event-driven hot-reload via gio::FileMonitor
        let watch_path = path.clone();
        let watch_provider = provider.clone();
        let last_mtime = std::cell::Cell::new(
            std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok(),
        );
        let gfile = gtk4::gio::File::for_path(&watch_path);
        if let Ok(monitor) = gfile.monitor_file(
            gtk4::gio::FileMonitorFlags::NONE,
            gtk4::gio::Cancellable::NONE,
        ) {
            monitor.connect_changed(move |_, _, _, _| {
                let cur = std::fs::metadata(&watch_path).and_then(|m| m.modified()).ok();
                if cur.is_some() && cur != last_mtime.get() {
                    last_mtime.set(cur);
                    watch_provider.load_from_path(&watch_path);
                }
            });
            thread_local! {
                static CSS_MONITOR: std::cell::RefCell<Option<gtk4::gio::FileMonitor>> =
                    const { std::cell::RefCell::new(None) };
            }
            CSS_MONITOR.with(|slot| *slot.borrow_mut() = Some(monitor));
        }
    } else {
        #[allow(deprecated)]
        provider.load_from_data(FALLBACK_CSS);
    }

    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn make_card(spacing: i32) -> GtkBox {
    let c = GtkBox::new(Orientation::Vertical, spacing);
    c.add_css_class("card");
    c
}

fn make_bento_tile(icon_name: &str, title: &str, subtitle: &str) -> (Button, GtkBox, Image, Label) {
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

fn slider_block(icon_name: &str, title: &str, initial: u8, min: f64) -> (GtkBox, Scale, Label) {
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

fn power_button(icon_name: &str, label: &str) -> (Button, Label) {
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

fn build_battery_pill() -> GtkBox {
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

fn build_ui(app: &Application) {
    if !app.windows().is_empty() {
        for win in app.windows() {
            win.close();
        }
        return;
    }
    load_css();
    let blurred_bg = capture_blurred_backdrop();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Control Center")
        .build();
    window.add_css_class("dim");

    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(e, true);
    }
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    // === Unified Dark Bento Sheet ===
    let sheet = GtkBox::new(Orientation::Vertical, 12);
    sheet.add_css_class("control-sheet");
    sheet.set_halign(Align::Center);
    sheet.set_valign(Align::Center);
    sheet.set_size_request(660, -1);

    let modal_only = std::env::var("MINIOS_MODAL_ONLY").is_ok();
    if modal_only {
        sheet.set_visible(false);
    }
    let overlay = Overlay::new();

    // === Shared Confirm Dialog Overlay (Shut Down / Reboot) ===
    let modal_backdrop = GtkBox::new(Orientation::Vertical, 0);
    modal_backdrop.add_css_class("confirm-backdrop");
    modal_backdrop.set_hexpand(true);
    modal_backdrop.set_vexpand(true);
    modal_backdrop.set_visible(false);

    let modal_card = GtkBox::new(Orientation::Vertical, 10);
    modal_card.add_css_class("confirm-dialog");
    modal_card.set_halign(Align::Center);
    modal_card.set_valign(Align::Center);
    modal_card.set_hexpand(true);
    modal_card.set_vexpand(true);
    modal_card.set_size_request(360, -1);

    let modal_title = Label::new(None);
    modal_title.add_css_class("confirm-title");
    modal_title.set_xalign(0.0);

    let modal_body = Label::new(Some("Unsaved work will be lost."));
    modal_body.add_css_class("confirm-body");
    modal_body.set_xalign(0.0);

    let modal_btns = GtkBox::new(Orientation::Horizontal, 10);
    modal_btns.add_css_class("confirm-actions");
    modal_btns.set_homogeneous(true);

    let modal_cancel = Button::with_label("Cancel");
    modal_cancel.add_css_class("confirm-cancel-btn");

    let modal_confirm = Button::with_label("Shut Down");
    modal_confirm.add_css_class("confirm-action-btn");

    modal_btns.append(&modal_cancel);
    modal_btns.append(&modal_confirm);

    modal_card.append(&modal_title);
    modal_card.append(&modal_body);
    modal_card.append(&modal_btns);
    modal_backdrop.append(&modal_card);

    let pending_action: Rc<Cell<Option<PowerAction>>> = Rc::new(Cell::new(None));

    let mb_cancel = modal_backdrop.clone();
    let pa_cancel = Rc::clone(&pending_action);
    let sh_cancel = sheet.clone();
    let win_cancel = window.clone();
    modal_cancel.connect_clicked(move |_| {
        pa_cancel.set(None);
        if modal_only {
            win_cancel.close();
            return;
        }
        mb_cancel.set_visible(false);
        sh_cancel.set_sensitive(true);
    });

    let click = gtk4::GestureClick::new();
    let w_click = window.clone();
    let ov_click = overlay.clone();
    let mb_click = modal_backdrop.clone();
    let pa_click = Rc::clone(&pending_action);
    let sh_click = sheet.clone();
    click.connect_released(move |_, _, x, y| {
        if let Some(target) = w_click.pick(x, y, gtk4::PickFlags::DEFAULT) {
            if mb_click.is_visible() {
                if target == *mb_click.upcast_ref::<gtk4::Widget>() {
                    pa_click.set(None);
                    if modal_only {
                        w_click.close();
                    } else {
                        mb_click.set_visible(false);
                        sh_click.set_sensitive(true);
                    }
                }
            } else if target == *w_click.upcast_ref::<gtk4::Widget>()
                || target == *ov_click.upcast_ref::<gtk4::Widget>()
            {
                w_click.close();
            }
        }
    });
    window.add_controller(click);

    let key_ctrl = EventControllerKey::new();
    let win_esc = window.clone();
    let mb_esc = modal_backdrop.clone();
    let pa_esc = Rc::clone(&pending_action);
    let sheet_esc = sheet.clone();
    let mc_tab = modal_cancel.clone();
    let mo_tab = modal_confirm.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            if mb_esc.is_visible() {
                pa_esc.set(None);
                if modal_only {
                    win_esc.close();
                } else {
                    mb_esc.set_visible(false);
                    sheet_esc.set_sensitive(true);
                }
                return glib::Propagation::Stop;
            }
            win_esc.close();
            return glib::Propagation::Stop;
        }
        if mb_esc.is_visible() && (key == gdk::Key::Tab || key == gdk::Key::ISO_Left_Tab) {
            if mc_tab.has_focus() {
                mo_tab.grab_focus();
            } else {
                mc_tab.grab_focus();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctrl);


    // Header: Title + Battery Pill + Visible Close Button
    let header = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Control Center"));
    title.add_css_class("ctrl-sheet-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let is_light = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| std::fs::read_to_string(h.join(".config/myos/theme")).ok())
        .map(|s| s.trim() == "light")
        .unwrap_or(false);

    let bat_pill = build_battery_pill();

    let close_btn = Button::new();
    let close_img = Image::from_icon_name("window-close-symbolic");
    close_img.set_pixel_size(14);
    close_btn.set_child(Some(&close_img));
    close_btn.add_css_class("ctrl-close-btn");
    close_btn.set_tooltip_text(Some("Close (Esc)"));
    let win_close = window.clone();
    close_btn.connect_clicked(move |_| win_close.close());

    header.append(&title);
    header.append(&bat_pill);
    header.append(&close_btn);
    sheet.append(&header);

    let status_lbl = Label::new(Some(""));
    status_lbl.set_xalign(0.0);
    status_lbl.add_css_class("status-msg");
    status_lbl.set_visible(false);

    // === Hero Profile & Wallpaper Banner (Control Center V5) ===
    let hero_wrap = Overlay::new();
    hero_wrap.add_css_class("ctrl-hero");
    hero_wrap.set_overflow(gtk4::Overflow::Hidden);
    hero_wrap.set_size_request(624, 92);

    let hero_bg = {
        let pic = gtk4::Picture::new();
        if let Some(tex) = load_hero_texture(&current_wallpaper_path()) {
            pic.set_paintable(Some(&tex));
        }
        pic.set_can_shrink(true);
        pic.set_size_request(624, 92);
        pic
    };
    hero_wrap.set_child(Some(&hero_bg));

    let hero_scrim = GtkBox::new(Orientation::Horizontal, 12);
    hero_scrim.add_css_class("ctrl-hero-scrim");
    hero_scrim.set_hexpand(true);
    hero_scrim.set_vexpand(true);
    hero_scrim.set_valign(Align::Fill);

    let av_path = format!(
        "{}/.config/myos/icons/minios-avatar.svg",
        std::env::var("HOME").unwrap_or_default()
    );
    let av_img = Image::from_file(&av_path);
    av_img.set_pixel_size(48);
    av_img.add_css_class("ctrl-hero-avatar");

    let hero_meta = GtkBox::new(Orientation::Vertical, 2);
    hero_meta.set_valign(Align::Center);
    hero_meta.set_hexpand(true);
    let cur_user = std::env::var("USER").unwrap_or_else(|_| "user".to_string());
    let hero_user = Label::new(Some(&cur_user));
    hero_user.add_css_class("ctrl-hero-name");
    hero_user.set_xalign(0.0);
    let hero_sub = Label::new(Some(if is_light { "MiniOS · Light Glass" } else { "MiniOS · Dark Glass" }));
    hero_sub.add_css_class("ctrl-hero-sub");
    hero_sub.set_xalign(0.0);
    hero_meta.append(&hero_user);
    hero_meta.append(&hero_sub);

    let hero_actions = GtkBox::new(Orientation::Horizontal, 6);
    hero_actions.set_valign(Align::Center);
    let av_chg = Button::with_label("Photo");
    av_chg.add_css_class("ctrl-hero-btn");
    av_chg.set_tooltip_text(Some("Change profile photo"));
    let wp_chg = Button::with_label("Wallpaper");
    wp_chg.add_css_class("ctrl-hero-btn");
    wp_chg.set_tooltip_text(Some("Change wallpaper for current theme"));
    let pers_rst = Button::with_label("Reset");
    pers_rst.add_css_class("ctrl-hero-btn-ghost");
    pers_rst.set_tooltip_text(Some("Reset photo and wallpaper to default"));
    hero_actions.append(&av_chg);
    hero_actions.append(&wp_chg);
    hero_actions.append(&pers_rst);

    hero_scrim.append(&av_img);
    hero_scrim.append(&hero_meta);
    hero_scrim.append(&hero_actions);
    hero_wrap.add_overlay(&hero_scrim);
    sheet.append(&hero_wrap);

    {
        let (win_c, st_c, img_c, path_c) = (window.clone(), status_lbl.clone(), av_img.clone(), av_path.clone());
        av_chg.connect_clicked(move |_| {
            let (st2, img2, p2) = (st_c.clone(), img_c.clone(), path_c.clone());
            pick_image(win_c.clone(), "Choose Profile Photo", move |chosen| {
                let (img3, p3) = (img2.clone(), p2.clone());
                run_personalize(
                    vec!["avatar".into(), chosen.to_string_lossy().into_owned()],
                    st2.clone(),
                    move || img3.set_from_file(Some(&p3)),
                );
            });
        });
    }
    {
        let (win_c, st_c, bg_c) = (window.clone(), status_lbl.clone(), hero_bg.clone());
        wp_chg.connect_clicked(move |_| {
            let (st2, bg2) = (st_c.clone(), bg_c.clone());
            pick_image(win_c.clone(), "Choose Wallpaper", move |chosen| {
                let bg3 = bg2.clone();
                run_personalize(
                    vec!["wallpaper".into(), chosen.to_string_lossy().into_owned()],
                    st2.clone(),
                    move || if let Some(tex) = load_hero_texture(&current_wallpaper_path()) { bg3.set_paintable(Some(&tex)); },
                );
            });
        });
    }
    {
        let (st_c, img_c, path_c, bg_c) = (status_lbl.clone(), av_img.clone(), av_path.clone(), hero_bg.clone());
        pers_rst.connect_clicked(move |_| {
            let (st2, img2, p2, bg2) = (st_c.clone(), img_c.clone(), path_c.clone(), bg_c.clone());
            run_personalize(vec!["avatar-reset".into()], st2.clone(), move || {
                img2.set_from_file(Some(&p2));
                let bg3 = bg2.clone();
                run_personalize(vec!["wallpaper-reset".into()], st2.clone(), move || {
                    if let Some(tex) = load_hero_texture(&current_wallpaper_path()) { bg3.set_paintable(Some(&tex)); };
                });
            });
        });
    }

    let runner = SystemRunner;
    let wifi_on = wifi::is_enabled(&runner).unwrap_or(false);
    let audio_state = audio::get_state(&runner).unwrap_or(audio::AudioState {
        volume_percent: 50,
        muted: false,
    });
    let bt_on = bt_is_powered();
    let mic_muted = mic_is_muted();

    // === 2-Column Body ===
    let cols = GtkBox::new(Orientation::Horizontal, 14);
    cols.set_homogeneous(true);

    // --- Left Column: Bluetooth & Mic Quick Tiles + Sliders + Power ---
    let left_col = GtkBox::new(Orientation::Vertical, 12);

    let bento_row = GtkBox::new(Orientation::Horizontal, 12);
    bento_row.set_homogeneous(true);

    let (bt_tile, bt_badge, bt_icon, bt_sub) = make_bento_tile(
        if bt_on { "bluetooth-active-symbolic" } else { "bluetooth-disabled-symbolic" },
        "Bluetooth",
        if bt_on { "On" } else { "Off" },
    );
    bt_badge.add_css_class(if bt_on { "is-blue" } else { "is-off" });
    if bt_on { bt_tile.add_css_class("is-active-blue"); }
    let bt_state = Rc::new(Cell::new(bt_on));
    let bt_state_c = Rc::clone(&bt_state);
    let bt_badge_c = bt_badge.clone();
    let bt_icon_c = bt_icon.clone();
    let bt_sub_c = bt_sub.clone();
    bt_tile.connect_clicked(move |btn| {
        let next = !bt_state_c.get();
        btn.set_sensitive(false);
        bt_sub_c.set_text(if next { "Turning on…" } else { "Turning off…" });
        let (btn, st, badge, icon, sub) = (
            btn.clone(),
            Rc::clone(&bt_state_c),
            bt_badge_c.clone(),
            bt_icon_c.clone(),
            bt_sub_c.clone(),
        );
        glib::spawn_future_local(async move {
            let actual = gtk4::gio::spawn_blocking(move || bt_set_powered(next))
                .await
                .unwrap_or(next);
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

    let (mic_tile, mic_badge, mic_icon, mic_sub) = make_bento_tile(
        if mic_muted {
            "microphone-sensitivity-muted-symbolic"
        } else {
            "audio-input-microphone-symbolic"
        },
        "Microphone",
        if mic_muted { "Off" } else { "On" },
    );
    mic_badge.add_css_class(if mic_muted { "is-off" } else { "is-purple" });
    if !mic_muted { mic_tile.add_css_class("is-active-purple"); }
    let mb_c = mic_badge.clone();
    let mi_c = mic_icon.clone();
    let ms_c = mic_sub.clone();
    let mt_c = mic_tile.clone();
    mic_tile.connect_clicked(move |_| {
        let muted = mic_toggle_mute();
        mb_c.remove_css_class("is-purple");
        mb_c.remove_css_class("is-off");
        mt_c.remove_css_class("is-active-purple");
        if muted {
            mb_c.add_css_class("is-off");
            mi_c.set_icon_name(Some("microphone-sensitivity-muted-symbolic"));
            ms_c.set_text("Off");
        } else {
            mt_c.add_css_class("is-active-purple");
            mb_c.add_css_class("is-purple");
            mi_c.set_icon_name(Some("audio-input-microphone-symbolic"));
            ms_c.set_text("On");
        }
    });

    bento_row.append(&bt_tile);
    bento_row.append(&mic_tile);
    left_col.append(&bento_row);

    let bento_row2 = GtkBox::new(Orientation::Horizontal, 10);
    bento_row2.set_homogeneous(true);

    let (theme_tile, theme_badge, _, _) = make_bento_tile(
        if is_light { "weather-clear-symbolic" } else { "weather-clear-night-symbolic" },
        "Theme",
        if is_light { "Light" } else { "Dark" },
    );
    if is_light {
        theme_badge.add_css_class("is-orange");
        theme_tile.add_css_class("is-active-orange");
    } else {
        theme_badge.add_css_class("is-purple");
        theme_tile.add_css_class("is-active-purple");
    }
    theme_tile.connect_clicked(|_| {
        if let Ok(mut child) = Command::new("minios-theme")
            .args(["toggle", "--reopen-control"])
            .spawn()
        {
            std::thread::spawn(move || { let _ = child.wait(); });
        }
    });

    let mem_snapshot = myos_core::memory::read_default().ok();
    let mem_pct_str = mem_snapshot
        .as_ref()
        .map(|m| format!("RAM {}%", m.percent))
        .unwrap_or_else(|| "System".to_string());
    let (mon_tile, mon_badge, _, _) = make_bento_tile(
        "utilities-system-monitor-symbolic",
        "Monitor",
        &mem_pct_str,
    );
    mon_badge.add_css_class("is-green");
    mon_tile.add_css_class("is-active-green");
    let win_mon_tile = window.clone();
    mon_tile.connect_clicked(move |_| {
        if let Ok(mut child) = Command::new("foot")
            .args(["-a", "minios-monitor", "-T", "System Monitor", "-e", "top"])
            .spawn()
        {
            std::thread::spawn(move || { let _ = child.wait(); });
        }
        win_mon_tile.close();
    });

    bento_row2.append(&theme_tile);
    bento_row2.append(&mon_tile);
    left_col.append(&bento_row2);

    // Sliders Card
    let sliders_card = make_card(14);
    sliders_card.set_vexpand(true);

    let (vol_wrap, vol_scale, vol_val) = slider_block(
        "audio-volume-high-symbolic",
        "Sound",
        audio_state.volume_percent,
        0.0,
    );
    let vol_tx = latest_sender(|v| {
        let _ = audio::set_volume(&SystemRunner, v);
    });
    vol_scale.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(0.0, 100.0) as u8;
        vol_val.set_text(&format!("{pct}%"));
        let _ = vol_tx.send(pct);
    });
    vol_scale.add_css_class("slider-blue");
    sliders_card.append(&vol_wrap);

    let br_pct = brightness::get_state(&runner).map(|b| b.percent).unwrap_or(50);
    let (br_wrap, br_scale, br_val) = slider_block(
        "display-brightness-symbolic",
        "Display",
        br_pct.max(1),
        1.0,
    );
    let br_tx = latest_sender(|v| {
        let _ = brightness::set_percent(&SystemRunner, v);
    });
    br_scale.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(1.0, 100.0) as u8;
        br_val.set_text(&format!("{pct}%"));
        let _ = br_tx.send(pct);
    });
    br_scale.add_css_class("slider-orange");
    sliders_card.append(&br_wrap);

    if let Some(kbd_pct) = read_kbd_backlight() {
        let (kbd_wrap, kbd_scale, kbd_val) = slider_block(
            "keyboard-brightness-symbolic",
            "Keyboard",
            kbd_pct,
            0.0,
        );
        let kbd_tx = latest_sender(set_kbd_backlight);
        kbd_scale.connect_value_changed(move |s| {
            let pct = s.value().round().clamp(0.0, 100.0) as u8;
            kbd_val.set_text(&format!("{pct}%"));
            let _ = kbd_tx.send(pct);
        });
        kbd_scale.add_css_class("slider-purple");
        sliders_card.append(&kbd_wrap);
    }

    left_col.append(&sliders_card);

    // Power Segmented Card
    let pwr_card = GtkBox::new(Orientation::Horizontal, 0);
    pwr_card.add_css_class("ctrl-power-footer");
    let pwr_box = GtkBox::new(Orientation::Horizontal, 10);
    pwr_box.set_hexpand(true);
    pwr_box.set_homogeneous(true);

    let (suspend_btn, _) = power_button("sleep-symbolic", "Sleep");
    let (reboot_btn, _) = power_button("view-refresh-symbolic", "Reboot");
    let (poweroff_btn, _) = power_button("system-shutdown-symbolic", "Shut Down");
    poweroff_btn.add_css_class("danger-btn");

    let st_sus = status_lbl.clone();
    let win_sus = window.clone();
    suspend_btn.connect_clicked(move |_| {
        if let Err(e) = power::execute(&SystemRunner, PowerAction::Suspend) {
            set_status(&st_sus, &e.to_string());
        } else {
            win_sus.close();
        }
    });

    let pa_exec = Rc::clone(&pending_action);
    let mb_exec = modal_backdrop.clone();
    let sh_exec = sheet.clone();
    let st_exec = status_lbl.clone();
    modal_confirm.connect_clicked(move |_| {
        if let Some(act) = pa_exec.take() {
            mb_exec.set_visible(false);
            sh_exec.set_sensitive(true);
            if let Err(e) = power::execute(&SystemRunner, act) {
                set_status(&st_exec, &e.to_string());
            }
        }
    });

    let open_confirm = {
        let sheet = sheet.clone();
        let modal_backdrop = modal_backdrop.clone();
        let modal_title = modal_title.clone();
        let modal_confirm = modal_confirm.clone();
        let modal_cancel = modal_cancel.clone();
        let pending_action = Rc::clone(&pending_action);
        move |title_text: &'static str, btn_text: &'static str, cls: &'static str, act: PowerAction| {
            modal_title.set_text(title_text);
            modal_confirm.set_label(btn_text);
            modal_confirm.remove_css_class("confirm-danger");
            modal_confirm.remove_css_class("confirm-warn");
            modal_confirm.add_css_class(cls);
            pending_action.set(Some(act));
            sheet.set_sensitive(false);
            modal_backdrop.set_visible(true);
            modal_cancel.grab_focus();
        }
    };

    let open_reboot = open_confirm.clone();
    reboot_btn.connect_clicked(move |_| {
        open_reboot("Reboot miniOS?", "Reboot", "confirm-warn", PowerAction::Reboot);
    });
    let open_shutdown = open_confirm.clone();
    poweroff_btn.connect_clicked(move |_| {
        open_shutdown("Shut down miniOS?", "Shut Down", "confirm-danger", PowerAction::PowerOff);
    });
    if let Ok(mode) = std::env::var("MINIOS_PREVIEW_MODAL") {
        let open_prev = open_confirm;
        glib::idle_add_local_once(move || match mode.as_str() {
            "shutdown" => open_prev("Shut down miniOS?", "Shut Down", "confirm-danger", PowerAction::PowerOff),
            "reboot" => open_prev("Reboot miniOS?", "Reboot", "confirm-warn", PowerAction::Reboot),
            _ => {}
        });
    }

    pwr_box.append(&suspend_btn);
    pwr_box.append(&reboot_btn);
    pwr_box.append(&poweroff_btn);
    pwr_card.append(&pwr_box);


    // --- Right Column: Compact Wi-Fi Card + System Snapshot Card ---
    let right_col = GtkBox::new(Orientation::Vertical, 12);

    let wifi_card = make_card(8);
    wifi_card.set_vexpand(true);

    let wifi_header = GtkBox::new(Orientation::Horizontal, 8);
    let wifi_lbl = Label::new(Some("Wi-Fi"));
    wifi_lbl.add_css_class("section-title");
    wifi_lbl.set_xalign(0.0);
    wifi_lbl.set_hexpand(true);

    let refresh_btn = Button::with_label("Scan");
    refresh_btn.add_css_class("ctrl-pill-btn");

    let wifi_switch = Switch::new();
    wifi_switch.set_valign(Align::Center);
    wifi_switch.set_active(wifi_on);

    wifi_header.append(&wifi_lbl);
    wifi_header.append(&refresh_btn);
    wifi_header.append(&wifi_switch);
    wifi_card.append(&wifi_header);

    let wifi_list = GtkBox::new(Orientation::Vertical, 6);
    let wifi_scroll = ScrolledWindow::builder()
        .min_content_height(155)
        .vexpand(true)
        .hexpand(true)
        .child(&wifi_list)
        .build();
    wifi_card.append(&wifi_scroll);

    // System 3-Column KPI Strip Card
    let sys_card = make_card(10);
    let (mem_big, mem_sub, mem_frac) = match mem_snapshot {
        Some(m) => (
            format!("{}%", m.percent),
            format!("{:.1}/{:.1} GB", m.used_mb as f64 / 1024.0, m.total_mb as f64 / 1024.0),
            f64::from(m.percent) / 100.0,
        ),
        None => ("--".to_string(), "--".to_string(), 0.0),
    };
    let (disk_big, disk_sub) = Command::new("df")
        .args(["-BG", "--output=used,size", "/"])
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            let line = s.lines().nth(1)?;
            let mut it = line.split_whitespace();
            let used = it.next()?.trim_end_matches('G');
            let total = it.next()?.trim_end_matches('G');
            Some((format!("{used} GB"), format!("of {total} GB")))
        })
        .unwrap_or_else(|| ("--".to_string(), "--".to_string()));
    let uptime_big = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map(|secs| {
            let mins = (secs as u64) / 60;
            let h = mins / 60;
            let m = mins % 60;
            if h > 0 { format!("{h}h {m}m") } else { format!("{m}m") }
        })
        .unwrap_or_else(|| "--".to_string());

    let kpi_row = GtkBox::new(Orientation::Horizontal, 8);
    kpi_row.set_homogeneous(true);
    let mk_kpi = |title: &str, big: &str, sub: &str| {
        let bx = GtkBox::new(Orientation::Vertical, 2);
        bx.add_css_class("ctrl-kpi-box");
        let tl = Label::new(Some(title));
        tl.add_css_class("ctrl-kpi-title");
        tl.set_xalign(0.0);
        let bl = Label::new(Some(big));
        bl.add_css_class("ctrl-kpi-big");
        bl.set_xalign(0.0);
        let sl = Label::new(Some(sub));
        sl.add_css_class("ctrl-kpi-sub");
        sl.set_xalign(0.0);
        bx.append(&tl);
        bx.append(&bl);
        bx.append(&sl);
        bx
    };
    kpi_row.append(&mk_kpi("MEMORY", &mem_big, &mem_sub));
    kpi_row.append(&mk_kpi("STORAGE", &disk_big, &disk_sub));
    kpi_row.append(&mk_kpi("UPTIME", &uptime_big, "Active"));

    let mem_bar = gtk4::ProgressBar::new();
    mem_bar.add_css_class("ctrl-sys-bar");
    mem_bar.set_fraction(mem_frac);

    sys_card.append(&kpi_row);
    sys_card.append(&mem_bar);

    right_col.append(&wifi_card);
    right_col.append(&sys_card);

    populate_wifi(&wifi_list, &status_lbl, None, false);

    let wl_c = wifi_list.clone();
    let st_c = status_lbl.clone();
    let rb_c = refresh_btn.clone();
    refresh_btn.connect_clicked(move |_| populate_wifi(&wl_c, &st_c, Some(rb_c.clone()), true));

    let wl_sw = wifi_list.clone();
    let st_sw = status_lbl.clone();
    wifi_switch.connect_state_set(move |sw, active| {
        let (sw, list, st) = (sw.clone(), wl_sw.clone(), st_sw.clone());
        sw.set_sensitive(false);
        glib::spawn_future_local(async move {
            let res = gtk4::gio::spawn_blocking(move || {
                wifi::set_enabled(&SystemRunner, active).map_err(|e| e.to_string())
            })
            .await;
            sw.set_sensitive(true);
            match res {
                Ok(Ok(())) => populate_wifi(&list, &st, None, false),
                Ok(Err(e)) => set_status(&st, &e),
                Err(_) => set_status(&st, "Wi-Fi task failed"),
            }
        });
        glib::Propagation::Proceed
    });

    cols.append(&left_col);
    cols.append(&right_col);
    sheet.append(&cols);
    sheet.append(&pwr_card);
    sheet.append(&status_lbl);

    overlay.set_hexpand(true);
    overlay.set_vexpand(true);
    overlay.set_child(Some(&sheet));
    overlay.add_overlay(&modal_backdrop);
    if let Some(tex) = blurred_bg {
        let root = Overlay::new();
        let bg_pic = gtk4::Picture::for_paintable(&tex);
        bg_pic.set_hexpand(true);
        bg_pic.set_vexpand(true);
        bg_pic.set_can_shrink(true);
        bg_pic.set_can_target(false);
        let scrim = GtkBox::new(Orientation::Vertical, 0);
        scrim.add_css_class("ctrl-blur-scrim");
        scrim.set_hexpand(true);
        scrim.set_vexpand(true);
        scrim.set_can_target(false);
        root.set_child(Some(&bg_pic));
        root.add_overlay(&scrim);
        root.add_overlay(&overlay);
        window.set_child(Some(&root));
    } else {
        window.set_child(Some(&overlay));
    }
    window.present();
}


fn current_wallpaper_path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mode = std::fs::read_to_string(home.join(".config/myos/theme"))
        .map(|s| if s.trim() == "light" { "light" } else { "dark" })
        .unwrap_or("dark");
    let custom = home.join(format!(".config/myos/wallpaper-custom-{mode}"));
    if custom.is_file() {
        return custom;
    }
    if mode == "light" {
        home.join("myos/config/theme/wallpaper-light.png")
    } else {
        home.join("myos/config/theme/wallpaper.png")
    }
}

fn load_hero_texture(path: &PathBuf) -> Option<gdk::Texture> {
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 624, -1, true).ok()?;
    let (w, h) = (pb.width(), pb.height());
    let cropped = if h > 92 {
        pb.new_subpixbuf(0, (h - 92) / 2, w.min(624), 92)
    } else {
        pb
    };
    Some(gdk::Texture::for_pixbuf(&cropped))
}

#[allow(deprecated)]
fn pick_image<F: Fn(PathBuf) + 'static>(win: ApplicationWindow, title: &str, on_pick: F) {
    let filter = gtk4::FileFilter::new();
    filter.set_name(Some("Images (PNG, JPG, WebP)"));
    for pat in ["*.png", "*.PNG", "*.jpg", "*.JPG", "*.jpeg", "*.JPEG", "*.webp", "*.WEBP"] {
        filter.add_pattern(pat);
    }

    let picker = gtk4::Window::builder()
        .title(title)
        .default_width(760)
        .default_height(480)
        .resizable(true)
        .build();
    picker.init_layer_shell();
    picker.set_layer(Layer::Overlay);
    picker.set_keyboard_mode(KeyboardMode::Exclusive);
    picker.add_css_class("picker-window");

    let root = GtkBox::new(Orientation::Vertical, 0);
    let chooser = gtk4::FileChooserWidget::new(gtk4::FileChooserAction::Open);
    chooser.set_vexpand(true);
    chooser.set_hexpand(true);
    chooser.add_filter(&filter);

    if let Ok(home) = std::env::var("HOME") {
        let dl = PathBuf::from(&home).join("Downloads");
        let start = if dl.is_dir() { dl } else { PathBuf::from(&home) };
        let _ = chooser.set_current_folder(Some(&gtk4::gio::File::for_path(start)));
    }

    let bar = GtkBox::new(Orientation::Horizontal, 8);
    bar.set_halign(Align::End);
    bar.set_margin_top(10);
    bar.set_margin_bottom(10);
    bar.set_margin_start(12);
    bar.set_margin_end(12);

    let cancel_btn = Button::with_label("Cancel");
    let select_btn = Button::with_label("Select");
    select_btn.add_css_class("suggested-action");
    bar.append(&cancel_btn);
    bar.append(&select_btn);

    root.append(&chooser);
    root.append(&bar);
    picker.set_child(Some(&root));

    win.set_visible(false);
    let on_pick = Rc::new(on_pick);

    {
        let (p_c, w_c) = (picker.clone(), win.clone());
        cancel_btn.connect_clicked(move |_| {
            p_c.close();
            w_c.set_visible(true);
        });
    }
    {
        let (p_c, w_c, ch_c, cb) = (picker.clone(), win.clone(), chooser.clone(), on_pick.clone());
        select_btn.connect_clicked(move |_| {
            if let Some(path) = ch_c.file().and_then(|f| f.path()) {
                cb(path);
            }
            p_c.close();
            w_c.set_visible(true);
        });
    }
    {
        let w_c = win.clone();
        picker.connect_close_request(move |_| {
            w_c.set_visible(true);
            glib::Propagation::Proceed
        });
    }

    picker.present();
}

fn run_personalize<F: Fn() + 'static>(args: Vec<String>, status_lbl: Label, on_done: F) {
    glib::spawn_future_local(async move {
        let res = gtk4::gio::spawn_blocking(move || {
            match Command::new("minios-personalize").args(&args).output() {
                Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
                Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                Err(e) => Err(e.to_string()),
            }
        })
        .await;
        match res {
            Ok(Ok(msg)) => {
                on_done();
                set_status(&status_lbl, if msg.is_empty() { "Updated" } else { &msg });
            }
            Ok(Err(e)) => set_status(&status_lbl, &format!("Error: {e}")),
            Err(_) => set_status(&status_lbl, "Personalize task failed"),
        }
    });
}

fn set_status(label: &Label, msg: &str) {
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

fn populate_wifi(list: &GtkBox, status_lbl: &Label, scan_btn: Option<Button>, force_rescan: bool) {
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

fn parse_ppm_p6(data: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut i = 0usize;
    let mut tokens = Vec::with_capacity(4);
    while tokens.len() < 4 && i < data.len() {
        while i < data.len() && data[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < data.len() && data[i] == b'#' {
            while i < data.len() && data[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < data.len() && !data[i].is_ascii_whitespace() {
            i += 1;
        }
        if start == i {
            break;
        }
        tokens.push(std::str::from_utf8(&data[start..i]).ok()?);
    }
    if tokens.len() < 4 || tokens[0] != "P6" || tokens[3] != "255" {
        return None;
    }
    let w: usize = tokens[1].parse().ok()?;
    let h: usize = tokens[2].parse().ok()?;
    if i >= data.len() || !data[i].is_ascii_whitespace() {
        return None;
    }
    i += 1;
    let need = w.checked_mul(h)?.checked_mul(3)?;
    if data.len().saturating_sub(i) < need {
        return None;
    }
    Some((w, h, data[i..i + need].to_vec()))
}

fn box_blur_rgb(src: &mut [u8], w: usize, h: usize, radius: usize, passes: usize) {
    if w == 0 || h == 0 || radius == 0 {
        return;
    }
    let mut tmp = vec![0u8; src.len()];
    let win = (radius * 2 + 1) as u32;
    let r_i = radius as isize;
    let w_max = (w - 1) as isize;
    let h_max = (h - 1) as isize;
    for _ in 0..passes {
        for y in 0..h {
            let row = y * w;
            let mut acc = [0u32; 3];
            for k in -r_i..=r_i {
                let x = k.clamp(0, w_max) as usize;
                let idx = (row + x) * 3;
                acc[0] += src[idx] as u32;
                acc[1] += src[idx + 1] as u32;
                acc[2] += src[idx + 2] as u32;
            }
            for x in 0..w {
                let dst = (row + x) * 3;
                tmp[dst] = (acc[0] / win) as u8;
                tmp[dst + 1] = (acc[1] / win) as u8;
                tmp[dst + 2] = (acc[2] / win) as u8;
                let rx = (x as isize - r_i).clamp(0, w_max) as usize;
                let ax = (x as isize + r_i + 1).clamp(0, w_max) as usize;
                let ri = (row + rx) * 3;
                let ai = (row + ax) * 3;
                for c in 0..3 {
                    acc[c] = acc[c] + src[ai + c] as u32 - src[ri + c] as u32;
                }
            }
        }
        for x in 0..w {
            let mut acc = [0u32; 3];
            for k in -r_i..=r_i {
                let y = k.clamp(0, h_max) as usize;
                let idx = (y * w + x) * 3;
                acc[0] += tmp[idx] as u32;
                acc[1] += tmp[idx + 1] as u32;
                acc[2] += tmp[idx + 2] as u32;
            }
            for y in 0..h {
                let dst = (y * w + x) * 3;
                src[dst] = (acc[0] / win) as u8;
                src[dst + 1] = (acc[1] / win) as u8;
                src[dst + 2] = (acc[2] / win) as u8;
                let ry = (y as isize - r_i).clamp(0, h_max) as usize;
                let ay = (y as isize + r_i + 1).clamp(0, h_max) as usize;
                let ri = (ry * w + x) * 3;
                let ai = (ay * w + x) * 3;
                for c in 0..3 {
                    acc[c] = acc[c] + tmp[ai + c] as u32 - tmp[ri + c] as u32;
                }
            }
        }
    }
}

fn capture_blurred_backdrop() -> Option<gdk::Texture> {
    let out = Command::new("grim")
        .args(["-s", "0.25", "-t", "ppm", "-"])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < 16 {
        return None;
    }
    let (w, h, mut rgb) = parse_ppm_p6(&out.stdout)?;
    box_blur_rgb(&mut rgb, w, h, 7, 3);
    let bytes = glib::Bytes::from_owned(rgb);
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_bytes(
        &bytes,
        gtk4::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        w as i32,
        h as i32,
        (w * 3) as i32,
    );
    Some(gdk::Texture::for_pixbuf(&pb))
}

fn generate_blurred_wallpaper(input: &str, output: &str) -> Result<(), String> {
    let pb = gtk4::gdk_pixbuf::Pixbuf::from_file(input).map_err(|e| format!("{e}"))?;
    let (sw, sh) = (pb.width() as f64, pb.height() as f64);
    let sc = (360.0 / sw).max(225.0 / sh);
    let (nw, nh) = ((sw * sc).ceil() as i32, (sh * sc).ceil() as i32);
    let scaled = pb.scale_simple(nw, nh, gtk4::gdk_pixbuf::InterpType::Bilinear).ok_or("scale")?;
    let crop = scaled.new_subpixbuf(((nw - 360) / 2).max(0), ((nh - 225) / 2).max(0), 360.min(nw), 225.min(nh));
    let (w, h, nc, rs) = (crop.width() as usize, crop.height() as usize, crop.n_channels() as usize, crop.rowstride() as usize);
    let raw = crop.read_pixel_bytes();
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let (si, di) = (y * rs + x * nc, (y * w + x) * 3);
            if nc >= 3 {
                rgb[di..di + 3].copy_from_slice(&raw[si..si + 3]);
            } else {
                let g = raw[si];
                rgb[di] = g;
                rgb[di + 1] = g;
                rgb[di + 2] = g;
            }
        }
    }
    box_blur_rgb(&mut rgb, w, h, 9, 3);
    let bytes = glib::Bytes::from_owned(rgb);
    let out = gtk4::gdk_pixbuf::Pixbuf::from_bytes(&bytes, gtk4::gdk_pixbuf::Colorspace::Rgb, false, 8, w as i32, h as i32, (w * 3) as i32);
    let tmp = format!("{output}.tmp");
    out.savev(&tmp, "png", &[]).map_err(|e| format!("{e}"))?;
    std::fs::rename(&tmp, output).map_err(|e| format!("{e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{box_blur_rgb, parse_ppm_p6};

    #[test]
    fn parses_valid_ppm_and_rejects_truncated() {
        let mut ppm = b"P6\n# comment\n2 1\n255\n".to_vec();
        ppm.extend_from_slice(&[10, 20, 30, 40, 50, 60]);
        let (w, h, rgb) = parse_ppm_p6(&ppm).expect("valid ppm");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgb, vec![10, 20, 30, 40, 50, 60]);
        assert!(parse_ppm_p6(&ppm[..ppm.len() - 1]).is_none());
    }

    #[test]
    fn box_blur_preserves_uniform_color() {
        let mut rgb = vec![120u8; 4 * 4 * 3];
        box_blur_rgb(&mut rgb, 4, 4, 2, 2);
        assert!(rgb.iter().all(|&v| v == 120));
    }
}
