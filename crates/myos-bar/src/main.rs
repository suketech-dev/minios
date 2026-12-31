mod about_ui;
mod bt_popover;
mod power_menu;
mod quick_popovers;
mod status_pills;
mod status_poll;

use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CenterBox, Image,
    Label, Orientation, Popover, Separator,
};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use myos_core::{sway, SystemRunner};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");
pub(crate) const VERSION_LABEL: &str = concat!("v", env!("CARGO_PKG_VERSION"));

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("dev.minios.bar")
        .build();
    app.connect_activate(|app| {
        if !app.windows().is_empty() {
            return;
        }
        build_ui(app);
    });
    app.run()
}


fn bar_sep() -> Separator {
    let sep = Separator::new(Orientation::Vertical);
    sep.add_css_class("bar-sep");
    sep
}

fn build_ui(app: &Application) {
    myos_ui::load_css(FALLBACK_CSS);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Minos Bar")
        .default_height(34)
        .build();
    window.add_css_class("bar-window");

    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_keyboard_mode(gtk4_layer_shell::KeyboardMode::OnDemand);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_exclusive_zone(34);

    let root = CenterBox::new();
    root.add_css_class("bar-root");

    // === Left: miniOS System Menu + Focused App Name (macOS style) ===
    let left = GtkBox::new(Orientation::Horizontal, 6);
    left.set_valign(Align::Center);
    left.add_css_class("bar-island");
    left.add_css_class("bar-island-left");

    let sys_menu_btn = power_menu::build_system_menu_button();
    let app_lbl = Label::new(Some("Desktop"));
    app_lbl.add_css_class("bar-app-name");
    app_lbl.set_valign(Align::Center);

    left.append(&sys_menu_btn);
    left.append(&app_lbl);

    // === Center: Date & Clock (display-only) ===
    let clock_label = Label::new(Some("--:--"));
    clock_label.add_css_class("bar-clock");
    clock_label.add_css_class("bar-display-pill");
    clock_label.set_valign(Align::Center);

    let center = GtkBox::new(Orientation::Horizontal, 0);
    center.set_valign(Align::Center);
    center.add_css_class("bar-island");
    center.add_css_class("bar-island-center");
    center.append(&clock_label);

    // === Right: Input | Wi-Fi Popover · Sound Popover · Battery (display-only) ===

    let right = GtkBox::new(Orientation::Horizontal, 2);
    right.set_valign(Align::Center);
    right.add_css_class("bar-island");
    right.add_css_class("bar-island-right");


    let lang_cache: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let lang_lbl = Label::new(Some("EN"));
    lang_lbl.add_css_class("bar-lang-text");
    let lang_btn = Button::new();
    lang_btn.set_child(Some(&lang_lbl));
    lang_btn.set_tooltip_text(Some("Keyboard Layout (Click or ⌘Space)"));
    lang_btn.add_css_class("bar-lang-btn");
    let lang_lbl_click = lang_lbl.clone();
    let lang_cache_click = Rc::clone(&lang_cache);
    lang_btn.connect_clicked(move |_| {
        if std::env::var_os("SWAYSOCK").is_some() {
            let _ = sway::switch_keyboard_layout_next(&SystemRunner);
            status_poll::refresh_layout(&lang_lbl_click, &lang_cache_click);
        } else if let Ok(out) = Command::new("minios-layout").arg("toggle").output() {
            let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if code == "EN" || code == "TH" {
                lang_lbl_click.set_text(&code);
                *lang_cache_click.borrow_mut() = code;
            }
        }
    });

    let (wifi_btn, wifi_img) = quick_popovers::build_wifi_menu_button();
    let (bt_btn, bt_img) = bt_popover::build_bt_menu_button();
    let (vol_btn, vol_img) = quick_popovers::build_audio_menu_button();

    let bat_box = GtkBox::new(Orientation::Horizontal, 4);
    bat_box.set_valign(Align::Center);
    bat_box.add_css_class("bar-display-pill");
    bat_box.set_tooltip_text(Some("Battery"));
    let bat_img = Image::from_icon_name("battery-missing-symbolic");
    bat_img.set_pixel_size(16);
    let bat_lbl = Label::new(Some("--%"));
    bat_lbl.add_css_class("bar-bat-text");
    bat_box.append(&bat_img);
    bat_box.append(&bat_lbl);

    let vault_btn = status_pills::build_vault_pill();
    let (focus_btn, focus_lbl) = status_pills::build_focus_pill();

    right.append(&focus_btn);
    right.append(&vault_btn);
    right.append(&lang_btn);
    right.append(&bar_sep());
    right.append(&wifi_btn);
    right.append(&bt_btn);
    right.append(&vol_btn);
    right.append(&bat_box);

    root.set_start_widget(Some(&left));
    root.set_center_widget(Some(&center));
    root.set_end_widget(Some(&right));
    window.set_child(Some(&root));

    // True 1-click switching between Top Bar popovers on Wayland (no xdg_popup grab swallow)
    {
        let menu_btns = vec![
            sys_menu_btn.clone(),
            wifi_btn.clone(),
            bt_btn.clone(),
            vol_btn.clone(),
        ];
        // Native Wayland xdg_popup grab (autohide=true) + 1-click switch across Top Bar buttons
        let hovered_btn: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));
        let esc_dismiss: Rc<Cell<bool>> = Rc::new(Cell::new(false));
        for (i, btn) in menu_btns.iter().enumerate() {
            let mot = gtk4::EventControllerMotion::new();
            let h_in = hovered_btn.clone();
            mot.connect_enter(move |_, _, _| h_in.set(Some(i)));
            let h_out = hovered_btn.clone();
            mot.connect_leave(move |_| {
                if h_out.get() == Some(i) {
                    h_out.set(None);
                }
            });
            btn.add_controller(mot);

            if let Some(pop) = btn.popover() {
                pop.set_autohide(true);
                let align_right = i >= 1;
                pop.set_halign(if align_right { Align::End } else { Align::Start });
                let (b_init, w_init, p_init) = (btn.clone(), window.clone(), pop.clone());
                glib::idle_add_local_once(move || {
                    if let Some(bounds) = b_init.compute_bounds(&w_init) {
                        let dx = if align_right {
                            (w_init.width() as f32 - (bounds.x() + bounds.width())).round() as i32
                        } else {
                            (-bounds.x()).round() as i32
                        };
                        p_init.set_offset(dx, 8);
                    }
                });
                let others: Vec<Popover> = menu_btns
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .filter_map(|(_, b)| b.popover())
                    .collect();
                let esc_reset = esc_dismiss.clone();
                let (b_sh, w_sh) = (btn.clone(), window.clone());
                pop.connect_show(move |p_sh| {
                    esc_reset.set(false);
                    if let Some(bounds) = b_sh.compute_bounds(&w_sh) {
                        let dx = if align_right {
                            (w_sh.width() as f32 - (bounds.x() + bounds.width())).round() as i32
                        } else {
                            (-bounds.x()).round() as i32
                        };
                        p_sh.set_offset(dx, 8);
                    }
                    for o in &others {
                        if o.is_visible() {
                            o.popdown();
                        }
                    }
                });
                let h_close = hovered_btn.clone();
                let esc_c = esc_dismiss.clone();
                let all_btns = menu_btns.clone();
                pop.connect_closed(move |_| {
                    if esc_c.replace(false) {
                        return;
                    }
                    if let Some(target_idx) = h_close.get()
                        && target_idx != i {
                            let target = all_btns[target_idx].clone();
                            glib::timeout_add_local_once(Duration::from_millis(30), move || {
                                target.popup();
                            });
                        }
                });
            }
        }

        // Dismiss open popover on Escape
        let btns_esc = menu_btns;
        let esc_k = esc_dismiss.clone();
        let key_ctrl = gtk4::EventControllerKey::new();
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                esc_k.set(true);
                let mut closed = false;
                for b in &btns_esc {
                    if let Some(p) = b.popover()
                        && p.is_visible() {
                            p.popdown();
                            closed = true;
                        }
                }
                if closed { return glib::Propagation::Stop; }
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key_ctrl);
    }

    status_poll::refresh_clock(&clock_label);
    status_poll::refresh_layout(&lang_lbl, &lang_cache);
    let stats_busy = Rc::new(Cell::new(false));
    status_poll::refresh_system_stats_async(
        &vol_btn, &vol_img, &bat_box, &bat_img, &bat_lbl, &stats_busy,
    );
    let wifi_busy = Rc::new(Cell::new(false));
    status_poll::refresh_wifi_async(&wifi_btn, &wifi_img, &wifi_busy);
    let bt_busy = Rc::new(Cell::new(false));
    bt_popover::refresh_bt_icon_async(&bt_btn, &bt_img, &bt_busy);

    status_pills::refresh_focus_timer(&focus_btn, &focus_lbl);
    let f_btn_t = focus_btn.clone();
    let f_lbl_t = focus_lbl.clone();
    glib::timeout_add_local(Duration::from_secs(1), move || {
        status_pills::refresh_focus_timer(&f_btn_t, &f_lbl_t);
        glib::ControlFlow::Continue
    });
    let vault_busy = Rc::new(Cell::new(false));
    status_pills::refresh_vault_async(&vault_btn, &vault_busy);
    let clock_clone = clock_label.clone();
    let vault_clone = vault_btn.clone();
    let vault_busy_t = Rc::clone(&vault_busy);
    glib::timeout_add_local(Duration::from_secs(5), move || {
        status_poll::refresh_clock(&clock_clone);
        status_pills::refresh_vault_async(&vault_clone, &vault_busy_t);
        glib::ControlFlow::Continue
    });

    let app_busy = Rc::new(Cell::new(false));
    status_poll::refresh_focused_app_async(&app_lbl, &app_busy);
    let app_clone = app_lbl.clone();
    let app_busy_t = Rc::clone(&app_busy);
    glib::timeout_add_local(Duration::from_millis(800), move || {
        status_poll::refresh_focused_app_async(&app_clone, &app_busy_t);
        glib::ControlFlow::Continue
    });

    let stats_busy_t = Rc::clone(&stats_busy);
    glib::timeout_add_local(Duration::from_secs(3), move || {
        status_poll::refresh_system_stats_async(
            &vol_btn, &vol_img, &bat_box, &bat_img, &bat_lbl, &stats_busy_t,
        );
        glib::ControlFlow::Continue
    });

    let wifi_busy_t = Rc::clone(&wifi_busy);
    glib::timeout_add_local(Duration::from_secs(15), move || {
        status_poll::refresh_wifi_async(&wifi_btn, &wifi_img, &wifi_busy_t);
        glib::ControlFlow::Continue
    });

    let sub_cell: Rc<RefCell<Option<gio::Subprocess>>> = Rc::new(RefCell::new(None));
    let sub_kill = Rc::clone(&sub_cell);
    window.connect_destroy(move |_| {
        if let Some(sub) = sub_kill.borrow_mut().take() {
            sub.force_exit();
        }
    });

    if std::env::var_os("SWAYSOCK").is_some() {
    let lang_sub = lang_lbl.clone();
    let lang_cache_sub = Rc::clone(&lang_cache);
    glib::spawn_future_local(async move {
        let args = ["swaymsg", "-r", "-m", "-t", "subscribe", r#"["input"]"#].map(OsStr::new);
        let Ok(sub) = gio::Subprocess::newv(&args, gio::SubprocessFlags::STDOUT_PIPE) else {
            return;
        };
        *sub_cell.borrow_mut() = Some(sub.clone());
        let Some(out) = sub.stdout_pipe() else {
            return;
        };
        let input = gio::DataInputStream::new(&out);
        while let Ok(Some(_)) = input.read_line_utf8_future(glib::Priority::DEFAULT).await {
            status_poll::refresh_layout(&lang_sub, &lang_cache_sub);
        }
    });
    } else if let Some(home) = std::env::var_os("HOME") {
        let dir = std::path::PathBuf::from(home).join(".config/labwc");
        if let Ok(mon) = gio::File::for_path(&dir).monitor_directory(
            gio::FileMonitorFlags::NONE,
            gio::Cancellable::NONE,
        ) {
            let lang_mon = lang_lbl.clone();
            let lang_cache_mon = Rc::clone(&lang_cache);
            mon.connect_changed(move |_, file, other, _| {
                let is_env = |f: &gio::File| {
                    f.basename().is_some_and(|b| b.as_os_str() == "environment")
                };
                if is_env(file) || other.is_some_and(is_env) {
                    status_poll::refresh_layout(&lang_mon, &lang_cache_mon);
                }
            });
            thread_local! {
                static LAYOUT_MONITOR: RefCell<Option<gio::FileMonitor>> = const { RefCell::new(None) };
            }
            LAYOUT_MONITOR.with(|slot| *slot.borrow_mut() = Some(mon));
        }
    }

    window.present();
}

#[cfg(test)]
mod tests {
    use super::about_ui::format_uptime;

    #[test]
    fn formats_uptime() {
        assert_eq!(format_uptime(90_060), "1d 1h 1m");
        assert_eq!(format_uptime(3_660), "1h 1m");
        assert_eq!(format_uptime(125), "2m");
    }
}
