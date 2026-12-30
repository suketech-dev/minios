mod about_ui;
mod bt_popover;
mod quick_popovers;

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
    Label, MenuButton, Orientation, Popover, Separator,
};
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use myos_core::power::{self, PowerAction};
use myos_core::{audio, battery, sway, wifi, SystemRunner};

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


fn spawn_reaped(program: &str, args: &[&str], cairo: bool) {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if cairo {
        cmd.env("GSK_RENDERER", "cairo");
    }
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn confirm_power_action(title: &str, body: &str, action_lbl: &str, action: PowerAction) {
    let win = gtk4::Window::builder()
        .title(title)
        .default_width(320)
        .resizable(false)
        .build();
    win.add_css_class("bar-power-popover");
    let bx = GtkBox::new(Orientation::Vertical, 12);
    bx.set_margin_top(18);
    bx.set_margin_bottom(16);
    bx.set_margin_start(18);
    bx.set_margin_end(18);
    let h = Label::new(Some(title));
    h.add_css_class("bar-pop-title");
    h.set_xalign(0.0);
    let b = Label::new(Some(body));
    b.add_css_class("bar-pop-status");
    b.set_xalign(0.0);
    b.set_wrap(true);
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.set_halign(Align::End);
    let cancel = Button::with_label("Cancel");
    cancel.add_css_class("bar-pop-pill");
    let ok = Button::with_label(action_lbl);
    ok.add_css_class("bar-power-tile");
    ok.add_css_class("danger");
    let w1 = win.clone();
    cancel.connect_clicked(move |_| w1.close());
    let w2 = win.clone();
    ok.connect_clicked(move |_| {
        w2.close();
        let _ = power::execute(&SystemRunner, action);
    });
    row.append(&cancel);
    row.append(&ok);
    bx.append(&h);
    bx.append(&b);
    bx.append(&row);
    win.set_child(Some(&bx));
    win.present();
}

fn power_menu_item(icon_name: &str, label: &str, extra_class: Option<&str>) -> Button {
    let btn = Button::new();
    btn.add_css_class("bar-power-item");
    if let Some(cls) = extra_class {
        btn.add_css_class(cls);
    }
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.set_valign(Align::Center);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(16);
    let lbl = Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    row.append(&img);
    row.append(&lbl);
    btn.set_child(Some(&row));
    btn
}

fn power_grid_tile(icon_name: &str, label: &str, extra_class: Option<&str>) -> Button {
    let btn = Button::new();
    btn.add_css_class("bar-power-tile");
    if let Some(cls) = extra_class {
        btn.add_css_class(cls);
    }
    btn.set_hexpand(true);
    let col = GtkBox::new(Orientation::Vertical, 4);
    col.set_halign(Align::Center);
    col.set_valign(Align::Center);
    let img = Image::from_icon_name(icon_name);
    img.set_pixel_size(16);
    let lbl = Label::new(Some(label));
    lbl.add_css_class("bar-power-tile-label");
    col.append(&img);
    col.append(&lbl);
    btn.set_child(Some(&col));
    btn
}

fn build_system_menu_button() -> MenuButton {
    let popover = Popover::new();
    popover.add_css_class("bar-power-popover");
    popover.set_has_arrow(false);
    popover.set_offset(0, 8);

    let menu = GtkBox::new(Orientation::Vertical, 6);
    menu.add_css_class("bar-power-menu");
    menu.set_size_request(236, -1);

    // Zen Identity Header
    let hdr_row = GtkBox::new(Orientation::Horizontal, 10);
    hdr_row.add_css_class("bar-menu-header-row");
    hdr_row.set_valign(Align::Center);

    let hdr_badge = CenterBox::new();
    hdr_badge.add_css_class("bar-menu-badge");
    hdr_badge.set_size_request(30, 30);
    hdr_badge.set_halign(Align::Center);
    hdr_badge.set_valign(Align::Center);
    let hdr_logo = Image::from_icon_name("minios-logo-symbolic");
    hdr_logo.set_pixel_size(14);
    hdr_logo.set_halign(Align::Center);
    hdr_logo.set_valign(Align::Center);
    hdr_badge.set_center_widget(Some(&hdr_logo));

    let hdr_title = Label::new(Some("MiniOS"));
    hdr_title.add_css_class("bar-menu-title");
    hdr_title.set_xalign(0.0);
    hdr_title.set_hexpand(true);

    let hdr_ver = Label::new(Some(VERSION_LABEL));
    hdr_ver.add_css_class("bar-menu-ver");

    hdr_row.append(&hdr_badge);
    hdr_row.append(&hdr_title);
    hdr_row.append(&hdr_ver);

    // Primary Navigation Group
    let nav_box = GtkBox::new(Orientation::Vertical, 2);
    nav_box.add_css_class("bar-menu-group");

    let about_btn = power_menu_item("minios-logo-symbolic", "About MiniOS", None);
    let ctrl_btn = power_menu_item("changes-prevent-symbolic", "Encrypted Vault", None);
    let home_btn = power_menu_item("go-home-symbolic", "Show Desktop", None);

    nav_box.append(&about_btn);
    nav_box.append(&ctrl_btn);
    nav_box.append(&home_btn);

    // 2x2 Power Quick-Grid
    let grid = gtk4::Grid::new();
    grid.add_css_class("bar-power-grid");
    grid.set_row_spacing(6);
    grid.set_column_spacing(6);
    grid.set_column_homogeneous(true);

    let lock_btn = power_grid_tile("system-lock-screen-symbolic", "Lock", None);
    let sleep_btn = power_grid_tile("sleep-symbolic", "Sleep", None);
    let reboot_btn = power_grid_tile("view-refresh-symbolic", "Reboot", None);
    let shutdown_btn = power_grid_tile("system-shutdown-symbolic", "Shut Down", Some("danger"));

    grid.attach(&lock_btn, 0, 0, 1, 1);
    grid.attach(&sleep_btn, 1, 0, 1, 1);
    grid.attach(&reboot_btn, 0, 1, 1, 1);
    grid.attach(&shutdown_btn, 1, 1, 1, 1);

    let pa = popover.clone();
    about_btn.connect_clicked(move |_| {
        pa.popdown();
        glib::timeout_add_local_once(Duration::from_millis(40), about_ui::show_about_dialog);
    });
    let p0 = popover.clone();
    ctrl_btn.connect_clicked(move |_| {
        p0.popdown();
        if myos_core::proc::cmd_out("minios-vault", &["status"]).trim() == "UNLOCKED" {
            spawn_reaped("minios-vault", &["lock"], false);
        } else {
            spawn_reaped("foot", &["-e", "minios-vault", "open"], false);
        }
    });
    let ph = popover.clone();
    home_btn.connect_clicked(move |_| {
        ph.popdown();
        if std::env::var_os("SWAYSOCK").is_some() {
            spawn_reaped("swaymsg", &["workspace", "number", "0"], false);
        } else {
            spawn_reaped("wlrctl", &["toplevel", "minimize"], false);
        }
    });
    let pl = popover.clone();
    lock_btn.connect_clicked(move |_| {
        pl.popdown();
        spawn_reaped("minios-lock", &[], false);
    });
    let p1 = popover.clone();
    sleep_btn.connect_clicked(move |_| {
        p1.popdown();
        let _ = std::process::Command::new("minios-lock").arg("--daemonize").status();
        let _ = power::execute(&SystemRunner, PowerAction::Suspend);
    });
    let p2 = popover.clone();
    reboot_btn.connect_clicked(move |_| {
        p2.popdown();
        confirm_power_action("Restart MiniOS?", "Unsaved work will be lost.", "Restart", PowerAction::Reboot);
    });
    let p3 = popover.clone();
    shutdown_btn.connect_clicked(move |_| {
        p3.popdown();
        confirm_power_action("Shut Down MiniOS?", "Unsaved work will be lost.", "Shut Down", PowerAction::PowerOff);
    });

    menu.append(&hdr_row);
    menu.append(&nav_box);
    menu.append(&grid);
    popover.set_child(Some(&menu));

    let btn = MenuButton::new();
    let logo_img = Image::from_icon_name("minios-logo-symbolic");
    logo_img.set_pixel_size(18);
    logo_img.add_css_class("bar-logo-img");
    btn.set_property("child", logo_img);
    btn.set_tooltip_text(Some("MiniOS Menu"));
    btn.add_css_class("bar-brand-btn");
    btn.add_css_class("bar-sys-menu-btn");
    btn.set_popover(Some(&popover));
    btn
}

fn friendly_app_name(app_id: &str, title: &str) -> String {
    let id = app_id.trim().to_ascii_lowercase();
    let tl = title.trim().to_ascii_lowercase();
    match id.as_str() {
        "firefox-esr" | "firefox" | "org.mozilla.firefox" => "Firefox".to_string(),
        "pcmanfm" | "dev.minios.files" | "myos-files" => "Files".to_string(),
        "minios-monitor" => "System Monitor".to_string(),
        "foot" => {
            if tl.contains("top") || tl.contains("btop") || tl.contains("htop") {
                "Monitor".to_string()
            } else {
                "Terminal".to_string()
            }
        }
        "myos-control" | "dev.minios.control" => "System Settings".to_string(),
        "xdg-desktop-portal-gtk" => "File Picker".to_string(),
        "myos-home" | "" => "Desktop".to_string(),
        _ => {
            let base = app_id.rsplit('.').next().unwrap_or(app_id).trim();
            let mut chars = base.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => "Desktop".to_string(),
            }
        }
    }
}

fn focused_app_name() -> String {
    let Ok(out) = std::process::Command::new("wlrctl")
        .args(["toplevel", "list"])
        .output()
    else {
        return "Desktop".to_string();
    };
    if !out.status.success() {
        return "Desktop".to_string();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut seen: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some((raw_id, raw_title)) = line.split_once(':') else {
            continue;
        };
        let app_id = raw_id.trim();
        if app_id.is_empty() || seen.iter().any(|s| s == app_id) {
            continue;
        }
        seen.push(app_id.to_string());
        let ok = std::process::Command::new("wlrctl")
            .args(["toplevel", "find", &format!("app_id:{app_id}"), "state:focused"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return friendly_app_name(app_id, raw_title);
        }
    }
    "Desktop".to_string()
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
        .title("MiniOS Bar")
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

    let sys_menu_btn = build_system_menu_button();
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
            refresh_layout(&lang_lbl_click, &lang_cache_click);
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

    let vault_img = Image::from_icon_name("lock-symbolic");
    vault_img.set_pixel_size(14);
    let vault_btn = Button::new();
    vault_btn.set_child(Some(&vault_img));
    vault_btn.add_css_class("bar-vault-btn");
    vault_btn.set_tooltip_text(Some("Vault Unlocked — Click to Lock"));
    vault_btn.set_visible(false);
    let vb_click = vault_btn.clone();
    vault_btn.connect_clicked(move |_| {
        vb_click.set_visible(false);
        spawn_reaped(
            "sh",
            &["-c", "minios-vault lock && notify-send -a MiniOS -t 2200 Vault Locked"],
            false,
        );
    });

    let focus_box = GtkBox::new(Orientation::Horizontal, 4);
    focus_box.set_valign(Align::Center);
    let focus_img = Image::from_icon_name("weather-clear-night-symbolic");
    focus_img.set_pixel_size(13);
    let focus_lbl = Label::new(Some("00:00"));
    focus_lbl.add_css_class("bar-focus-text");
    focus_box.append(&focus_img);
    focus_box.append(&focus_lbl);
    let focus_btn = Button::new();
    focus_btn.set_child(Some(&focus_box));
    focus_btn.add_css_class("bar-focus-btn");
    focus_btn.set_tooltip_text(Some("Focus Timer — Click to Stop"));
    focus_btn.set_visible(false);
    let fb_click = focus_btn.clone();
    focus_btn.connect_clicked(move |_| {
        let _ = std::fs::remove_file(focus_timer_path());
        fb_click.set_visible(false);
        spawn_reaped(
            "sh",
            &["-c", "makoctl mode -r do-not-disturb && notify-send -a MiniOS -t 2200 'Focus Timer' 'Stopped'"],
            false,
        );
    });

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
                    if let Some(target_idx) = h_close.get() {
                        if target_idx != i {
                            let target = all_btns[target_idx].clone();
                            glib::timeout_add_local_once(Duration::from_millis(30), move || {
                                target.popup();
                            });
                        }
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
                    if let Some(p) = b.popover() {
                        if p.is_visible() {
                            p.popdown();
                            closed = true;
                        }
                    }
                }
                if closed { return glib::Propagation::Stop; }
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key_ctrl);
    }

    refresh_clock(&clock_label);
    refresh_layout(&lang_lbl, &lang_cache);
    let stats_busy = Rc::new(Cell::new(false));
    refresh_system_stats_async(
        &vol_btn, &vol_img, &bat_box, &bat_img, &bat_lbl, &stats_busy,
    );
    let wifi_busy = Rc::new(Cell::new(false));
    refresh_wifi_async(&wifi_btn, &wifi_img, &wifi_busy);
    let bt_busy = Rc::new(Cell::new(false));
    bt_popover::refresh_bt_icon_async(&bt_btn, &bt_img, &bt_busy);

    refresh_focus_timer(&focus_btn, &focus_lbl);
    let f_btn_t = focus_btn.clone();
    let f_lbl_t = focus_lbl.clone();
    glib::timeout_add_local(Duration::from_secs(1), move || {
        refresh_focus_timer(&f_btn_t, &f_lbl_t);
        glib::ControlFlow::Continue
    });
    let vault_busy = Rc::new(Cell::new(false));
    refresh_vault_async(&vault_btn, &vault_busy);
    let clock_clone = clock_label.clone();
    let vault_clone = vault_btn.clone();
    let vault_busy_t = Rc::clone(&vault_busy);
    glib::timeout_add_local(Duration::from_secs(5), move || {
        refresh_clock(&clock_clone);
        refresh_vault_async(&vault_clone, &vault_busy_t);
        glib::ControlFlow::Continue
    });

    let app_busy = Rc::new(Cell::new(false));
    refresh_focused_app_async(&app_lbl, &app_busy);
    let app_clone = app_lbl.clone();
    let app_busy_t = Rc::clone(&app_busy);
    glib::timeout_add_local(Duration::from_millis(800), move || {
        refresh_focused_app_async(&app_clone, &app_busy_t);
        glib::ControlFlow::Continue
    });

    let stats_busy_t = Rc::clone(&stats_busy);
    glib::timeout_add_local(Duration::from_secs(3), move || {
        refresh_system_stats_async(
            &vol_btn, &vol_img, &bat_box, &bat_img, &bat_lbl, &stats_busy_t,
        );
        glib::ControlFlow::Continue
    });

    let wifi_busy_t = Rc::clone(&wifi_busy);
    glib::timeout_add_local(Duration::from_secs(15), move || {
        refresh_wifi_async(&wifi_btn, &wifi_img, &wifi_busy_t);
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
            refresh_layout(&lang_sub, &lang_cache_sub);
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
                    refresh_layout(&lang_mon, &lang_cache_mon);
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

fn refresh_clock(label: &Label) {
    if let Ok(now) = glib::DateTime::now_local() {
        if let Ok(text) = now.format("%a %d %b  ·  %H:%M") {
            label.set_text(&text);
        }
    }
}

fn refresh_focused_app_async(app_lbl: &Label, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let lbl = app_lbl.clone();
    let flag = Rc::clone(busy);
    glib::spawn_future_local(async move {
        if let Ok(name) = gio::spawn_blocking(focused_app_name).await {
            if lbl.text().as_str() != name { lbl.set_text(&name); }
        }
        flag.set(false);
    });
}

fn refresh_layout(label: &Label, cache: &RefCell<String>) {
    if std::env::var_os("SWAYSOCK").is_none() {
        if let Ok(out) = Command::new("minios-layout").arg("get").output() {
            let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if (code == "EN" || code == "TH") && *cache.borrow() != code {
                label.set_text(&code);
                *cache.borrow_mut() = code;
            }
        }
        return;
    }
    if let Ok(code) = sway::get_keyboard_layout(&SystemRunner) {
        if *cache.borrow() != code {
            label.set_text(&code);
            *cache.borrow_mut() = code;
        }
    }
}

fn query_wifi_state() -> (&'static str, String) {
    let runner = SystemRunner;
    match wifi::is_enabled(&runner) {
        Ok(false) => ("network-wireless-offline-symbolic", "Wi-Fi: Off".to_string()),
        Ok(true) => match wifi::list_networks(&runner)
            .ok()
            .and_then(|nets| nets.into_iter().find(|n| n.active))
        {
            Some(n) => {
                let icon = match n.signal {
                    75..=100 => "network-wireless-signal-excellent-symbolic",
                    50..=74 => "network-wireless-signal-good-symbolic",
                    25..=49 => "network-wireless-signal-ok-symbolic",
                    _ => "network-wireless-signal-weak-symbolic",
                };
                (icon, format!("Wi-Fi: {} ({}%)", n.ssid, n.signal))
            }
            None => (
                "network-wireless-signal-none-symbolic",
                "Wi-Fi: Disconnected".to_string(),
            ),
        },
        Err(_) => (
            "network-wireless-offline-symbolic",
            "Wi-Fi: Unavailable".to_string(),
        ),
    }
}

fn focus_timer_path() -> std::path::PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    std::path::PathBuf::from(dir).join("minios-focus-until")
}

fn refresh_focus_timer(btn: &Button, lbl: &Label) {
    let path = focus_timer_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        btn.set_visible(false);
        return;
    };
    let Ok(until) = raw.trim().parse::<u64>() else {
        btn.set_visible(false);
        return;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if until > now {
        let rem = until - now;
        let text = if rem >= 3600 {
            format!("{}:{:02}:{:02}", rem / 3600, (rem % 3600) / 60, rem % 60)
        } else {
            format!("{:02}:{:02}", rem / 60, rem % 60)
        };
        lbl.set_text(&text);
        btn.set_visible(true);
    } else {
        let _ = std::fs::remove_file(&path);
        btn.set_visible(false);
        spawn_reaped(
            "sh",
            &["-c", "makoctl mode -r do-not-disturb && notify-send -a MiniOS -t 4000 'Focus Complete' 'Time is up'"],
            false,
        );
    }
}

fn refresh_vault_async(vault_btn: &Button, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) {
        return;
    }
    let btn = vault_btn.clone();
    let flag = Rc::clone(busy);
    glib::spawn_future_local(async move {
        if let Ok(unlocked) = gio::spawn_blocking(|| {
            myos_core::proc::cmd_out("minios-vault", &["status"]).trim() == "UNLOCKED"
        })
        .await
        {
            btn.set_visible(unlocked);
        }
        flag.set(false);
    });
}

fn refresh_wifi_async(wifi_btn: &MenuButton, wifi_img: &Image, busy: &Rc<Cell<bool>>) {
    if busy.replace(true) { return; }
    let btn = wifi_btn.clone();
    let img = wifi_img.clone();
    let flag = Rc::clone(busy);
    glib::spawn_future_local(async move {
        if let Ok((icon, tip)) = gio::spawn_blocking(query_wifi_state).await {
            img.set_icon_name(Some(icon));
            if !btn.popover().is_some_and(|p| p.is_visible()) {
                btn.set_tooltip_text(Some(&tip));
            }
        }
        flag.set(false);
    });
}

fn battery_icon_name(capacity: u8, charging: bool) -> &'static str {
    let rounded = ((capacity.min(100) + 5) / 10) * 10;
    match (rounded, charging) {
        (100, true) => "battery-level-100-charged-symbolic",
        (100, false) => "battery-level-100-symbolic",
        (90, true) => "battery-level-90-charging-symbolic",
        (90, false) => "battery-level-90-symbolic",
        (80, true) => "battery-level-80-charging-symbolic",
        (80, false) => "battery-level-80-symbolic",
        (70, true) => "battery-level-70-charging-symbolic",
        (70, false) => "battery-level-70-symbolic",
        (60, true) => "battery-level-60-charging-symbolic",
        (60, false) => "battery-level-60-symbolic",
        (50, true) => "battery-level-50-charging-symbolic",
        (50, false) => "battery-level-50-symbolic",
        (40, true) => "battery-level-40-charging-symbolic",
        (40, false) => "battery-level-40-symbolic",
        (30, true) => "battery-level-30-charging-symbolic",
        (30, false) => "battery-level-30-symbolic",
        (20, true) => "battery-level-20-charging-symbolic",
        (20, false) => "battery-level-20-symbolic",
        (10, true) => "battery-level-10-charging-symbolic",
        (10, false) => "battery-level-10-symbolic",
        (_, true) => "battery-level-0-charging-symbolic",
        (_, false) => "battery-level-0-symbolic",
    }
}

struct SystemStatsSnapshot {
    vol_icon: &'static str,
    vol_tip: String,
    bat_icon: &'static str,
    bat_text: String,
    bat_tip: String,
}

fn query_system_stats() -> SystemStatsSnapshot {
    let (vol_icon, vol_tip) = match audio::get_state(&SystemRunner) {
        Ok(s) if s.muted => (
            quick_popovers::volume_icon_name(s.volume_percent, true),
            "Volume: Muted".to_string(),
        ),
        Ok(s) => (
            quick_popovers::volume_icon_name(s.volume_percent, false),
            format!("Volume: {}%", s.volume_percent),
        ),
        Err(_) => ("audio-volume-muted-symbolic", "Volume: --".to_string()),
    };

    let (bat_icon, bat_text, bat_tip) = match battery::read_default() {
        Ok(b) => {
            let charging = matches!(
                b.status,
                battery::BatteryStatus::Charging | battery::BatteryStatus::Full
            );
            let state = match b.status {
                battery::BatteryStatus::Charging => "Charging",
                battery::BatteryStatus::Full => "Full",
                battery::BatteryStatus::NotCharging => "Plugged in",
                _ => "Discharging",
            };
            (
                battery_icon_name(b.capacity, charging),
                format!("{}%", b.capacity),
                format!("Battery: {}% ({state})", b.capacity),
            )
        }
        Err(_) => (
            "ac-adapter-symbolic",
            "AC".to_string(),
            "Power: AC".to_string(),
        ),
    };

    SystemStatsSnapshot {
        vol_icon,
        vol_tip,
        bat_icon,
        bat_text,
        bat_tip,
    }
}

#[allow(clippy::too_many_arguments)]
fn refresh_system_stats_async(
    vol_btn: &MenuButton,
    vol_img: &Image,
    bat_box: &GtkBox,
    bat_img: &Image,
    bat_lbl: &Label,
    busy: &Rc<Cell<bool>>,
) {
    if busy.replace(true) {
        return;
    }
    let (vb, vi, bb, bi, bl, flag) = (
        vol_btn.clone(),
        vol_img.clone(),
        bat_box.clone(),
        bat_img.clone(),
        bat_lbl.clone(),
        Rc::clone(busy),
    );
    glib::spawn_future_local(async move {
        if let Ok(snap) = gio::spawn_blocking(query_system_stats).await {
            vi.set_icon_name(Some(snap.vol_icon));
            if !vb.popover().is_some_and(|p| p.is_visible()) {
                vb.set_tooltip_text(Some(&snap.vol_tip));
            }
            bi.set_icon_name(Some(snap.bat_icon));
            if bl.text().as_str() != snap.bat_text {
                bl.set_text(&snap.bat_text);
            }
            bb.set_tooltip_text(Some(&snap.bat_tip));
        }
        flag.set(false);
    });
}


#[cfg(test)]
mod tests {
    use super::about_ui::format_uptime;
    use super::friendly_app_name;

    #[test]
    fn formats_uptime() {
        assert_eq!(format_uptime(90_060), "1d 1h 1m");
        assert_eq!(format_uptime(3_660), "1h 1m");
        assert_eq!(format_uptime(125), "2m");
    }

    #[test]
    fn maps_known_app_ids() {
        assert_eq!(friendly_app_name("minios-monitor", "top"), "System Monitor");
        assert_eq!(friendly_app_name("pcmanfm", "popsuke"), "Files");
        assert_eq!(friendly_app_name("foot", "~"), "Terminal");
        assert_eq!(friendly_app_name("firefox-esr", "New Tab"), "Firefox");
        assert_eq!(friendly_app_name("", ""), "Desktop");
    }
}
