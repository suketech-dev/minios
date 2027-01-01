mod pages_core;
mod pages_net_power;
mod pages_input_privacy;
mod style;

use gtk4::gdk;
use gtk4::gio::ApplicationFlags;
use gtk4::glib::Propagation;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    Label, Orientation, PolicyType, ScrolledWindow, Stack, StackTransitionType, WindowHandle,
};

const NAV_ITEMS: &[(&str, &str)] = &[
    ("display", "Display"),
    ("sound", "Sound"),
    ("network", "Network & Bluetooth"),
    ("power", "Power & Lock"),
    ("input", "Input & Touchpad"),
    ("privacy", "Privacy & AI"),
    ("about", "System & About"),
];

pub fn parse_initial_page(args: &[String]) -> &'static str {
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--page"
            && let Some(val) = iter.next()
        {
            for &(id, _) in NAV_ITEMS {
                if id.eq_ignore_ascii_case(val) {
                    return id;
                }
            }
        }
    }
    "display"
}

fn load_css() {
    let provider = CssProvider::new();
    provider.load_from_string(style::SETTINGS_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}

fn build_ui(app: &Application, initial_page: &'static str) {
    load_css();
    let win = ApplicationWindow::builder()
        .application(app)
        .title("Minos Settings")
        .default_width(780)
        .default_height(540)
        .decorated(false)
        .build();
    win.add_css_class("settings-window");

    let shell = GtkBox::new(Orientation::Vertical, 0);
    shell.add_css_class("settings-shell");

    let header = GtkBox::new(Orientation::Horizontal, 8);
    header.add_css_class("settings-header");
    let title = Label::new(Some("Minos Settings"));
    title.add_css_class("settings-title");
    title.set_hexpand(true);
    title.set_halign(Align::Start);
    let close_btn = Button::with_label("✕");
    close_btn.add_css_class("settings-close-btn");
    let win_close = win.clone();
    close_btn.connect_clicked(move |_| win_close.close());
    header.append(&title);
    header.append(&close_btn);
    let handle = WindowHandle::new();
    handle.set_child(Some(&header));
    shell.append(&handle);

    let body = GtkBox::new(Orientation::Horizontal, 0);
    body.set_vexpand(true);
    let sidebar = GtkBox::new(Orientation::Vertical, 4);
    sidebar.add_css_class("settings-sidebar");
    sidebar.set_width_request(196);

    let stack = Stack::new();
    stack.set_transition_type(StackTransitionType::Crossfade);
    stack.set_transition_duration(120);
    stack.add_named(&pages_core::build_display_page(), Some("display"));
    stack.add_named(&pages_core::build_sound_page(), Some("sound"));
    stack.add_named(&pages_net_power::build_network_page(), Some("network"));
    stack.add_named(&pages_net_power::build_power_page(), Some("power"));
    stack.add_named(&pages_input_privacy::build_input_page(), Some("input"));
    stack.add_named(&pages_input_privacy::build_privacy_page(), Some("privacy"));
    stack.add_named(&pages_core::build_about_page(), Some("about"));
    stack.set_visible_child_name(initial_page);

    let mut nav_btns: Vec<(&'static str, Button)> = Vec::new();
    for &(id, label) in NAV_ITEMS {
        let btn = Button::with_label(label);
        btn.add_css_class("settings-nav-btn");
        if id == initial_page { btn.add_css_class("active"); }
        if let Some(child) = btn.child().and_downcast::<Label>() {
            child.set_halign(Align::Start);
        }
        sidebar.append(&btn);
        nav_btns.push((id, btn));
    }
    for (id, btn) in &nav_btns {
        let target = *id;
        let stack_c = stack.clone();
        let all: Vec<Button> = nav_btns.iter().map(|(_, b)| b.clone()).collect();
        btn.connect_clicked(move |clicked| {
            for other in &all { other.remove_css_class("active"); }
            clicked.add_css_class("active");
            stack_c.set_visible_child_name(target);
        });
    }

    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .build();
    let content = GtkBox::new(Orientation::Vertical, 0);
    content.add_css_class("settings-content");
    content.append(&stack);
    scroll.set_child(Some(&content));

    body.append(&sidebar);
    body.append(&scroll);
    shell.append(&body);
    win.set_child(Some(&shell));

    let keys = EventControllerKey::new();
    let win_esc = win.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            win_esc.close();
            Propagation::Stop
        } else {
            Propagation::Proceed
        }
    });
    win.add_controller(keys);
    win.present();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let initial_page = parse_initial_page(&args);
    let app = Application::builder()
        .application_id("dev.minos.settings")
        .flags(ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| build_ui(app, initial_page));
    app.run_with_args(&["myos-settings"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_page_flag() {
        let args = vec!["myos-settings".into(), "--page".into(), "sound".into()];
        assert_eq!(parse_initial_page(&args), "sound");
        let fallback = vec!["myos-settings".into(), "--page".into(), "unknown".into()];
        assert_eq!(parse_initial_page(&fallback), "display");
    }
}
