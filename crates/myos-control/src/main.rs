mod blur;
mod system;
mod widgets;
mod settings_ui;
mod wifi_ui;

use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    Image, Label, Orientation, Overlay, ScrolledWindow, Stack, StackTransitionType, Switch,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use myos_core::power::PowerAction;
use myos_core::{audio, brightness, power, wifi, SystemRunner};

use blur::{capture_blurred_backdrop, generate_blurred_wallpaper};
use system::{
    bt_is_powered, bt_set_powered, current_wallpaper_path, latest_sender, load_hero_texture,
    mic_is_muted, mic_toggle_mute, read_kbd_backlight, set_kbd_backlight,
};
use widgets::{build_battery_pill, make_bento_tile, make_card, power_button, slider_block};
use wifi_ui::{populate_wifi, set_status};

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
    bat_pill.set_valign(Align::Center);

    let close_btn = Button::new();
    let close_img = Image::from_icon_name("window-close-symbolic");
    close_img.set_pixel_size(14);
    close_btn.set_child(Some(&close_img));
    close_btn.add_css_class("ctrl-close-btn");
    close_btn.set_valign(Align::Center);
    close_btn.set_halign(Align::Center);
    close_btn.set_tooltip_text(Some("Close (Esc)"));
    let win_close = window.clone();
    close_btn.connect_clicked(move |_| win_close.close());

    let tab_seg = GtkBox::new(Orientation::Horizontal, 3);
    tab_seg.add_css_class("ctrl-seg");
    tab_seg.set_valign(Align::Center);
    let tab_ctrl = Button::with_label("Control");
    tab_ctrl.add_css_class("ctrl-seg-btn");
    tab_ctrl.add_css_class("active");
    let tab_sett = Button::with_label("Settings");
    tab_sett.add_css_class("ctrl-seg-btn");
    tab_seg.append(&tab_ctrl);
    tab_seg.append(&tab_sett);

    header.append(&title);
    header.append(&tab_seg);
    header.append(&bat_pill);
    header.append(&close_btn);
    sheet.append(&header);

    let stack = Stack::new();
    stack.set_transition_type(StackTransitionType::Crossfade);
    stack.set_transition_duration(140);
    stack.set_vhomogeneous(false);
    let control_page = GtkBox::new(Orientation::Vertical, 12);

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
    control_page.append(&hero_wrap);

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
    control_page.append(&cols);
    control_page.append(&pwr_card);

    let settings_page = settings_ui::build_settings_page(&status_lbl);
    stack.add_named(&control_page, Some("control"));
    stack.add_named(&settings_page, Some("settings"));
    if std::env::var("MINIOS_CONTROL_TAB").as_deref() == Ok("settings") {
        stack.set_visible_child_name("settings");
        tab_sett.add_css_class("active");
        tab_ctrl.remove_css_class("active");
    } else {
        stack.set_visible_child_name("control");
    }

    {
        let (st_c, tc, ts) = (stack.clone(), tab_ctrl.clone(), tab_sett.clone());
        tab_ctrl.connect_clicked(move |_| {
            st_c.set_visible_child_name("control");
            tc.add_css_class("active");
            ts.remove_css_class("active");
        });
    }
    {
        let (st_c, tc, ts) = (stack.clone(), tab_ctrl.clone(), tab_sett.clone());
        tab_sett.connect_clicked(move |_| {
            st_c.set_visible_child_name("settings");
            ts.add_css_class("active");
            tc.remove_css_class("active");
        });
    }

    sheet.append(&stack);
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

