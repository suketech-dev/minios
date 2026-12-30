use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation};
use myos_core::proc::cmd_out;
use std::process::Command;

use crate::widgets::{make_card, set_status};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DisplayOutput {
    pub name: String,
    pub mode: String,
    pub scale: f64,
}

pub(crate) fn parse_wlr_outputs(raw: &str) -> Vec<DisplayOutput> {
    let mut out = Vec::new();
    let mut cur: Option<DisplayOutput> = None;
    for line in raw.lines() {
        if !line.starts_with(' ') && !line.is_empty() {
            if let Some(d) = cur.take() {
                out.push(d);
            }
            if let Some(name) = line.split_whitespace().next() {
                cur = Some(DisplayOutput {
                    name: name.to_string(),
                    mode: String::new(),
                    scale: 1.0,
                });
            }
        } else if let Some(d) = cur.as_mut() {
            let t = line.trim();
            if t.contains("current)") && d.mode.is_empty() {
                if let Some(res) = t.split_whitespace().next() {
                    d.mode = res.to_string();
                }
            } else if let Some(sc) = t.strip_prefix("Scale: ") {
                if let Ok(v) = sc.trim().parse::<f64>() {
                    d.scale = v;
                }
            }
        }
    }
    if let Some(d) = cur {
        out.push(d);
    }
    out
}

fn populate_displays(list: &GtkBox, st: &Label) {
    let lb = list.clone();
    let sl = st.clone();
    glib::spawn_future_local(async move {
        let outs = gio::spawn_blocking(|| parse_wlr_outputs(&cmd_out("wlr-randr", &[])))
            .await
            .unwrap_or_default();
        while let Some(c) = lb.first_child() { lb.remove(&c); }
        if outs.is_empty() {
            let e = Label::new(Some("No displays detected"));
            e.add_css_class("bento-sub");
            e.set_xalign(0.0);
            lb.append(&e);
            return;
        }
        for d in outs {
            let row = GtkBox::new(Orientation::Vertical, 4);
            let info = Label::new(Some(&if d.mode.is_empty() {
                d.name.clone()
            } else {
                format!("{} · {}", d.name, d.mode)
            }));
            info.add_css_class("ctrl-label");
            info.set_xalign(0.0);
            let seg = GtkBox::new(Orientation::Horizontal, 4);
            seg.add_css_class("ctrl-seg");
            seg.set_homogeneous(true);
            for (lbl, val) in [("1x", 1.0_f64), ("1.25x", 1.25), ("1.5x", 1.5)] {
                let b = Button::with_label(lbl);
                b.add_css_class("ctrl-seg-btn");
                if (d.scale - val).abs() < 0.05 { b.add_css_class("active"); }
                let (name, sl2, seg2, lbl_s) = (d.name.clone(), sl.clone(), seg.clone(), lbl.to_string());
                let val_s = format!("{val:.2}");
                b.connect_clicked(move |btn| {
                    let mut child = seg2.first_child();
                    while let Some(w) = child {
                        w.remove_css_class("active");
                        child = w.next_sibling();
                    }
                    btn.add_css_class("active");
                    let (n, v, sl3, ls) = (name.clone(), val_s.clone(), sl2.clone(), lbl_s.clone());
                    glib::spawn_future_local(async move {
                        let ok = gio::spawn_blocking(move || {
                            Command::new("wlr-randr")
                                .args(["--output", &n, "--scale", &v])
                                .status()
                                .map(|s| s.success())
                                .unwrap_or(false)
                        }).await.unwrap_or(false);
                        set_status(&sl3, &if ok {
                            format!("Display scale set to {ls}")
                        } else {
                            "Failed to set display scale".to_string()
                        });
                    });
                });
                seg.append(&b);
            }
            row.append(&info);
            row.append(&seg);
            lb.append(&row);
        }
    });
}

pub(crate) fn build_display_card(status_lbl: &Label) -> GtkBox {
    let card = make_card(8);
    let head = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Resolution & Scaling"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let ref_btn = Button::with_label("Refresh");
    ref_btn.add_css_class("ctrl-pill-btn");
    head.append(&title);
    head.append(&ref_btn);

    let list = GtkBox::new(Orientation::Vertical, 8);
    populate_displays(&list, status_lbl);
    {
        let (lb, sl) = (list.clone(), status_lbl.clone());
        ref_btn.connect_clicked(move |_| populate_displays(&lb, &sl));
    }

    card.append(&head);
    card.append(&list);
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wlr_randr_outputs() {
        let sample = "eDP-1 \"Apple Color LCD\"\n  Modes:\n    1440x900 px, 59.840000 Hz (preferred, current)\n  Scale: 1.000000\nHDMI-A-1 \"Dell\"\n  Modes:\n    1920x1080 px, 60.000000 Hz (preferred, current)\n  Scale: 1.250000\n";
        let outs = parse_wlr_outputs(sample);
        assert_eq!(outs.len(), 2);
        assert_eq!(outs[0].name, "eDP-1");
        assert_eq!(outs[0].mode, "1440x900");
        assert!((outs[0].scale - 1.0).abs() < 0.001);
        assert_eq!(outs[1].name, "HDMI-A-1");
        assert!((outs[1].scale - 1.25).abs() < 0.001);
    }
}
