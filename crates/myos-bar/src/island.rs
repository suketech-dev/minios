use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, Calendar, Image, Label, MenuButton, Orientation, Popover,
    ProgressBar, Revealer, RevealerTransitionType,
};
use gtk4_layer_shell::{Layer, LayerShell};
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

fn is_fullscreen_active() -> bool {
    std::process::Command::new("wlrctl")
        .args(["toplevel", "find", "state:focused", "state:fullscreen"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[derive(Clone)]
pub struct IslandHandle {
    window: ApplicationWindow,
    left_island: GtkBox,
    right_island: GtkBox,
    clock_w: gtk4::Widget,
    sep_w: gtk4::Widget,
    btn: MenuButton,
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
            self.btn.remove_css_class(cls);
            self.bar.remove_css_class(cls);
        }
        self.btn.add_css_class(tone.css_class());
        self.bar.add_css_class(tone.css_class());
        self.btn.add_css_class("island-active");
        if self.window.layer() != Layer::Overlay && is_fullscreen_active() {
            self.left_island.set_visible(false);
            self.right_island.set_visible(false);
            self.clock_w.set_visible(false);
            self.sep_w.set_visible(false);
            self.btn.add_css_class("island-fs-mode");
            self.window.set_layer(Layer::Overlay);
        }
        self.hud_active.set(true);
        self.media.set_hud_override(true);
        self.revealer.set_reveal_child(true);

        let next = self.ticket.get().wrapping_add(1);
        self.ticket.set(next);
        let (t_ref, rev, btn, ha, med, win, li, ri, cw, sw) = (Rc::clone(&self.ticket), self.revealer.clone(), self.btn.clone(), Rc::clone(&self.hud_active), self.media.clone(), self.window.clone(), self.left_island.clone(), self.right_island.clone(), self.clock_w.clone(), self.sep_w.clone());
        glib::timeout_add_local_once(Duration::from_millis(hold_ms), move || {
            if t_ref.get() == next {
                rev.set_reveal_child(false);
                btn.remove_css_class("island-active");
                ha.set(false);
                med.set_hud_override(false);
                let (t2, w2, l2, r2, b2, c2, s2) = (Rc::clone(&t_ref), win.clone(), li.clone(), ri.clone(), btn.clone(), cw.clone(), sw.clone());
                glib::timeout_add_local_once(Duration::from_millis(220), move || {
                    if t2.get() == next && w2.layer() != Layer::Top {
                        w2.set_layer(Layer::Top);
                        b2.remove_css_class("island-fs-mode");
                        c2.set_visible(true);
                        s2.set_visible(true);
                        l2.set_visible(true);
                        r2.set_visible(true);
                    }
                });
            }
        });
    }
}

pub fn build_island(window: &ApplicationWindow, left_island: &GtkBox, right_island: &GtkBox, clock_label: &Label) -> (MenuButton, IslandHandle) {
    let pill = GtkBox::new(Orientation::Horizontal, 0);
    pill.set_valign(Align::Center);
    pill.append(clock_label);

    let hud_box = GtkBox::new(Orientation::Horizontal, 6);
    hud_box.add_css_class("island-hud");
    hud_box.set_valign(Align::Center);
    let sep = GtkBox::new(Orientation::Vertical, 0);
    sep.add_css_class("island-sep");
    sep.set_size_request(1, 12);
    sep.set_valign(Align::Center);
    let icon = Image::from_icon_name("audio-volume-medium-symbolic");
    icon.set_pixel_size(13);
    icon.add_css_class("island-hud-icon");
    let bar = ProgressBar::new();
    bar.add_css_class("island-hud-bar");
    bar.set_valign(Align::Center);
    bar.set_size_request(52, 4);
    let val = Label::new(None);
    val.add_css_class("island-hud-val");
    val.set_valign(Align::Center);
    hud_box.append(&sep);
    hud_box.append(&icon);
    hud_box.append(&bar);
    hud_box.append(&val);

    let revealer = Revealer::new();
    revealer.set_transition_type(RevealerTransitionType::SlideRight);
    revealer.set_transition_duration(180);
    revealer.set_reveal_child(false);
    revealer.set_child(Some(&hud_box));
    let media = crate::island_media::build_media_ui();
    pill.append(&revealer);
    pill.append(&media.revealer);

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

    let handle = IslandHandle { window: window.clone(), left_island: left_island.clone(), right_island: right_island.clone(), clock_w: clock_label.clone().upcast(), sep_w: sep.clone().upcast(), btn: btn.clone(), revealer, icon, bar, val, ticket: Rc::new(Cell::new(0)), hud_active: Rc::new(Cell::new(false)), media };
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
