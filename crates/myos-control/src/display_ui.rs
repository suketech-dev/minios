use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, DropDown, Label, Orientation};
use myos_core::proc::cmd_out;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::widgets::{make_card, set_status};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DisplayOutput {
    pub name: String,
    pub model: String,
    pub mode: String,
    pub refresh_hz: String,
    pub modes: Vec<String>,
    pub scale: f64,
    pub transform: String,
}

pub(crate) fn parse_wlr_outputs(raw: &str) -> Vec<DisplayOutput> {
    let mut out = Vec::new();
    let mut cur: Option<DisplayOutput> = None;
    let mut in_modes = false;
    for line in raw.lines() {
        if !line.starts_with(' ') && !line.is_empty() {
            if let Some(d) = cur.take() {
                out.push(d);
            }
            in_modes = false;
            if let Some(name) = line.split_whitespace().next() {
                cur = Some(DisplayOutput {
                    name: name.to_string(),
                    model: String::new(),
                    mode: String::new(),
                    refresh_hz: String::new(),
                    modes: Vec::new(),
                    scale: 1.0,
                    transform: "normal".to_string(),
                });
            }
        } else if let Some(d) = cur.as_mut() {
            let t = line.trim();
            if t == "Modes:" {
                in_modes = true;
            } else if let Some(m) = t.strip_prefix("Model: ") {
                in_modes = false;
                d.model = m.trim().to_string();
            } else if let Some(sc) = t.strip_prefix("Scale: ") {
                in_modes = false;
                if let Ok(v) = sc.trim().parse::<f64>() {
                    d.scale = v;
                }
            } else if let Some(tr) = t.strip_prefix("Transform: ") {
                in_modes = false;
                d.transform = tr.trim().to_string();
            } else if t.contains(" px, ") && (in_modes || t.contains("current)")) {
                if let Some(res) = t.split_whitespace().next() {
                    let res_s = res.to_string();
                    if !d.modes.contains(&res_s) {
                        d.modes.push(res_s.clone());
                    }
                    if t.contains("current)") && d.mode.is_empty() {
                        d.mode = res_s;
                        if let Some(hz_part) = t.split("px, ").nth(1) {
                            if let Some(hz_num) = hz_part.split_whitespace().next() {
                                if let Ok(hz) = hz_num.parse::<f64>() {
                                    d.refresh_hz = format!("{} Hz", hz.round() as i32);
                                }
                            }
                        }
                    }
                }
            } else if t.ends_with(':') || t.contains(": ") {
                in_modes = false;
            }
        }
    }
    if let Some(d) = cur {
        out.push(d);
    }
    out
}

pub(crate) fn logical_resolution(mode: &str, scale: f64) -> Option<String> {
    let (w_s, h_s) = mode.split_once('x')?;
    let w = w_s.parse::<f64>().ok()?;
    let h = h_s.parse::<f64>().ok()?;
    if scale <= 0.0 {
        return None;
    }
    Some(format!("{}×{}", (w / scale).round() as i32, (h / scale).round() as i32))
}

fn display_conf_path() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".config/myos/display.conf")
}

pub(crate) fn update_display_conf(path: &Path, output: &str, prop: &str, val: &str) {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(raw) = std::fs::read_to_string(path) {
        for line in raw.lines() {
            if let Some((k, v)) = line.trim().split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    map.insert(format!("{output}.{prop}"), val.to_string());
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let body: String = map.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let _ = std::fs::write(path, body);
}

fn run_wlr_and_save(output: String, flag: &'static str, prop: &'static str, val: String, sl: Label, msg: String) {
    let conf = display_conf_path();
    glib::spawn_future_local(async move {
        let ok = gio::spawn_blocking(move || {
            let ok = Command::new("wlr-randr")
                .args(["--output", &output, flag, &val])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                update_display_conf(&conf, &output, prop, &val);
            }
            ok
        })
        .await
        .unwrap_or(false);
        set_status(&sl, if ok { &msg } else { "Failed to update display setting" });
    });
}

fn populate_displays(list: &GtkBox, st: &Label) {
    let lb = list.clone();
    let sl = st.clone();
    glib::spawn_future_local(async move {
        let outs = gio::spawn_blocking(|| parse_wlr_outputs(&cmd_out("wlr-randr", &[])))
            .await
            .unwrap_or_default();
        while let Some(c) = lb.first_child() {
            lb.remove(&c);
        }
        if outs.is_empty() {
            let e = Label::new(Some("No displays detected"));
            e.add_css_class("bento-sub");
            e.set_xalign(0.0);
            lb.append(&e);
            return;
        }
        for d in outs {
            let block = GtkBox::new(Orientation::Vertical, 8);
            // Header row: Friendly model + native resolution/Hz badge
            let hdr = GtkBox::new(Orientation::Horizontal, 8);
            let title_txt = if d.model.is_empty() {
                d.name.clone()
            } else {
                format!("{} · {}", d.model, d.name)
            };
            let info = Label::new(Some(&title_txt));
            info.add_css_class("ctrl-label");
            info.set_xalign(0.0);
            info.set_hexpand(true);
            hdr.append(&info);
            if !d.mode.is_empty() {
                let badge_txt = if d.refresh_hz.is_empty() {
                    d.mode.replace('x', "×")
                } else {
                    format!("{} · {}", d.mode.replace('x', "×"), d.refresh_hz)
                };
                let badge = Label::new(Some(&badge_txt));
                badge.add_css_class("settings-badge");
                badge.add_css_class("settings-badge-ok");
                badge.set_valign(Align::Center);
                hdr.append(&badge);
            }
            block.append(&hdr);

            // Row 1: Resolution (dropdown when multiple modes exist, else Native info)
            if d.modes.len() > 1 {
                let r_res = GtkBox::new(Orientation::Horizontal, 10);
                r_res.add_css_class("settings-row");
                let rl = Label::new(Some("Resolution"));
                rl.add_css_class("ctrl-label");
                rl.set_xalign(0.0);
                rl.set_hexpand(true);
                let refs: Vec<&str> = d.modes.iter().map(String::as_str).collect();
                let dd = DropDown::from_strings(&refs);
                if let Some(pos) = d.modes.iter().position(|m| m == &d.mode) {
                    dd.set_selected(pos as u32);
                }
                let (name_r, modes_r, sl_r) = (d.name.clone(), d.modes.clone(), sl.clone());
                dd.connect_selected_notify(move |drop| {
                    if let Some(m) = modes_r.get(drop.selected() as usize) {
                        run_wlr_and_save(
                            name_r.clone(), "--mode", "mode", m.clone(),
                            sl_r.clone(), format!("Resolution set to {}", m.replace('x', "×")),
                        );
                    }
                });
                r_res.append(&rl);
                r_res.append(&dd);
                block.append(&r_res);
            }

            // Row 2: Scaling with logical resolution preview
            let r_sc = GtkBox::new(Orientation::Vertical, 6);
            r_sc.add_css_class("settings-row");
            let sc_top = GtkBox::new(Orientation::Horizontal, 8);
            let sc_lbl = Label::new(Some("Scaling"));
            sc_lbl.add_css_class("ctrl-label");
            sc_lbl.set_xalign(0.0);
            sc_lbl.set_hexpand(true);
            let log_lbl = Label::new(Some(
                &logical_resolution(&d.mode, d.scale)
                    .map(|r| format!("Logical: {r}"))
                    .unwrap_or_default(),
            ));
            log_lbl.add_css_class("bento-sub");
            sc_top.append(&sc_lbl);
            sc_top.append(&log_lbl);
            let seg = GtkBox::new(Orientation::Horizontal, 4);
            seg.add_css_class("ctrl-seg");
            seg.set_homogeneous(true);
            for (lbl, val) in [("1x", 1.0_f64), ("1.25x", 1.25), ("1.5x", 1.5)] {
                let b = Button::with_label(lbl);
                b.add_css_class("ctrl-seg-btn");
                if (d.scale - val).abs() < 0.05 {
                    b.add_css_class("active");
                }
                let (name_c, mode_c, sl_c, seg_c, log_c, lbl_s) = (
                    d.name.clone(), d.mode.clone(), sl.clone(), seg.clone(), log_lbl.clone(), lbl.to_string(),
                );
                b.connect_clicked(move |btn| {
                    let mut ch = seg_c.first_child();
                    while let Some(w) = ch {
                        w.remove_css_class("active");
                        ch = w.next_sibling();
                    }
                    btn.add_css_class("active");
                    if let Some(r) = logical_resolution(&mode_c, val) {
                        log_c.set_text(&format!("Logical: {r}"));
                    }
                    run_wlr_and_save(
                        name_c.clone(), "--scale", "scale", format!("{val:.2}"),
                        sl_c.clone(), format!("Display scale saved ({lbl_s})"),
                    );
                });
                seg.append(&b);
            }
            r_sc.append(&sc_top);
            r_sc.append(&seg);
            block.append(&r_sc);

            // Row 3: Orientation / Rotation
            let r_rot = GtkBox::new(Orientation::Vertical, 6);
            r_rot.add_css_class("settings-row");
            let rot_lbl = Label::new(Some("Orientation"));
            rot_lbl.add_css_class("ctrl-label");
            rot_lbl.set_xalign(0.0);
            let rseg = GtkBox::new(Orientation::Horizontal, 4);
            rseg.add_css_class("ctrl-seg");
            rseg.set_homogeneous(true);
            for (lbl, val) in [("Normal", "normal"), ("90°", "90"), ("180°", "180"), ("270°", "270")] {
                let b = Button::with_label(lbl);
                b.add_css_class("ctrl-seg-btn");
                if d.transform == val {
                    b.add_css_class("active");
                }
                let (name_c, sl_c, seg_c, lbl_s, val_s) = (
                    d.name.clone(), sl.clone(), rseg.clone(), lbl.to_string(), val.to_string(),
                );
                b.connect_clicked(move |btn| {
                    let mut ch = seg_c.first_child();
                    while let Some(w) = ch {
                        w.remove_css_class("active");
                        ch = w.next_sibling();
                    }
                    btn.add_css_class("active");
                    run_wlr_and_save(
                        name_c.clone(), "--transform", "transform", val_s.clone(),
                        sl_c.clone(), format!("Orientation saved ({lbl_s})"),
                    );
                });
                rseg.append(&b);
            }
            r_rot.append(&rot_lbl);
            r_rot.append(&rseg);
            block.append(&r_rot);

            lb.append(&block);
        }
    });
}

pub(crate) fn build_display_card(status_lbl: &Label) -> GtkBox {
    let card = make_card(10);
    let head = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Resolution, Scaling & Orientation"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let ref_btn = Button::with_label("Refresh");
    ref_btn.add_css_class("ctrl-pill-btn");
    head.append(&title);
    head.append(&ref_btn);

    let list = GtkBox::new(Orientation::Vertical, 12);
    populate_displays(&list, status_lbl);
    {
        let (lb, sl) = (list.clone(), status_lbl.clone());
        ref_btn.connect_clicked(move |_| populate_displays(&lb, &sl));
    }

    card.append(&head);
    card.append(&list);
    card
}


pub(crate) fn read_night_shift_conf(raw: &str) -> (String, String) {
    let (mut mode, mut temp) = ("off".to_string(), "3800".to_string());
    for line in raw.lines() {
        if let Some((k, v)) = line.trim().split_once('=') {
            match k.trim() {
                "night_shift.mode" => mode = v.trim().to_string(),
                "night_shift.temp" => temp = v.trim().to_string(),
                _ => {}
            }
        }
    }
    (mode, temp)
}

pub(crate) fn build_night_shift_card(status_lbl: &Label) -> GtkBox {
    let card = make_card(10);
    let title = Label::new(Some("Night Shift"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    let sub = Label::new(Some("Shift display colors warmer at night to reduce eye strain"));
    sub.add_css_class("bento-sub");
    sub.set_xalign(0.0);
    card.append(&title);
    card.append(&sub);

    let conf_path = display_conf_path();
    let (init_mode, init_temp) = std::fs::read_to_string(&conf_path)
        .map(|t| read_night_shift_conf(&t))
        .unwrap_or_else(|_| ("off".into(), "3800".into()));

    let apply_ns = |prop: &'static str, val: String, sl: Label, msg: String| {
        let cp = display_conf_path();
        glib::spawn_future_local(async move {
            let ok = gio::spawn_blocking(move || {
                update_display_conf(&cp, "night_shift", prop, &val);
                Command::new("minios-display")
                    .arg("night")
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            })
            .await
            .unwrap_or(false);
            set_status(&sl, if ok { &msg } else { "Install wlsunset to use Night Shift" });
        });
    };

    let r1 = GtkBox::new(Orientation::Vertical, 6);
    r1.add_css_class("settings-row");
    let r1_lbl = Label::new(Some("Schedule"));
    r1_lbl.add_css_class("ctrl-label");
    r1_lbl.set_xalign(0.0);
    let mseg = GtkBox::new(Orientation::Horizontal, 4);
    mseg.add_css_class("ctrl-seg");
    mseg.set_homogeneous(true);
    for (lbl, id) in [("Off", "off"), ("Auto (Sunset)", "auto"), ("Always On", "manual")] {
        let b = Button::with_label(lbl);
        b.add_css_class("ctrl-seg-btn");
        if init_mode == id { b.add_css_class("active"); }
        let (seg_c, sl_c, id_s, lbl_s) = (mseg.clone(), status_lbl.clone(), id.to_string(), lbl.to_string());
        b.connect_clicked(move |btn| {
            let mut ch = seg_c.first_child();
            while let Some(w) = ch { w.remove_css_class("active"); ch = w.next_sibling(); }
            btn.add_css_class("active");
            apply_ns("mode", id_s.clone(), sl_c.clone(), format!("Night Shift: {lbl_s}"));
        });
        mseg.append(&b);
    }
    r1.append(&r1_lbl);
    r1.append(&mseg);
    card.append(&r1);

    let r2 = GtkBox::new(Orientation::Vertical, 6);
    r2.add_css_class("settings-row");
    let r2_lbl = Label::new(Some("Color Temperature"));
    r2_lbl.add_css_class("ctrl-label");
    r2_lbl.set_xalign(0.0);
    let tseg = GtkBox::new(Orientation::Horizontal, 4);
    tseg.add_css_class("ctrl-seg");
    tseg.set_homogeneous(true);
    for (lbl, id) in [("Warm (4500K)", "4500"), ("Amber (3800K)", "3800"), ("Night (3200K)", "3200")] {
        let b = Button::with_label(lbl);
        b.add_css_class("ctrl-seg-btn");
        if init_temp == id { b.add_css_class("active"); }
        let (seg_c, sl_c, id_s, lbl_s) = (tseg.clone(), status_lbl.clone(), id.to_string(), lbl.to_string());
        b.connect_clicked(move |btn| {
            let mut ch = seg_c.first_child();
            while let Some(w) = ch { w.remove_css_class("active"); ch = w.next_sibling(); }
            btn.add_css_class("active");
            apply_ns("temp", id_s.clone(), sl_c.clone(), format!("Color temperature set to {lbl_s}"));
        });
        tseg.append(&b);
    }
    r2.append(&r2_lbl);
    r2.append(&tseg);
    card.append(&r2);
    card
}

#[cfg(test)]
mod tests {
    use super::{logical_resolution, parse_wlr_outputs, read_night_shift_conf, update_display_conf};

    #[test]
    fn parses_wlr_randr_full_output() {
        let sample = "\
eDP-1 \"Apple Computer Inc Color LCD (eDP-1)\"
  Model: Color LCD
  Modes:
    1440x900 px, 59.840000 Hz (preferred, current)
    1280x800 px, 60.000000 Hz
  Transform: normal
  Scale: 1.250000
";
        let outs = parse_wlr_outputs(sample);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].name, "eDP-1");
        assert_eq!(outs[0].model, "Color LCD");
        assert_eq!(outs[0].mode, "1440x900");
        assert_eq!(outs[0].refresh_hz, "60 Hz");
        assert_eq!(outs[0].modes, vec!["1440x900", "1280x800"]);
        assert!((outs[0].scale - 1.25).abs() < 0.01);
        assert_eq!(outs[0].transform, "normal");
    }

    #[test]
    fn computes_logical_resolution() {
        assert_eq!(logical_resolution("1440x900", 1.25), Some("1152×720".into()));
        assert_eq!(logical_resolution("1440x900", 1.5), Some("960×600".into()));
    }

    #[test]
    fn persists_and_updates_display_conf() {
        let p = std::env::temp_dir().join("minios_test_display.conf");
        let _ = std::fs::remove_file(&p);
        update_display_conf(&p, "eDP-1", "scale", "1.25");
        update_display_conf(&p, "eDP-1", "transform", "90");
        update_display_conf(&p, "eDP-1", "scale", "1.00");
        let txt = std::fs::read_to_string(&p).unwrap_or_default();
        assert!(txt.contains("eDP-1.scale=1.00"));
        assert!(txt.contains("eDP-1.transform=90"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn parses_night_shift_conf() {
        assert_eq!(read_night_shift_conf(""), ("off".into(), "3800".into()));
        assert_eq!(
            read_night_shift_conf("night_shift.mode=auto\nnight_shift.temp=3200\n"),
            ("auto".into(), "3200".into())
        );
    }
}
