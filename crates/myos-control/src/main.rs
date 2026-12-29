use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Entry,
    EventControllerKey, Image, Label, Orientation, Scale, ScrolledWindow, Switch,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use myos_core::power::PowerAction;
use myos_core::{audio, brightness, power, wifi, SystemRunner};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

fn main() -> glib::ExitCode {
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

fn load_css() {
    let provider = CssProvider::new();
    let user_css = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".config/myos/style.css"));

    if let Some(path) = user_css.filter(|p| p.exists()) {
        provider.load_from_path(&path);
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

fn slider_block(
    icon_name: &str,
    title: &str,
    initial: u8,
    min: f64,
    extra_right: Option<&Button>,
) -> (GtkBox, Scale, Label) {
    let wrap = GtkBox::new(Orientation::Vertical, 6);

    let head = GtkBox::new(Orientation::Horizontal, 8);
    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    icon.add_css_class("ctrl-icon");

    let lbl = Label::new(Some(title));
    lbl.add_css_class("ctrl-label");
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);

    let val = Label::new(Some(&format!("{initial}%")));
    val.add_css_class("ctrl-val");

    head.append(&icon);
    head.append(&lbl);
    if let Some(btn) = extra_right {
        head.append(btn);
    }
    head.append(&val);

    let scale = Scale::with_range(Orientation::Horizontal, min, 100.0, 1.0);
    scale.set_draw_value(false);
    scale.set_value(f64::from(initial).max(min));

    wrap.append(&head);
    wrap.append(&scale);
    (wrap, scale, val)
}

fn build_ui(app: &Application) {
    if !app.windows().is_empty() {
        for win in app.windows() {
            win.close();
        }
        return;
    }
    load_css();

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

    let click = gtk4::GestureClick::new();
    let w_click = window.clone();
    click.connect_released(move |_, _, x, y| {
        if w_click
            .pick(x, y, gtk4::PickFlags::DEFAULT)
            .is_some_and(|t| t == *w_click.upcast_ref::<gtk4::Widget>())
        {
            w_click.close();
        }
    });
    window.add_controller(click);

    let key_ctrl = EventControllerKey::new();
    let win_esc = window.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            win_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctrl);

    // === Unified Centered HIG Sheet ===
    let sheet = GtkBox::new(Orientation::Vertical, 14);
    sheet.add_css_class("control-sheet");
    sheet.set_halign(Align::Center);
    sheet.set_valign(Align::Center);
    sheet.set_size_request(680, -1);

    // Header
    let header = GtkBox::new(Orientation::Horizontal, 8);
    let h_icon = Image::from_icon_name("emblem-system-symbolic");
    h_icon.set_pixel_size(18);
    let title = Label::new(Some("Control Center"));
    title.add_css_class("ctrl-sheet-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let close_btn = Button::with_label("×");
    close_btn.add_css_class("ctrl-close-btn");
    close_btn.set_tooltip_text(Some("Close (Esc)"));
    let win_close = window.clone();
    close_btn.connect_clicked(move |_| win_close.close());

    header.append(&h_icon);
    header.append(&title);
    header.append(&close_btn);
    sheet.append(&header);

    // Status feedback line (hidden until used)
    let status_lbl = Label::new(Some(""));
    status_lbl.set_xalign(0.0);
    status_lbl.add_css_class("status-msg");
    status_lbl.set_visible(false);

    // === 2-Column Body ===
    let cols = GtkBox::new(Orientation::Horizontal, 14);
    cols.set_homogeneous(true);

    // --- Left Column: Sliders + Power ---
    let left_col = GtkBox::new(Orientation::Vertical, 14);
    let runner = SystemRunner;

    let sliders_card = make_card(14);
    sliders_card.set_vexpand(true);
    let sl_title = Label::new(Some("SOUND & DISPLAY"));
    sl_title.add_css_class("ctrl-section-kicker");
    sl_title.set_xalign(0.0);
    sliders_card.append(&sl_title);

    // Volume
    let audio_state = audio::get_state(&runner).unwrap_or(audio::AudioState {
        volume_percent: 50,
        muted: false,
    });
    let mute_btn = Button::with_label(if audio_state.muted { "Unmute" } else { "Mute" });
    mute_btn.add_css_class("ctrl-pill-btn");
    if audio_state.muted {
        mute_btn.add_css_class("is-muted");
    }
    let (vol_wrap, vol_scale, vol_val) = slider_block(
        "audio-volume-high-symbolic",
        "Volume",
        audio_state.volume_percent,
        0.0,
        Some(&mute_btn),
    );
    let vol_tx = latest_sender(|v| {
        let _ = audio::set_volume(&SystemRunner, v);
    });
    vol_scale.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(0.0, 100.0) as u8;
        vol_val.set_text(&format!("{pct}%"));
        let _ = vol_tx.send(pct);
    });
    mute_btn.connect_clicked(move |btn| {
        let _ = audio::toggle_mute(&SystemRunner);
        if let Ok(st) = audio::get_state(&SystemRunner) {
            btn.set_label(if st.muted { "Unmute" } else { "Mute" });
            if st.muted {
                btn.add_css_class("is-muted");
            } else {
                btn.remove_css_class("is-muted");
            }
        }
    });
    sliders_card.append(&vol_wrap);

    // Display Brightness
    let br_pct = brightness::get_state(&runner).map(|b| b.percent).unwrap_or(50);
    let (br_wrap, br_scale, br_val) = slider_block(
        "display-brightness-symbolic",
        "Display",
        br_pct.max(1),
        1.0,
        None,
    );
    let br_tx = latest_sender(|v| {
        let _ = brightness::set_percent(&SystemRunner, v);
    });
    br_scale.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(1.0, 100.0) as u8;
        br_val.set_text(&format!("{pct}%"));
        let _ = br_tx.send(pct);
    });
    sliders_card.append(&br_wrap);

    // Keyboard Backlight (MacBook Air smc::kbd_backlight)
    if let Some(kbd_pct) = read_kbd_backlight() {
        let (kbd_wrap, kbd_scale, kbd_val) = slider_block(
            "keyboard-brightness-symbolic",
            "Keyboard",
            kbd_pct,
            0.0,
            None,
        );
        let kbd_tx = latest_sender(set_kbd_backlight);
        kbd_scale.connect_value_changed(move |s| {
            let pct = s.value().round().clamp(0.0, 100.0) as u8;
            kbd_val.set_text(&format!("{pct}%"));
            let _ = kbd_tx.send(pct);
        });
        sliders_card.append(&kbd_wrap);
    }

    // Power Card
    let pwr_card = make_card(10);
    let pwr_title = Label::new(Some("POWER"));
    pwr_title.add_css_class("ctrl-section-kicker");
    pwr_title.set_xalign(0.0);
    pwr_card.append(&pwr_title);

    let pwr_box = GtkBox::new(Orientation::Horizontal, 8);
    pwr_box.set_homogeneous(true);
    let suspend_btn = Button::with_label("Suspend");
    let reboot_btn = Button::with_label("Reboot");
    let poweroff_btn = Button::with_label("Power Off");
    for b in [&suspend_btn, &reboot_btn, &poweroff_btn] {
        b.add_css_class("power-btn");
    }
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
    attach_confirmed_power(&reboot_btn, "Reboot", PowerAction::Reboot, status_lbl.clone());
    attach_confirmed_power(
        &poweroff_btn,
        "Power Off",
        PowerAction::PowerOff,
        status_lbl.clone(),
    );

    pwr_box.append(&suspend_btn);
    pwr_box.append(&reboot_btn);
    pwr_box.append(&poweroff_btn);
    pwr_card.append(&pwr_box);

    left_col.append(&sliders_card);
    left_col.append(&pwr_card);

    // --- Right Column: Wi-Fi Card ---
    let wifi_card = make_card(10);
    let wifi_header = GtkBox::new(Orientation::Horizontal, 8);
    let w_icon = Image::from_icon_name("network-wireless-symbolic");
    w_icon.set_pixel_size(16);
    let wifi_lbl = Label::new(Some("Wi-Fi"));
    wifi_lbl.add_css_class("section-title");
    wifi_lbl.set_xalign(0.0);
    wifi_lbl.set_hexpand(true);

    let refresh_btn = Button::with_label("Scan");
    refresh_btn.add_css_class("ctrl-pill-btn");

    let wifi_switch = Switch::new();
    wifi_switch.set_valign(Align::Center);
    wifi_switch.set_active(wifi::is_enabled(&runner).unwrap_or(false));

    wifi_header.append(&w_icon);
    wifi_header.append(&wifi_lbl);
    wifi_header.append(&refresh_btn);
    wifi_header.append(&wifi_switch);
    wifi_card.append(&wifi_header);

    let pw_entry = Entry::builder()
        .placeholder_text("Wi-Fi password (if required)")
        .visibility(false)
        .build();
    pw_entry.add_css_class("launcher-entry");
    wifi_card.append(&pw_entry);

    let wifi_list = GtkBox::new(Orientation::Vertical, 6);
    let wifi_scroll = ScrolledWindow::builder()
        .min_content_height(260)
        .max_content_height(300)
        .child(&wifi_list)
        .build();
    wifi_card.append(&wifi_scroll);

    populate_wifi(&wifi_list, &pw_entry, &status_lbl);

    let wl_c = wifi_list.clone();
    let pw_c = pw_entry.clone();
    let st_c = status_lbl.clone();
    refresh_btn.connect_clicked(move |_| populate_wifi(&wl_c, &pw_c, &st_c));

    let wl_sw = wifi_list.clone();
    let pw_sw = pw_entry.clone();
    let st_sw = status_lbl.clone();
    wifi_switch.connect_state_set(move |sw, active| {
        let (sw, list, pw, st) = (sw.clone(), wl_sw.clone(), pw_sw.clone(), st_sw.clone());
        sw.set_sensitive(false);
        glib::spawn_future_local(async move {
            let res = gtk4::gio::spawn_blocking(move || {
                wifi::set_enabled(&SystemRunner, active).map_err(|e| e.to_string())
            })
            .await;
            sw.set_sensitive(true);
            match res {
                Ok(Ok(())) => populate_wifi(&list, &pw, &st),
                Ok(Err(e)) => set_status(&st, &e),
                Err(_) => set_status(&st, "Wi-Fi task failed"),
            }
        });
        glib::Propagation::Proceed
    });

    cols.append(&left_col);
    cols.append(&wifi_card);
    sheet.append(&cols);
    sheet.append(&status_lbl);

    window.set_child(Some(&sheet));
    window.present();
}

fn set_status(label: &Label, msg: &str) {
    label.set_text(msg);
    label.set_visible(!msg.is_empty());
}

fn attach_confirmed_power(btn: &Button, label: &'static str, action: PowerAction, status: Label) {
    let armed = Rc::new(Cell::new(false));
    btn.connect_clicked(move |b| {
        if !armed.get() {
            armed.set(true);
            b.set_label("Confirm?");
            set_status(&status, &format!("Click again within 5s to {label}"));
            let armed_t = Rc::clone(&armed);
            let btn_t = b.clone();
            let st_t = status.clone();
            glib::timeout_add_local_once(Duration::from_secs(5), move || {
                if armed_t.get() {
                    armed_t.set(false);
                    btn_t.set_label(label);
                    set_status(&st_t, "");
                }
            });
            return;
        }
        if let Err(e) = power::execute(&SystemRunner, action) {
            set_status(&status, &e.to_string());
            armed.set(false);
            b.set_label(label);
        }
    });
}

thread_local!(static SCAN_GEN: Cell<u32> = const { Cell::new(0) });

fn populate_wifi(list: &GtkBox, pw_entry: &Entry, status_lbl: &Label) {
    let (list, pw_entry, status_lbl) = (list.clone(), pw_entry.clone(), status_lbl.clone());
    let id = SCAN_GEN.with(|g| {
        let next = g.get() + 1;
        g.set(next);
        next
    });
    while let Some(c) = list.first_child() {
        list.remove(&c);
    }
    let scanning = Label::new(Some("Scanning networks…"));
    scanning.add_css_class("launcher-item-sub");
    list.append(&scanning);

    glib::spawn_future_local(async move {
        let res = gtk4::gio::spawn_blocking(|| {
            wifi::list_networks(&SystemRunner).map_err(|e| e.to_string())
        })
        .await;
        if SCAN_GEN.with(Cell::get) != id {
            return;
        }
        while let Some(c) = list.first_child() {
            list.remove(&c);
        }
        let nets = match res {
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return set_status(&status_lbl, &e),
            Err(_) => return set_status(&status_lbl, "Scan failed"),
        };
        if nets.is_empty() {
            let empty = Label::new(Some("No Wi-Fi networks found"));
            empty.add_css_class("launcher-item-sub");
            list.append(&empty);
        }
        for net in nets.into_iter().take(12) {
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

            let ssid = net.ssid;
            let (l, p, s) = (list.clone(), pw_entry.clone(), status_lbl.clone());
            btn.connect_clicked(move |_| {
                let (l, p, s, ssid) = (l.clone(), p.clone(), s.clone(), ssid.clone());
                let pw = Some(p.text().to_string()).filter(|t| !t.is_empty());
                l.set_sensitive(false);
                set_status(&s, &format!("Connecting to {ssid}…"));
                glib::spawn_future_local(async move {
                    let name = ssid.clone();
                    let res = gtk4::gio::spawn_blocking(move || {
                        wifi::connect(&SystemRunner, &name, pw.as_deref())
                            .map_err(|e| e.to_string())
                    })
                    .await;
                    l.set_sensitive(true);
                    match res {
                        Ok(Ok(())) => {
                            p.set_text("");
                            set_status(&s, &format!("Connected to {ssid}"));
                            populate_wifi(&l, &p, &s);
                        }
                        Ok(Err(e)) => set_status(&s, &e),
                        Err(_) => set_status(&s, "Connect task failed"),
                    }
                });
            });
            list.append(&btn);
        }
    });
}
