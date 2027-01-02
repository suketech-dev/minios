mod dbus;

use dbus::{INTROSPECTION_XML, Notice, dnd_flag_path, is_dnd_suppressed, parse_notify_params};
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Box as GBox, CssProvider, GestureClick, Image, Label, Orientation, gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

const CSS: &str = r#"
window.notify-layer { background: transparent; }
.toast-card {
  background-color: rgba(16, 18, 26, 0.94);
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 16px;
  padding: 14px 18px;
  color: #f5f5f7;
  min-width: 300px;
}
.toast-card.urgent { border-color: rgba(220, 38, 38, 0.85); }
.toast-app { font-size: 10px; font-weight: 600; color: #8b93ab; letter-spacing: 0.4px; }
.toast-title { font-size: 13px; font-weight: 600; color: #f5f5f7; }
.toast-body { font-size: 12px; color: #c8cedf; }
"#;

struct State {
    win: ApplicationWindow,
    stack: GBox,
    cards: HashMap<u32, GBox>,
    order: Vec<u32>,
    next_id: Cell<u32>,
}

impl State {
    fn dismiss(&mut self, id: u32) {
        if let Some(card) = self.cards.remove(&id) {
            self.stack.remove(&card);
        }
        self.order.retain(|&x| x != id);
        if self.cards.is_empty() {
            self.win.set_visible(false);
        }
    }

    fn show(state_rc: &Rc<RefCell<Self>>, n: Notice) {
        {
            let mut st = state_rc.borrow_mut();
            if n.replaces_id > 0 {
                st.dismiss(n.replaces_id);
            }
            while st.order.len() >= 3 {
                let oldest = st.order[0];
                st.dismiss(oldest);
            }
            let card = GBox::new(Orientation::Horizontal, 12);
            card.add_css_class("toast-card");
            if n.urgency >= 2 {
                card.add_css_class("urgent");
            }
            let icon_name = if n.app_icon.is_empty() { "dialog-information-symbolic" } else { &n.app_icon };
            let img = Image::from_icon_name(icon_name);
            img.set_pixel_size(28);
            img.set_valign(gtk4::Align::Start);
            card.append(&img);

            let col = GBox::new(Orientation::Vertical, 3);
            col.set_hexpand(true);
            if !n.app_name.is_empty() {
                let app = Label::new(Some(&n.app_name.to_uppercase()));
                app.add_css_class("toast-app");
                app.set_xalign(0.0);
                col.append(&app);
            }
            let title = Label::new(Some(&n.summary));
            title.add_css_class("toast-title");
            title.set_xalign(0.0);
            title.set_wrap(true);
            title.set_max_width_chars(34);
            col.append(&title);
            if !n.body.is_empty() {
                let body = Label::new(Some(&n.body));
                body.add_css_class("toast-body");
                body.set_xalign(0.0);
                body.set_wrap(true);
                body.set_max_width_chars(34);
                col.append(&body);
            }
            card.append(&col);

            let click = GestureClick::new();
            let st_click = Rc::clone(state_rc);
            let id = n.id;
            click.connect_released(move |_, _, _, _| st_click.borrow_mut().dismiss(id));
            card.add_controller(click);

            st.stack.prepend(&card);
            st.cards.insert(id, card);
            st.order.push(id);
            st.win.set_visible(true);
            st.win.present();
        }
        if n.timeout_ms > 0 {
            let st_t = Rc::clone(state_rc);
            let id = n.id;
            glib::timeout_add_local_once(Duration::from_millis(u64::from(n.timeout_ms)), move || {
                st_t.borrow_mut().dismiss(id);
            });
        }
    }
}

fn main() -> glib::ExitCode {
    let app = Application::builder().application_id("dev.suketech.minos.notify").build();
    app.connect_activate(|app| {
        if let Some(display) = gdk::Display::default() {
            let provider = CssProvider::new();
            provider.load_from_string(CSS);
            gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let win = ApplicationWindow::builder().application(app).decorated(false).resizable(false).build();
        win.add_css_class("notify-layer");
        win.init_layer_shell();
        win.set_layer(Layer::Overlay);
        win.set_anchor(Edge::Top, true);
        win.set_anchor(Edge::Right, true);
        win.set_margin(Edge::Top, 44);
        win.set_margin(Edge::Right, 16);
        win.set_keyboard_mode(KeyboardMode::None);
        win.set_namespace(Some("myos-notify"));

        let stack = GBox::new(Orientation::Vertical, 10);
        win.set_child(Some(&stack));
        win.set_visible(false);

        let state = Rc::new(RefCell::new(State {
            win,
            stack,
            cards: HashMap::new(),
            order: Vec::new(),
            next_id: Cell::new(1),
        }));
        let _hold = app.hold();
        let st_bus = Rc::clone(&state);
        let _ = gio::bus_own_name(
            gio::BusType::Session,
            "org.freedesktop.Notifications",
            gio::BusNameOwnerFlags::REPLACE | gio::BusNameOwnerFlags::ALLOW_REPLACEMENT,
            move |conn, _| {
                let Ok(node) = gio::DBusNodeInfo::for_xml(INTROSPECTION_XML) else { return };
                let Some(iface) = node.lookup_interface("org.freedesktop.Notifications") else { return };
                let st_call = Rc::clone(&st_bus);
                let _ = conn.register_object("/org/freedesktop/Notifications", &iface)
                    .method_call(move |_, _, _, _, method, params, inv| match method {
                        "GetCapabilities" => inv.return_value(Some(&(&["body", "icon-static"][..],).to_variant())),
                        "GetServerInformation" => inv.return_value(Some(&("myos-notify", "Minos", "1.5.1", "1.2").to_variant())),
                        "CloseNotification" => {
                            let id = params.child_value(0).get::<u32>().unwrap_or(0);
                            st_call.borrow_mut().dismiss(id);
                            inv.return_value(None);
                        }
                        "Notify" => {
                            let next = {
                                let st = st_call.borrow();
                                let n = st.next_id.get();
                                st.next_id.set(n.wrapping_add(1).max(1));
                                n
                            };
                            let notice = parse_notify_params(&params, next);
                            let id = notice.id;
                            if !is_dnd_suppressed(dnd_flag_path().exists(), notice.urgency) {
                                State::show(&st_call, notice);
                            }
                            inv.return_value(Some(&(id,).to_variant()));
                        }
                        _ => inv.return_value(None),
                    })
                    .build();
            },
            |_, _| {},
            |_, _| {},
        );
        std::mem::forget(_hold);
    });
    app.run()
}
