mod blur;
mod display_ui;
mod modal_ui;
mod pages;
mod pages_extra;
mod personalize_ui;
mod settings_ui;
mod system;
mod widgets;

use std::path::PathBuf;
use std::cell::RefCell;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Image, Label, Orientation,
    PolicyType, ScrolledWindow, SearchEntry, Stack, StackTransitionType,
};

const FALLBACK_CSS: &str = include_str!("../../../config/theme/style.css");

type PageSwitcher = Rc<RefCell<Option<Rc<dyn Fn(&str)>>>>;

fn parse_page_arg(args: &[String]) -> Option<String> {
    args.iter().skip_while(|a| *a != "--page").nth(1).cloned()
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--blur-wallpaper" {
        return match blur::generate_blurred_wallpaper(&args[2], &args[3]) {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(e) => { eprintln!("blur-wallpaper error: {e}"); glib::ExitCode::FAILURE }
        };
    }
    let app = Application::builder()
        .application_id("dev.minios.control")
        .flags(gtk4::gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    let switcher: PageSwitcher = Rc::new(RefCell::new(None));
    let sw_cmd = Rc::clone(&switcher);
    app.connect_command_line(move |app, cmd| {
        let cli: Vec<String> = cmd.arguments().into_iter().filter_map(|a| a.into_string().ok()).collect();
        let req = parse_page_arg(&cli);
        let existing = sw_cmd.borrow().clone();
        if let Some(sw) = existing {
            sw(req.as_deref().unwrap_or(""));
        } else {
            build_ui(app, req, Rc::clone(&sw_cmd));
        }
        glib::ExitCode::SUCCESS.into()
    });
    app.run()
}

fn nav_row(icon: &str, tone: &str, label: &str) -> Button {
    let btn = Button::new();
    btn.add_css_class("sys-nav-btn");
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.set_valign(Align::Center);
    let badge = GtkBox::new(Orientation::Horizontal, 0);
    badge.add_css_class("sys-nav-badge");
    badge.add_css_class(tone);
    badge.set_halign(Align::Center);
    badge.set_valign(Align::Center);
    let img = Image::from_icon_name(icon);
    img.set_pixel_size(14);
    img.set_size_request(24, 24);
    img.set_halign(Align::Center);
    img.set_valign(Align::Center);
    badge.append(&img);
    let lbl = Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    row.append(&badge);
    row.append(&lbl);
    btn.set_child(Some(&row));
    btn
}

fn build_ui(app: &Application, req_page: Option<String>, switcher_slot: PageSwitcher) {
    if let Some(win) = app.windows().into_iter().next() {
        win.present();
        return;
    }
    myos_ui::load_css(FALLBACK_CSS);

    if std::env::var("MINIOS_MODAL_ONLY").is_ok() {
        modal_ui::run_power_modal(app);
        return;
    }

    let is_light = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| std::fs::read_to_string(h.join(".config/myos/theme")).ok())
        .map(|s| s.trim() == "light")
        .unwrap_or(false);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("System Settings")
        .default_width(980)
        .default_height(620)
        .build();
    window.add_css_class("sys-settings-window");

    let status_lbl = Label::new(None);
    status_lbl.add_css_class("ctrl-status-toast");
    status_lbl.set_xalign(0.0);
    status_lbl.set_visible(false);

    // === Left Sidebar ===
    let sidebar = GtkBox::new(Orientation::Vertical, 10);
    sidebar.add_css_class("sys-sidebar");
    sidebar.set_size_request(240, -1);
    sidebar.set_hexpand_set(true);
    sidebar.set_hexpand(false);

    let chip = GtkBox::new(Orientation::Horizontal, 10);
    chip.add_css_class("sys-user-chip");
    let av_path = format!("{}/.config/myos/icons/minios-avatar.svg", std::env::var("HOME").unwrap_or_default());
    let av = Image::from_file(&av_path);
    av.set_pixel_size(34);
    let um = GtkBox::new(Orientation::Vertical, 1);
    let uname = Label::new(Some(&std::env::var("USER").unwrap_or_else(|_| "user".into())));
    uname.add_css_class("sys-user-name");
    uname.set_xalign(0.0);
    let usub = Label::new(Some("MiniOS"));
    usub.add_css_class("sys-user-sub");
    usub.set_xalign(0.0);
    um.append(&uname);
    um.append(&usub);
    chip.append(&av);
    chip.append(&um);
    sidebar.append(&chip);

    let search = SearchEntry::new();
    search.set_placeholder_text(Some("Search settings…"));
    search.add_css_class("sys-search");
    sidebar.append(&search);

    let nav_list = GtkBox::new(Orientation::Vertical, 4);
    nav_list.set_vexpand(true);
    sidebar.append(&nav_list);

    // === Right Detail Stack ===
    let stack = Stack::new();
    stack.set_transition_type(StackTransitionType::Crossfade);
    stack.set_transition_duration(140);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    let items: [(&str, &str, &str, &str, &str, GtkBox); 8] = [
        ("appearance", "minios-settings-appearance-symbolic", "tone-indigo", "Appearance", "appearance theme dark light wallpaper photo profile", pages::build_appearance_page(&window, &status_lbl, &av, is_light)),
        ("display", "minios-settings-display-symbolic", "tone-sky", "Display", "display brightness scale hidpi monitor screen resolution", pages::build_display_page(&status_lbl)),
        ("network", "minios-settings-network-symbolic", "tone-blue", "Network & Bluetooth", "network wifi wireless bluetooth pair scan ip hotspot", pages_extra::build_network_page(&status_lbl)),
        ("sound", "minios-settings-sound-symbolic", "tone-rose", "Sound", "sound audio volume output speakers headphones microphone mute", pages_extra::build_sound_page(&status_lbl)),
        ("power", "minios-settings-power-symbolic", "tone-amber", "Power & Lock", "power lock suspend sleep timeout battery memory storage uptime monitor", pages::build_power_page(&status_lbl)),
        ("devices", "minios-settings-devices-symbolic", "tone-teal", "Devices & Input", "devices input trackpad touchpad scroll tap bluetooth microphone keyboard backlight layout shortcuts cmd", pages::build_devices_page(&status_lbl)),
        ("privacy", "minios-settings-privacy-symbolic", "tone-green", "Privacy & Security", "privacy security firewall ufw ssh audit vault encrypted gocryptfs", pages::build_privacy_page(&status_lbl)),
        ("system", "minios-settings-system-symbolic", "tone-slate", "System", "system about hardware battery health cycles updates version", pages_extra::build_system_page(&status_lbl)),
    ];

    let mut nav_entries: Vec<(String, String, Button)> = Vec::new();
    for (id, icon, tone, title, kw, page) in items {
        let sc = ScrolledWindow::new();
        sc.set_policy(PolicyType::Never, PolicyType::Automatic);
        sc.set_hexpand(true);
        sc.set_vexpand(true);
        page.set_size_request(680, -1);
        page.set_halign(Align::Center);
        sc.set_child(Some(&page));
        stack.add_named(&sc, Some(id));

        let btn = nav_row(icon, tone, title);
        nav_list.append(&btn);
        nav_entries.push((id.to_string(), kw.to_string(), btn));
    }

    let initial = req_page
        .or_else(|| std::env::var("MINIOS_CONTROL_TAB").ok())
        .unwrap_or_else(|| "appearance".to_string());
    let init_id = if nav_entries.iter().any(|(id, _, _)| id == &initial) { initial } else { "appearance".to_string() };
    stack.set_visible_child_name(&init_id);
    for (id, _, b) in &nav_entries {
        if id == &init_id { b.add_css_class("active"); }
    }

    let nav_rc = Rc::new(nav_entries);
    {
        let (st_c, all_c, win_c, se_c) = (stack.clone(), Rc::clone(&nav_rc), window.clone(), search.clone());
        *switcher_slot.borrow_mut() = Some(Rc::new(move |target: &str| {
            if !target.is_empty() && all_c.iter().any(|(id, _, _)| id == target) {
                se_c.set_text("");
                st_c.set_visible_child_name(target);
                for (oid, _, ob) in all_c.iter() {
                    ob.set_visible(true);
                    if oid == target { ob.add_css_class("active"); } else { ob.remove_css_class("active"); }
                }
            }
            win_c.present();
        }));
    }
    for (id, _, btn) in nav_rc.iter() {
        let (st_c, all_c, id_c) = (stack.clone(), Rc::clone(&nav_rc), id.clone());
        btn.connect_clicked(move |_| {
            st_c.set_visible_child_name(&id_c);
            for (oid, _, ob) in all_c.iter() {
                if oid == &id_c { ob.add_css_class("active"); } else { ob.remove_css_class("active"); }
            }
        });
    }

    {
        let (all_c, st_c) = (Rc::clone(&nav_rc), stack.clone());
        search.connect_search_changed(move |se| {
            let q = se.text().trim().to_ascii_lowercase();
            let mut first_match: Option<String> = None;
            for (id, kw, btn) in all_c.iter() {
                let vis = q.is_empty() || kw.contains(&q);
                btn.set_visible(vis);
                if vis && first_match.is_none() { first_match = Some(id.clone()); }
            }
            if !q.is_empty() {
                if let Some(m) = first_match {
                    st_c.set_visible_child_name(&m);
                    for (oid, _, ob) in all_c.iter() {
                        if oid == &m { ob.add_css_class("active"); } else { ob.remove_css_class("active"); }
                    }
                }
            }
        });
    }

    let detail = GtkBox::new(Orientation::Vertical, 8);
    detail.add_css_class("sys-detail");
    detail.add_css_class("control-sheet");
    detail.set_hexpand(true);
    detail.set_vexpand(true);
    detail.append(&stack);
    detail.append(&status_lbl);

    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("sys-root");
    root.append(&sidebar);
    root.append(&detail);
    window.set_child(Some(&root));

    let key = gtk4::EventControllerKey::new();
    let (wk, sk) = (window.clone(), search);
    key.connect_key_pressed(move |_, k, _, mods| {
        if k == gtk4::gdk::Key::Escape && !sk.text().is_empty() {
            sk.set_text("");
            return glib::Propagation::Stop;
        }
        if k == gtk4::gdk::Key::Escape
            || (mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK) && k == gtk4::gdk::Key::w)
        {
            wk.close();
            return glib::Propagation::Stop;
        }
        if mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK) && k == gtk4::gdk::Key::f {
            sk.grab_focus();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key);
    window.present();
}

#[cfg(test)]
mod tests {
    use super::parse_page_arg;
    #[test]
    fn parses_page_cli_flag() {
        let a = vec!["myos-control".into(), "--page".into(), "sound".into()];
        assert_eq!(parse_page_arg(&a).as_deref(), Some("sound"));
        assert_eq!(parse_page_arg(&["myos-control".into()]), None);
    }
}
