use gtk4::gio;
use gtk4::glib;
use gtk4::pango::EllipsizeMode;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Image, Label, Orientation, Revealer, RevealerTransitionType,
};
use myos_core::media::{MediaAction, MediaInfo, control, query_active, truncate_chars};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone)]
pub struct MediaUi {
    pub revealer: Revealer,
    pub card: GtkBox,
    pill_icon: Image,
    pill_lbl: Label,
    title_lbl: Label,
    artist_lbl: Label,
    play_btn: Button,
    active_bus: Rc<RefCell<Option<String>>>,
    has_media: Rc<Cell<bool>>,
}

impl MediaUi {
    pub fn apply(&self, info: Option<MediaInfo>, hud_active: bool) {
        if let Some(m) = info {
            *self.active_bus.borrow_mut() = Some(m.bus);
            self.has_media.set(true);
            let icon = if m.playing { "audio-x-generic-symbolic" } else { "media-playback-pause-symbolic" };
            self.pill_icon.set_icon_name(Some(icon));
            self.pill_lbl.set_text(&truncate_chars(&m.title, 22));
            self.title_lbl.set_text(&m.title);
            self.artist_lbl.set_text(&m.artist);
            self.artist_lbl.set_visible(!m.artist.is_empty());
            self.play_btn.set_icon_name(if m.playing {
                "media-playback-pause-symbolic"
            } else {
                "media-playback-start-symbolic"
            });
            self.card.set_visible(true);
            self.revealer.set_reveal_child(!hud_active);
        } else {
            *self.active_bus.borrow_mut() = None;
            self.has_media.set(false);
            self.card.set_visible(false);
            self.revealer.set_reveal_child(false);
        }
    }

    pub fn set_hud_override(&self, hud_active: bool) {
        self.revealer.set_reveal_child(!hud_active && self.has_media.get());
    }
}

fn spawn_action(bus_ref: &Rc<RefCell<Option<String>>>, action: MediaAction) {
    if let Some(bus) = bus_ref.borrow().clone() {
        gio::spawn_blocking(move || control(&bus, action));
    }
}

pub fn build_media_ui() -> MediaUi {
    let pill_box = GtkBox::new(Orientation::Horizontal, 5);
    pill_box.add_css_class("island-media-pill");
    pill_box.set_valign(Align::Center);
    let sep = GtkBox::new(Orientation::Vertical, 0);
    sep.add_css_class("island-sep");
    sep.set_size_request(1, 12);
    sep.set_valign(Align::Center);
    let pill_icon = Image::from_icon_name("audio-x-generic-symbolic");
    pill_icon.set_pixel_size(12);
    pill_icon.add_css_class("island-media-icon");
    let pill_lbl = Label::new(None);
    pill_lbl.add_css_class("island-media-lbl");
    pill_lbl.set_valign(Align::Center);
    pill_box.append(&sep);
    pill_box.append(&pill_icon);
    pill_box.append(&pill_lbl);

    let revealer = Revealer::new();
    revealer.set_transition_type(RevealerTransitionType::SlideRight);
    revealer.set_transition_duration(180);
    revealer.set_reveal_child(false);
    revealer.set_child(Some(&pill_box));

    let card = GtkBox::new(Orientation::Horizontal, 10);
    card.add_css_class("island-media-card");
    card.set_visible(false);

    let meta = GtkBox::new(Orientation::Vertical, 2);
    meta.set_hexpand(true);
    meta.set_valign(Align::Center);
    let title_lbl = Label::new(None);
    title_lbl.add_css_class("island-media-title");
    title_lbl.set_xalign(0.0);
    title_lbl.set_ellipsize(EllipsizeMode::End);
    title_lbl.set_max_width_chars(20);
    let artist_lbl = Label::new(None);
    artist_lbl.add_css_class("island-media-artist");
    artist_lbl.set_xalign(0.0);
    artist_lbl.set_ellipsize(EllipsizeMode::End);
    artist_lbl.set_max_width_chars(20);
    meta.append(&title_lbl);
    meta.append(&artist_lbl);

    let ctrls = GtkBox::new(Orientation::Horizontal, 4);
    ctrls.set_valign(Align::Center);
    let prev_btn = Button::from_icon_name("media-skip-backward-symbolic");
    prev_btn.add_css_class("island-media-btn");
    let play_btn = Button::from_icon_name("media-playback-start-symbolic");
    play_btn.add_css_class("island-media-btn");
    play_btn.add_css_class("island-media-play");
    let next_btn = Button::from_icon_name("media-skip-forward-symbolic");
    next_btn.add_css_class("island-media-btn");
    ctrls.append(&prev_btn);
    ctrls.append(&play_btn);
    ctrls.append(&next_btn);
    card.append(&meta);
    card.append(&ctrls);

    let active_bus: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let (b1, b2, b3) = (Rc::clone(&active_bus), Rc::clone(&active_bus), Rc::clone(&active_bus));
    prev_btn.connect_clicked(move |_| spawn_action(&b1, MediaAction::Previous));
    play_btn.connect_clicked(move |_| spawn_action(&b2, MediaAction::PlayPause));
    next_btn.connect_clicked(move |_| spawn_action(&b3, MediaAction::Next));

    MediaUi {
        revealer, card, pill_icon, pill_lbl, title_lbl, artist_lbl, play_btn,
        active_bus, has_media: Rc::new(Cell::new(false)),
    }
}

pub fn start_media_watcher(ui: MediaUi, hud_active: Rc<Cell<bool>>) {
    let busy = Rc::new(Cell::new(false));
    glib::timeout_add_local(Duration::from_secs(2), move || {
        if busy.get() { return glib::ControlFlow::Continue; }
        busy.set(true);
        let (ui_c, hud_c, busy_c) = (ui.clone(), Rc::clone(&hud_active), Rc::clone(&busy));
        glib::MainContext::default().spawn_local(async move {
            let res = gio::spawn_blocking(query_active).await.ok().flatten();
            ui_c.apply(res, hud_c.get());
            busy_c.set(false);
        });
        glib::ControlFlow::Continue
    });
}
