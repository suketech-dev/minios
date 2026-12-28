use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Entry, EventControllerKey,
    Label, Orientation, Scale, ScrolledWindow, Switch,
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
            while let Ok(n) = rx.try_recv() { v = n; }
            if last != Some(v) {
                apply(v);
                last = Some(v);
            }
        }
    });
    tx
}

fn card(root: &GtkBox) -> GtkBox {
    let c = GtkBox::new(Orientation::Vertical, 8);
    c.add_css_class("card");
    root.append(&c);
    c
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

fn build_ui(app: &Application) {
    load_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MiniOS Control Center")
        .default_width(340)
        .build();
    window.add_css_class("panel-window");

    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(e, true);
    }
    window.set_exclusive_zone(-1);
    window.add_css_class("dim");
    let click = gtk4::GestureClick::new();
    let w = window.clone();
    click.connect_released(move |_, _, x, y| {
        if w.pick(x, y, gtk4::PickFlags::DEFAULT).is_some_and(|t| t == *w.upcast_ref::<gtk4::Widget>()) {
            w.close();
        }
    });
    window.add_controller(click);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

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

    let root = GtkBox::new(Orientation::Vertical, 12);
    root.add_css_class("panel-root");

    // Header
    let header = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Control Center"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let close_btn = Button::with_label("Close");
    close_btn.add_css_class("bar-pill");
    let win_close = window.clone();
    close_btn.connect_clicked(move |_| win_close.close());
    header.append(&title);
    header.append(&close_btn);
    root.append(&header);

    // Status feedback line
    let status_lbl = Label::new(Some(""));
    status_lbl.set_xalign(0.0);
    status_lbl.add_css_class("status-msg");

    let sound_card = card(&root);
    // Audio section
    let runner = SystemRunner;
    let audio_state = audio::get_state(&runner).unwrap_or(audio::AudioState {
        volume_percent: 50,
        muted: false,
    });
    let audio_row = GtkBox::new(Orientation::Horizontal, 8);
    let audio_lbl = Label::new(Some(&format!("Volume ({}%)", audio_state.volume_percent)));
    audio_lbl.set_xalign(0.0);
    audio_lbl.set_hexpand(true);
    let mute_btn = Button::with_label(if audio_state.muted { "Unmute" } else { "Mute" });
    mute_btn.add_css_class("bar-pill");
    audio_row.append(&audio_lbl);
    audio_row.append(&mute_btn);

    let vol_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
    vol_scale.set_draw_value(false);
    vol_scale.set_value(f64::from(audio_state.volume_percent));
    let audio_lbl_c = audio_lbl.clone();
    let vol_tx = latest_sender(|v| { let _ = audio::set_volume(&SystemRunner, v); });
    vol_scale.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(0.0, 100.0) as u8;
        audio_lbl_c.set_text(&format!("Volume ({pct}%)"));
        let _ = vol_tx.send(pct);
    });
    mute_btn.connect_clicked(move |btn| {
        let _ = audio::toggle_mute(&SystemRunner);
        if let Ok(st) = audio::get_state(&SystemRunner) {
            btn.set_label(if st.muted { "Unmute" } else { "Mute" });
        }
    });
    audio_row.prepend(&gtk4::Image::from_icon_name("audio-volume-high-symbolic"));
    sound_card.append(&audio_row);
    sound_card.append(&vol_scale);

    // Brightness section (1..=100 floor)
    let br_pct = brightness::get_state(&runner).map(|b| b.percent).unwrap_or(50);
    let br_lbl = Label::new(Some(&format!("Brightness ({br_pct}%)")));
    br_lbl.set_xalign(0.0);
    let br_scale = Scale::with_range(Orientation::Horizontal, 1.0, 100.0, 1.0);
    br_scale.set_draw_value(false);
    br_scale.set_value(f64::from(br_pct.max(1)));
    let br_lbl_c = br_lbl.clone();
    let br_tx = latest_sender(|v| { let _ = brightness::set_percent(&SystemRunner, v); });
    br_scale.connect_value_changed(move |s| {
        let pct = s.value().round().clamp(1.0, 100.0) as u8;
        br_lbl_c.set_text(&format!("Brightness ({pct}%)"));
        let _ = br_tx.send(pct);
    });
    let br_row = GtkBox::new(Orientation::Horizontal, 8);
    br_row.append(&gtk4::Image::from_icon_name("display-brightness-symbolic"));
    br_row.append(&br_lbl);
    sound_card.append(&br_row);
    sound_card.append(&br_scale);
    let wifi_card = card(&root);

    // Wi-Fi section
    let wifi_header = GtkBox::new(Orientation::Horizontal, 8);
    let wifi_lbl = Label::new(Some("Wi-Fi"));
    wifi_lbl.add_css_class("section-title");
    wifi_lbl.set_xalign(0.0);
    wifi_lbl.set_hexpand(true);

    let wifi_switch = Switch::new();
    wifi_switch.set_active(wifi::is_enabled(&runner).unwrap_or(false));
    let refresh_btn = Button::with_label("Scan");
    refresh_btn.add_css_class("bar-pill");
    wifi_header.append(&wifi_lbl);
    wifi_header.append(&refresh_btn);
    wifi_header.append(&wifi_switch);
    wifi_header.prepend(&gtk4::Image::from_icon_name("network-wireless-symbolic"));
    wifi_card.append(&wifi_header);

    let pw_entry = Entry::builder()
        .placeholder_text("Wi-Fi password (if required)")
        .visibility(false)
        .build();
    pw_entry.add_css_class("launcher-entry");
    wifi_card.append(&pw_entry);

    let wifi_list = GtkBox::new(Orientation::Vertical, 4);
    let wifi_scroll = ScrolledWindow::builder()
        .min_content_height(130)
        .max_content_height(180)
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
            }).await;
            sw.set_sensitive(true);
            match res {
                Ok(Ok(())) => populate_wifi(&list, &pw, &st),
                Ok(Err(e)) => st.set_text(&e),
                Err(_) => st.set_text("Wi-Fi task failed"),
            }
        });
        glib::Propagation::Proceed
    });

    // Power section (2-click safety guard on Reboot / Power Off)
    let pwr_box = GtkBox::new(Orientation::Horizontal, 6);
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
            st_sus.set_text(&e.to_string());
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
    root.append(&pwr_box);
    root.append(&status_lbl);

    root.set_halign(gtk4::Align::Center);
    root.set_valign(gtk4::Align::Center);
    root.set_size_request(340, -1);
    let cols = GtkBox::new(Orientation::Horizontal, 16);
    cols.set_homogeneous(true);
    let left = GtkBox::new(Orientation::Vertical, 16);
    root.remove(&sound_card);
    root.remove(&wifi_card);
    root.remove(&pwr_box);
    sound_card.set_vexpand(true);
    sound_card.set_spacing(16);
    left.append(&sound_card);
    left.append(&pwr_box);
    cols.append(&left);
    cols.append(&wifi_card);
    root.insert_child_after(&cols, Some(&header));
    wifi_scroll.set_max_content_height(340);
    wifi_scroll.set_min_content_height(300);
    root.set_size_request(760, -1);
    window.set_child(Some(&root));
    window.present();
}

fn attach_confirmed_power(btn: &Button, label: &'static str, action: PowerAction, status: Label) {
    let armed = Rc::new(Cell::new(false));
    btn.connect_clicked(move |b| {
        if !armed.get() {
            armed.set(true);
            b.set_label("Confirm?");
            status.set_text(&format!("Click again to {label}"));
            return;
        }
        if let Err(e) = power::execute(&SystemRunner, action) {
            status.set_text(&e.to_string());
            armed.set(false);
            b.set_label(label);
        }
    });
}

thread_local!(static SCAN_GEN: Cell<u32> = Cell::new(0));

fn populate_wifi(list: &GtkBox, pw_entry: &Entry, status_lbl: &Label) {
    let (list, pw_entry, status_lbl) = (list.clone(), pw_entry.clone(), status_lbl.clone());
    let id = SCAN_GEN.with(|g| { g.set(g.get() + 1); g.get() });
    while let Some(c) = list.first_child() { list.remove(&c); }
    list.append(&Label::new(Some("Scanning…")));

    glib::spawn_future_local(async move {
        let res = gtk4::gio::spawn_blocking(|| {
            wifi::list_networks(&SystemRunner).map_err(|e| e.to_string())
        }).await;
        if SCAN_GEN.with(Cell::get) != id { return; }
        while let Some(c) = list.first_child() { list.remove(&c); }
        let nets = match res {
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return status_lbl.set_text(&e),
            Err(_) => return status_lbl.set_text("Scan failed"),
        };
        if nets.is_empty() {
            list.append(&Label::new(Some("No Wi-Fi networks found")));
        }
        for net in nets.into_iter().take(12) {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            let level = match net.signal { 75.. => "excellent", 50.. => "good", 25.. => "ok", _ => "weak" };
            row.append(&gtk4::Image::from_icon_name(&format!("network-wireless-signal-{level}-symbolic")));
            let name = Label::new(Some(&net.ssid));
            name.set_xalign(0.0);
            name.set_hexpand(true);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row.append(&name);
            if !net.security.is_empty() {
                row.append(&gtk4::Image::from_icon_name("changes-prevent-symbolic"));
            }
            if net.active {
                row.append(&gtk4::Image::from_icon_name("object-select-symbolic"));
            }
            let btn = Button::new();
            btn.set_child(Some(&row));
            btn.add_css_class("launcher-item");
            if net.active { btn.add_css_class("ws-active"); }

            let ssid = net.ssid;
            let (l, p, s) = (list.clone(), pw_entry.clone(), status_lbl.clone());
            btn.connect_clicked(move |_| {
                let (l, p, s, ssid) = (l.clone(), p.clone(), s.clone(), ssid.clone());
                let pw = Some(p.text().to_string()).filter(|t| !t.is_empty());
                l.set_sensitive(false);
                s.set_text(&format!("Connecting to {ssid}…"));
                glib::spawn_future_local(async move {
                    let name = ssid.clone();
                    let res = gtk4::gio::spawn_blocking(move || {
                        wifi::connect(&SystemRunner, &name, pw.as_deref()).map_err(|e| e.to_string())
                    }).await;
                    l.set_sensitive(true);
                    match res {
                        Ok(Ok(())) => {
                            p.set_text("");
                            s.set_text(&format!("Connected to {ssid}"));
                            populate_wifi(&l, &p, &s);
                        }
                        Ok(Err(e)) => s.set_text(&e),
                        Err(_) => s.set_text("Connect task failed"),
                    }
                });
            });
            list.append(&btn);
        }
    });
}
