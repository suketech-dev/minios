use std::cell::Cell;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation};

use crate::{ai_ctx, brain, spawn_detached};

pub(crate) fn show_ai_answer(box_w: &GtkBox, prompt: String) {
    while let Some(c) = box_w.first_child() { box_w.remove(&c); }
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("home-ai-card");
    let hdr = Label::new(Some(&format!("AI  ·  {prompt}")));
    hdr.add_css_class("home-ai-header");
    hdr.set_xalign(0.0);
    hdr.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    hdr.set_width_chars(1);
    hdr.set_max_width_chars(38);
    let body = Label::new(Some("Thinking…"));
    body.add_css_class("home-ai-body");
    body.set_xalign(0.0);
    body.set_wrap(true);
    body.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    body.set_width_chars(1);
    body.set_max_width_chars(46);
    body.set_selectable(true);
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    actions.set_visible(false);
    let scroller = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .propagate_natural_height(true)
        .max_content_height(240)
        .child(&body)
        .build();
    card.append(&hdr);
    card.append(&scroller);
    card.append(&actions);
    box_w.append(&card);
    box_w.set_visible(true);

    let box_c = box_w.clone();
    glib::MainContext::default().spawn_local(async move {
        let p_clone = prompt.clone();
        let (code, text) = gio::spawn_blocking(move || brain::run_ai_query(&p_clone))
            .await
            .unwrap_or((1, "AI task interrupted".to_string()));
        body.set_text(&text);
        let copy_btn = Button::with_label("Copy");
        copy_btn.add_css_class("home-ai-btn");
        let txt_c = text.clone();
        let cb_c = copy_btn.clone();
        copy_btn.connect_clicked(move |_| {
            spawn_detached("wl-copy", &["--", &txt_c]);
            cb_c.set_label("Copied");
        });
        actions.append(&copy_btn);
        let new_btn = Button::with_label("New Chat");
        new_btn.add_css_class("home-ai-btn");
        let nb_c = new_btn.clone();
        new_btn.connect_clicked(move |_| {
            ai_ctx::clear_history();
            nb_c.set_label("Cleared");
        });
        actions.append(&new_btn);
        if code == 2 {
            let web_btn = Button::with_label("Open Gemini Web");
            web_btn.add_css_class("home-ai-btn");
            web_btn.connect_clicked(|_| spawn_detached("firefox-esr", &["https://gemini.google.com/app"]));
            actions.append(&web_btn);
        }
        let close_btn = Button::with_label("Close");
        close_btn.add_css_class("home-ai-btn");
        close_btn.connect_clicked(move |_| box_c.set_visible(false));
        actions.append(&close_btn);
        actions.set_visible(true);
    });
}

pub(crate) fn show_ai_cmd_preview(box_w: &GtkBox, prompt: String, dismiss: Rc<dyn Fn()>) {
    while let Some(c) = box_w.first_child() { box_w.remove(&c); }
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("home-ai-card");
    let hdr = Label::new(Some(&format!("AI Command  ·  {prompt}")));
    hdr.add_css_class("home-ai-header");
    hdr.set_xalign(0.0);
    hdr.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    hdr.set_width_chars(1);
    hdr.set_max_width_chars(38);
    let body = Label::new(Some("Generating command…"));
    body.add_css_class("home-ai-body");
    body.set_xalign(0.0);
    body.set_wrap(true);
    body.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    body.set_width_chars(1);
    body.set_max_width_chars(46);
    body.set_selectable(true);
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    actions.set_visible(false);
    card.append(&hdr);
    card.append(&body);
    card.append(&actions);
    box_w.append(&card);
    box_w.set_visible(true);

    let box_c = box_w.clone();
    glib::MainContext::default().spawn_local(async move {
        let p_clone = prompt.clone();
        let (code, cmd) = gio::spawn_blocking(move || brain::run_ai_cmd(&p_clone))
            .await
            .unwrap_or((1, "AI task interrupted".to_string()));
        let danger = if code == 0 { ai_ctx::danger_reason(&cmd) } else { None };
        if let Some(reason) = danger {
            body.set_text(&format!("⚠ Caution: {reason}\n\n{cmd}"));
        } else {
            body.set_text(&cmd);
        }
        if code == 0 && !cmd.is_empty() {
            let run_btn = Button::with_label(if danger.is_some() { "Confirm Dangerous Run" } else { "Run in Terminal" });
            run_btn.add_css_class("home-ai-btn");
            let armed = Rc::new(Cell::new(danger.is_none()));
            let cmd_r = cmd.clone();
            let b_r = box_c.clone();
            let dis_r = Rc::clone(&dismiss);
            let rb_c = run_btn.clone();
            run_btn.connect_clicked(move |_| {
                if !armed.get() {
                    armed.set(true);
                    rb_c.set_label("Click Again to Execute");
                    return;
                }
                b_r.set_visible(false);
                dis_r();
                brain::execute(&brain::BrainAction::RunTerminal(cmd_r.clone()));
            });
            actions.append(&run_btn);
        }
        let copy_btn = Button::with_label("Copy");
        copy_btn.add_css_class("home-ai-btn");
        let cmd_c = cmd.clone();
        let cb_c = copy_btn.clone();
        copy_btn.connect_clicked(move |_| {
            spawn_detached("wl-copy", &["--", &cmd_c]);
            cb_c.set_label("Copied");
        });
        actions.append(&copy_btn);
        let cancel_btn = Button::with_label("Cancel");
        cancel_btn.add_css_class("home-ai-btn");
        cancel_btn.connect_clicked(move |_| box_c.set_visible(false));
        actions.append(&cancel_btn);
        actions.set_visible(true);
    });
}

pub(crate) fn show_ai_action_preview(box_w: &GtkBox, prompt: String, dismiss: Rc<dyn Fn()>) {
    while let Some(c) = box_w.first_child() { box_w.remove(&c); }
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("home-ai-card");
    let hdr = Label::new(Some(&format!("AI Actions  ·  {prompt}")));
    hdr.add_css_class("home-ai-header");
    hdr.set_xalign(0.0);
    hdr.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    hdr.set_width_chars(1);
    hdr.set_max_width_chars(38);
    let body = Label::new(Some("Planning native actions…"));
    body.add_css_class("home-ai-body");
    body.set_xalign(0.0);
    body.set_wrap(true);
    body.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    body.set_width_chars(1);
    body.set_max_width_chars(46);
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    actions.set_visible(false);
    card.append(&hdr);
    card.append(&body);
    card.append(&actions);
    box_w.append(&card);
    box_w.set_visible(true);

    let box_c = box_w.clone();
    glib::MainContext::default().spawn_local(async move {
        let p_clone = prompt.clone();
        let (code, raw) = gio::spawn_blocking(move || brain::run_ai_action(&p_clone))
            .await
            .unwrap_or((1, "AI task interrupted".to_string()));
        let parsed = if code == 0 { ai_ctx::parse_native_actions(&raw) } else { Vec::new() };
        if parsed.is_empty() {
            body.set_text(&format!("No safe native actions found.\nRaw: {raw}"));
        } else {
            let summary: Vec<String> = parsed.iter().enumerate().map(|(i, (lbl, _))| format!("{}. {lbl}", i + 1)).collect();
            body.set_text(&summary.join("\n"));
            let apply = Button::with_label("Apply Actions");
            apply.add_css_class("home-ai-btn");
            let acts: Vec<brain::BrainAction> = parsed.into_iter().map(|(_, a)| a).collect();
            let b_r = box_c.clone();
            let dis_r = Rc::clone(&dismiss);
            apply.connect_clicked(move |_| {
                b_r.set_visible(false);
                dis_r();
                for act in &acts {
                    brain::execute(act);
                }
            });
            actions.append(&apply);
        }
        let cancel = Button::with_label("Cancel");
        cancel.add_css_class("home-ai-btn");
        cancel.connect_clicked(move |_| box_c.set_visible(false));
        actions.append(&cancel);
        actions.set_visible(true);
    });
}

pub(crate) fn show_help_card(box_w: &GtkBox) {
    while let Some(c) = box_w.first_child() { box_w.remove(&c); }
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("home-ai-card");
    let hdr = Label::new(Some("Spotlight Commands & Shortcuts"));
    hdr.add_css_class("home-ai-header");
    hdr.set_xalign(0.0);
    let text = "? <prompt>      Ask Gemini AI (supports @clip @sys @win, RAM memory)
! <task>        AI Shell Assistant (preview & Safety Guard)
do <task>       AI Native OS Actions (allowlisted, no bash)
g <text>        Grep inside ~/Documents & ~/myos (skips Vault)
> <cmd>         Run command in Minos Terminal
w [filter]      Switch to an open window (wlrctl)
f <query>       Search local files (30s cache)
clip [q|clear]  RAM-only clipboard history
shot [full]     Screenshot area / full -> clipboard
focus <m>|stop  Focus timer (Top Bar) + auto DND
scale <v>|auto  HiDPI scale (1, 1.25, 1.5, 2, auto)
vol N / mute    Volume & mute control
bright N        Display brightness (5-100%)
night on|off    Night Shift 4200K (wlsunset)
sys / ip        Live system status & Copy LAN IP
vault backup    Backup encrypted Vault -> ~/Backups
sleep / reboot / shutdown   Power controls

Shortcuts: Alt+Space / Super+S (Spotlight) · Super+Space (EN/TH) · Super+L (Lock)";
    let body = Label::new(Some(text));
    body.add_css_class("home-ai-body");
    body.set_xalign(0.0);
    body.set_wrap(true);
    body.set_selectable(true);
    let sc = gtk4::ScrolledWindow::new();
    sc.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    sc.set_propagate_natural_height(true);
    sc.set_max_content_height(240);
    sc.set_child(Some(&body));
    let close = Button::with_label("Close");
    close.add_css_class("home-ai-btn");
    close.set_halign(Align::Start);
    let b1 = box_w.clone();
    close.connect_clicked(move |_| b1.set_visible(false));
    card.append(&hdr);
    card.append(&sc);
    card.append(&close);
    box_w.append(&card);
    box_w.set_visible(true);
}

pub(crate) fn show_power_confirm(box_w: &GtkBox, kind: brain::PowerKind) {
    while let Some(c) = box_w.first_child() { box_w.remove(&c); }
    let (title, btn_lbl) = match kind {
        brain::PowerKind::Reboot => ("Restart this computer now?", "Restart"),
        brain::PowerKind::PowerOff => ("Shut down this computer now?", "Shut Down"),
        brain::PowerKind::Suspend => ("Suspend this computer?", "Sleep"),
    };
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("home-ai-card");
    let hdr = Label::new(Some("Confirm System Action"));
    hdr.add_css_class("home-ai-header");
    hdr.set_xalign(0.0);
    let msg = Label::new(Some(title));
    msg.add_css_class("home-ai-body");
    msg.set_xalign(0.0);
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let ok = Button::with_label(btn_lbl);
    ok.add_css_class("home-ai-btn");
    let b1 = box_w.clone();
    ok.connect_clicked(move |_| {
        b1.set_visible(false);
        brain::execute(&brain::BrainAction::Power(kind));
    });
    let cancel = Button::with_label("Cancel");
    cancel.add_css_class("home-ai-btn");
    let b2 = box_w.clone();
    cancel.connect_clicked(move |_| b2.set_visible(false));
    actions.append(&ok);
    actions.append(&cancel);
    card.append(&hdr);
    card.append(&msg);
    card.append(&actions);
    box_w.append(&card);
    box_w.set_visible(true);
}

fn collect_status() -> (String, String) {
    let mem = myos_core::memory::read_default()
        .map(|m| format!("{} / {} MiB ({}%)", m.used_mb, m.total_mb, m.percent))
        .unwrap_or_else(|_| "N/A".into());
    let bat = myos_core::battery::read_default()
        .map(|b| format!("{}% ({:?})", b.capacity, b.status))
        .unwrap_or_else(|_| "AC / None".into());
    let up = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map(|sec| {
            let mins = (sec as u64) / 60;
            format!("{}h {}m", mins / 60, mins % 60)
        })
        .unwrap_or_else(|| "N/A".into());
    let ip_raw = myos_core::proc::cmd_out("ip", &["-4", "-br", "addr"]);
    let ip = ip_raw
        .lines()
        .filter(|l| l.contains("UP") && !l.starts_with("lo"))
        .filter_map(|l| l.split_whitespace().nth(2))
        .map(|cidr| cidr.split('/').next().unwrap_or(cidr))
        .next()
        .unwrap_or("Offline")
        .to_string();
    let vault = myos_core::proc::cmd_out("minios-vault", &["status"]).trim().to_string();
    let vault_s = if vault.is_empty() { "UNINIT" } else { &vault };
    let text = format!(
        "RAM      : {mem}
Battery  : {bat}
Uptime   : {up}
LAN IP   : {ip}
Vault    : {vault_s}"
    );
    (text, ip)
}

pub(crate) fn show_status_card(box_w: &GtkBox) {
    while let Some(c) = box_w.first_child() { box_w.remove(&c); }
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("home-ai-card");
    let hdr = Label::new(Some("Minos System Status"));
    hdr.add_css_class("home-ai-header");
    hdr.set_xalign(0.0);
    let body = Label::new(Some("Loading..."));
    body.add_css_class("home-ai-body");
    body.set_xalign(0.0);
    body.set_selectable(true);
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let copy_ip = Button::with_label("Copy IP");
    copy_ip.add_css_class("home-ai-btn");
    copy_ip.set_sensitive(false);
    let close = Button::with_label("Close");
    close.add_css_class("home-ai-btn");
    let b1 = box_w.clone();
    close.connect_clicked(move |_| b1.set_visible(false));
    actions.append(&copy_ip);
    actions.append(&close);
    card.append(&hdr);
    card.append(&body);
    card.append(&actions);
    box_w.append(&card);
    box_w.set_visible(true);

    let body_c = body.clone();
    let copy_c = copy_ip.clone();
    glib::spawn_future_local(async move {
        if let Ok((text, ip)) = gio::spawn_blocking(collect_status).await {
            body_c.set_text(&text);
            if ip != "Offline" {
                copy_c.set_sensitive(true);
                copy_c.connect_clicked(move |_| {
                    let _ = std::process::Command::new("wl-copy").arg(&ip).status();
                });
            }
        }
    });
}
