use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Calendar, Image, Label, MenuButton, Orientation, Popover,
    ProgressBar, Revealer, RevealerTransitionType,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandTone { Accent, Success, Danger }

impl IslandTone {
    fn css_class(self) -> &'static str {
        match self {
            Self::Accent => "island-tone-accent",
            Self::Success => "island-tone-success",
            Self::Danger => "island-tone-danger",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IslandEvent {
    Volume { pct: u8, muted: bool },
    Brightness(u8),
    KbdBacklight(u8),
    Battery { pct: u8, charging: bool },
    Pulse { icon: String, text: String, tone: IslandTone },
}

pub fn parse_event_line(raw: &str) -> Option<IslandEvent> {
    let mut parts = raw.trim().splitn(4, ':');
    match parts.next()? {
        "vol" => Some(IslandEvent::Volume {
            pct: parts.next()?.parse::<u8>().ok()?.min(100),
            muted: false,
        }),
        "mute" => {
            let muted = parts.next()? == "1";
            let pct = parts.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(100);
            Some(IslandEvent::Volume { pct, muted })
        }
        "bri" => Some(IslandEvent::Brightness(parts.next()?.parse::<u8>().ok()?.min(100))),
        "kbd" => Some(IslandEvent::KbdBacklight(parts.next()?.parse::<u8>().ok()?.min(100))),
        "bat" => Some(IslandEvent::Battery {
            pct: parts.next()?.parse::<u8>().ok()?.min(100),
            charging: parts.next()? == "1",
        }),
        "pulse" => {
            let icon = parts.next()?.to_string();
            let tone = match parts.next()? {
                "success" => IslandTone::Success,
                "danger" => IslandTone::Danger,
                _ => IslandTone::Accent,
            };
            let text = parts.next()?.to_string();
            Some(IslandEvent::Pulse { icon, text, tone })
        }
        _ => None,
    }
}

#[derive(Clone)]
pub struct IslandHandle {
    hud_win: ApplicationWindow,
    hud_pill: GtkBox,
    revealer: Revealer,
    icon: Image,
    bar: ProgressBar,
    val: Label,
    ticket: Rc<Cell<u64>>,
    hud_active: Rc<Cell<bool>>,
    media: crate::island_media::MediaUi,
}

impl IslandHandle {
    pub fn trigger(&self, ev: &IslandEvent, hold_ms: u64) {
        let (icon_name, pct, text, tone): (&str, Option<u8>, String, IslandTone) = match ev {
            IslandEvent::Volume { muted: true, .. } => (
                "audio-volume-muted-symbolic", Some(0), "Muted".to_string(), IslandTone::Danger,
            ),
            IslandEvent::Volume { pct, muted: false } => {
                let ic = if *pct == 0 { "audio-volume-muted-symbolic" }
                    else if *pct < 35 { "audio-volume-low-symbolic" }
                    else if *pct < 70 { "audio-volume-medium-symbolic" }
                    else { "audio-volume-high-symbolic" };
                (ic, Some(*pct), format!("{pct}%"), IslandTone::Accent)
            }
            IslandEvent::Brightness(pct) => (
                "display-brightness-symbolic", Some(*pct), format!("{pct}%"), IslandTone::Accent,
            ),
            IslandEvent::KbdBacklight(pct) => (
                "keyboard-brightness-symbolic", Some(*pct), format!("KBD {pct}%"), IslandTone::Accent,
            ),
            IslandEvent::Battery { pct, charging: true } => (
                "battery-good-charging-symbolic", Some(*pct), format!("Charging {pct}%"), IslandTone::Success,
            ),
            IslandEvent::Battery { pct, charging: false } => (
                "battery-caution-symbolic", Some(*pct), format!("Low {pct}%"), IslandTone::Danger,
            ),
            IslandEvent::Pulse { icon, text, tone } => (icon.as_str(), None, text.clone(), *tone),
        };
        self.icon.set_icon_name(Some(icon_name));
        self.val.set_text(&text);
        if let Some(p) = pct {
            self.bar.set_fraction(f64::from(p) / 100.0);
            self.bar.set_visible(true);
        } else {
            self.bar.set_visible(false);
        }
        for cls in ["island-tone-accent", "island-tone-success", "island-tone-danger"] {
            self.hud_pill.remove_css_class(cls);
            self.bar.remove_css_class(cls);
        }
        self.hud_pill.add_css_class(tone.css_class());
        self.bar.add_css_class(tone.css_class());
        self.hud_active.set(true);
        self.media.set_hud_override(true);
        if !self.hud_win.is_visible() {
            self.hud_win.set_visible(true);
        }
        self.revealer.set_reveal_child(true);

        let next = self.ticket.get().wrapping_add(1);
        self.ticket.set(next);
        let (t_ref, rev, win, ha, med) = (
            Rc::clone(&self.ticket),
            self.revealer.clone(),
            self.hud_win.clone(),
            Rc::clone(&self.hud_active),
            self.media.clone(),
        );
        glib::timeout_add_local_once(Duration::from_millis(hold_ms), move || {
            if t_ref.get() == next {
                rev.set_reveal_child(false);
                ha.set(false);
                med.set_hud_override(false);
                let (t2, w2) = (Rc::clone(&t_ref), win.clone());
                glib::timeout_add_local_once(Duration::from_millis(200), move || {
                    if t2.get() == next {
                        w2.set_visible(false);
                    }
                });
            }
        });
    }
}

pub fn build_island(app: &Application, clock_label: &Label) -> (MenuButton, IslandHandle) {
    let pill = GtkBox::new(Orientation::Horizontal, 0);
    pill.set_valign(Align::Center);
    pill.append(clock_label);
    let media = crate::island_media::build_media_ui();
    pill.append(&media.revealer);

    // Dedicated iPhone-style floating center-only Overlay HUD window
    let hud_win = ApplicationWindow::builder()
        .application(app)
        .title("Minos Island HUD")
        .build();
    hud_win.add_css_class("island-hud-window");
    hud_win.init_layer_shell();
    hud_win.set_layer(Layer::Overlay);
    hud_win.set_keyboard_mode(KeyboardMode::None);
    hud_win.set_anchor(Edge::Top, true);
    hud_win.set_margin(Edge::Top, 4);
    hud_win.set_exclusive_zone(-1);

    let hud_pill = GtkBox::new(Orientation::Horizontal, 8);
    hud_pill.add_css_class("island-iphone-pill");
    hud_pill.set_valign(Align::Center);
    hud_pill.set_halign(Align::Center);
    let icon = Image::from_icon_name("audio-volume-high-symbolic");
    icon.set_pixel_size(14);
    icon.add_css_class("island-hud-icon");
    let bar = ProgressBar::new();
    bar.add_css_class("island-hud-bar");
    bar.set_valign(Align::Center);
    bar.set_size_request(76, 5);
    let val = Label::new(None);
    val.add_css_class("island-hud-val");
    val.set_valign(Align::Center);
    hud_pill.append(&icon);
    hud_pill.append(&bar);
    hud_pill.append(&val);

    let revealer = Revealer::new();
    revealer.set_transition_type(RevealerTransitionType::SlideDown);
    revealer.set_transition_duration(170);
    revealer.set_reveal_child(false);
    revealer.set_child(Some(&hud_pill));
    hud_win.set_child(Some(&revealer));
    hud_win.set_visible(false);

    let pop_box = GtkBox::new(Orientation::Vertical, 10);
    pop_box.add_css_class("island-pop-box");
    let hdr = GtkBox::new(Orientation::Horizontal, 8);
    let date_lbl = Label::new(None);
    date_lbl.add_css_class("island-pop-date");
    date_lbl.set_hexpand(true);
    date_lbl.set_xalign(0.0);
    let today_btn = Button::with_label("Today");
    today_btn.add_css_class("island-today-btn");
    hdr.append(&date_lbl);
    hdr.append(&today_btn);
    let cal = Calendar::new();
    cal.add_css_class("island-calendar");
    pop_box.append(&media.card);
    pop_box.append(&hdr);
    pop_box.append(&cal);

    let cal_t = cal.clone();
    today_btn.connect_clicked(move |_| {
        if let Ok(now) = glib::DateTime::now_local() { cal_t.select_day(&now); }
    });
    let pop = Popover::new();
    pop.set_has_arrow(false);
    pop.add_css_class("bar-power-popover");
    pop.add_css_class("island-popover");
    pop.set_child(Some(&pop_box));
    let d_lbl = date_lbl.clone();
    pop.connect_show(move |_| {
        if let Ok(now) = glib::DateTime::now_local()
            && let Ok(s) = now.format("%A, %d %B %Y")
        {
            d_lbl.set_text(&s);
        }
    });

    let btn = MenuButton::new();
    btn.add_css_class("bar-clock-btn");
    btn.add_css_class("bar-island-btn");
    btn.set_valign(Align::Center);
    btn.set_property("child", &pill);
    btn.set_popover(Some(&pop));

    let handle = IslandHandle { hud_win, hud_pill, revealer, icon, bar, val, ticket: Rc::new(Cell::new(0)), hud_active: Rc::new(Cell::new(false)), media };
    (btn, handle)
}

fn event_file_path() -> PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(dir).join("myos-island.evt")
}

pub fn start_event_watcher(handle: IslandHandle) {
    crate::island_media::start_media_watcher(handle.media.clone(), Rc::clone(&handle.hud_active));
    let path = event_file_path();
    let init_mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
    let last_mtime = Rc::new(Cell::new(init_mtime));
    glib::timeout_add_local(Duration::from_millis(120), move || {
        if let Ok(mt) = fs::metadata(&path).and_then(|m| m.modified())
            && last_mtime.get() != Some(mt)
        {
            last_mtime.set(Some(mt));
            if let Ok(raw) = fs::read_to_string(&path)
                && let Some(ev) = parse_event_line(&raw)
            {
                let hold = matches!(ev, IslandEvent::Battery { .. }) .then_some(2400).unwrap_or(1600);
                handle.trigger(&ev, hold);
            }
        }
        glib::ControlFlow::Continue
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_volume_and_mute_events() {
        assert_eq!(parse_event_line("vol:72\n"), Some(IslandEvent::Volume { pct: 72, muted: false }));
        assert_eq!(parse_event_line("vol:150"), Some(IslandEvent::Volume { pct: 100, muted: false }));
        assert_eq!(parse_event_line("mute:1"), Some(IslandEvent::Volume { pct: 0, muted: true }));
        assert_eq!(parse_event_line("mute:0:45"), Some(IslandEvent::Volume { pct: 45, muted: false }));
    }

    #[test]
    fn parses_brightness_battery_and_pulse() {
        assert_eq!(parse_event_line("bri:40"), Some(IslandEvent::Brightness(40)));
        assert_eq!(parse_event_line("kbd:60"), Some(IslandEvent::KbdBacklight(60)));
        assert_eq!(parse_event_line("bat:58:1"), Some(IslandEvent::Battery { pct: 58, charging: true }));
        assert_eq!(
            parse_event_line("pulse:emblem-ok-symbolic:success:Synced"),
            Some(IslandEvent::Pulse {
                icon: "emblem-ok-symbolic".into(), text: "Synced".into(), tone: IslandTone::Success
            })
        );
        assert_eq!(parse_event_line("invalid"), None);
    }
}
