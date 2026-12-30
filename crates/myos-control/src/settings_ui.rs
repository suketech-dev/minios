use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation};

use crate::widgets::make_card;
use crate::widgets::set_status;
use myos_core::proc::{cmd_out, cmd_out_any, home_dir};

pub(crate) fn parse_autolock_secs(autostart: &str) -> Option<u32> {
    let mut in_idle = false;
    for line in autostart.lines() {
        let t = line.trim();
        if t.starts_with('#') { continue; }
        if t.contains("swayidle") { in_idle = true; }
        if in_idle && t.contains("minios-lock") && t.contains("timeout ") {
            let parts: Vec<&str> = t.split_whitespace().collect();
            for w in parts.windows(2) {
                if w[0] == "timeout" {
                    if let Ok(sec) = w[1].parse::<u32>() { return Some(sec); }
                }
            }
        }
        if in_idle && !t.ends_with('\\') { in_idle = false; }
    }
    None
}

pub(crate) fn rewrite_autostart_idle(autostart: &str, lock_secs: Option<u32>) -> String {
    let mut out = Vec::new();
    let mut skip = false;
    for line in autostart.lines() {
        let t = line.trim();
        if t.starts_with("# Auto-lock") { continue; }
        if t.starts_with("swayidle ") { skip = t.ends_with('\\'); continue; }
        if skip { if !t.ends_with('\\') { skip = false; } continue; }
        out.push(line.to_string());
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) { out.pop(); }
    if let Some(secs) = lock_secs {
        let off = secs + 180;
        let susp = secs + 300;
        out.push(String::new());
        out.push(format!("# Auto-lock ({}m), display off ({}m), suspend ({}m), and lock before sleep", secs / 60, off / 60, susp / 60));
        out.push("swayidle -w \\".into());
        out.push(format!("  timeout {secs} 'minios-lock -d' \\"));
        out.push(format!("  timeout {off} 'wlopm --off \"*\"' resume 'wlopm --on \"*\"' \\"));
        out.push(format!("  timeout {susp} 'systemctl suspend' \\"));
        out.push("  before-sleep 'minios-lock -d' \\".into());
        out.push("  after-resume 'wlopm --on \"*\"' \\".into());
        out.push("  lock 'minios-lock -d' >/dev/null 2>&1 &".into());
    }
    let mut res = out.join("\n");
    res.push('\n');
    res
}

fn autostart_paths() -> (PathBuf, PathBuf) {
    let h = home_dir();
    (h.join(".config/labwc/autostart"), h.join("myos/config/labwc/autostart"))
}

fn apply_autolock(lock_secs: Option<u32>) -> Result<(), String> {
    let (live, repo) = autostart_paths();
    let src = if live.exists() { &live } else { &repo };
    let updated = rewrite_autostart_idle(&std::fs::read_to_string(src).map_err(|e| e.to_string())?, lock_secs);
    std::fs::write(&live, &updated).map_err(|e| e.to_string())?;
    if repo.exists() { let _ = std::fs::write(&repo, &updated); }
    let _ = Command::new("pkill").args(["-x", "swayidle"]).status();
    if let Some(secs) = lock_secs {
        let off = (secs + 180).to_string();
        let susp = (secs + 300).to_string();
        let secs_s = secs.to_string();
        Command::new("setsid")
            .args([
                "-f", "swayidle", "-w",
                "timeout", &secs_s, "minios-lock -d",
                "timeout", &off, "wlopm --off \"*\"", "resume", "wlopm --on \"*\"",
                "timeout", &susp, "systemctl suspend",
                "before-sleep", "minios-lock -d",
                "after-resume", "wlopm --on \"*\"",
                "lock", "minios-lock -d",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct SecSnap { ufw: bool, ssh: bool, upd: bool, lock: bool, sudo_scoped: bool }

fn probe_security() -> SecSnap {
    let broad_sudo = Command::new("sudo")
        .args(["-n", "/usr/bin/test", "-f", "/etc/sudoers.d/90-popsuke-nopasswd"])
        .status()
        .map(|st| st.success())
        .unwrap_or(false);
    SecSnap {
        ufw: std::fs::read_to_string("/etc/ufw/ufw.conf").map(|c| c.lines().any(|l| l.trim() == "ENABLED=yes")).unwrap_or(false),
        ssh: std::fs::read_to_string("/etc/ssh/sshd_config.d/99-minios-hardening.conf")
            .map(|s| s.contains("PasswordAuthentication no")).unwrap_or(false),
        upd: std::fs::read_to_string("/etc/apt/apt.conf.d/20auto-upgrades").map(|c| c.contains("Unattended-Upgrade \"1\"")).unwrap_or(false),
        lock: Command::new("pgrep").args(["-x", "swayidle"]).status().map(|s| s.success()).unwrap_or(false),
        sudo_scoped: !broad_sudo,
    }
}

fn status_row(title: &str) -> (GtkBox, Label) {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.add_css_class("settings-row");
    let l = Label::new(Some(title));
    l.add_css_class("ctrl-label");
    l.set_xalign(0.0);
    l.set_hexpand(true);
    let b = Label::new(Some("…"));
    b.add_css_class("settings-badge-off");
    row.append(&l);
    row.append(&b);
    (row, b)
}

fn set_badge(b: &Label, ok: bool, ok_t: &str, off_t: &str) {
    b.set_text(if ok { ok_t } else { off_t });
    b.remove_css_class("settings-badge-ok");
    b.remove_css_class("settings-badge-off");
    b.add_css_class(if ok { "settings-badge-ok" } else { "settings-badge-off" });
}

pub(crate) fn build_autolock_card(status_lbl: &Label) -> GtkBox {
    let lock_card = make_card(10);
    let lt = Label::new(Some("Auto-Lock & Suspend"));
    lt.add_css_class("section-title");
    lt.set_xalign(0.0);
    let ls = Label::new(Some("Lock screen and turn off display after inactivity"));
    ls.add_css_class("bento-sub");
    ls.set_xalign(0.0);
    let (live_auto, _) = autostart_paths();
    let cur_secs = std::fs::read_to_string(&live_auto).ok().and_then(|s| parse_autolock_secs(&s));
    let seg = GtkBox::new(Orientation::Horizontal, 4);
    seg.add_css_class("ctrl-seg");
    seg.set_homogeneous(true);
    let presets: [(&str, Option<u32>); 4] = [("3m", Some(180)), ("5m", Some(300)), ("10m", Some(600)), ("Off", None)];
    let seg_btns: Rc<Vec<(Button, Option<u32>)>> = Rc::new(presets.iter().map(|(lbl, val)| {
        let b = Button::with_label(lbl);
        b.add_css_class("ctrl-seg-btn");
        if cur_secs == *val { b.add_css_class("active"); }
        seg.append(&b);
        (b, *val)
    }).collect());
    for (btn, val) in seg_btns.iter() {
        let (all, st, chosen) = (seg_btns.clone(), status_lbl.clone(), *val);
        btn.connect_clicked(move |_| {
            for (b, v) in all.iter() {
                if *v == chosen { b.add_css_class("active"); } else { b.remove_css_class("active"); }
            }
            match apply_autolock(chosen) {
                Ok(()) => set_status(&st, &chosen.map_or_else(|| "Auto-lock disabled".into(), |s| format!("Auto-lock set to {} min", s / 60))),
                Err(e) => set_status(&st, &format!("Auto-lock error: {e}")),
            }
        });
    }
    lock_card.append(&lt);
    lock_card.append(&ls);
    lock_card.append(&seg);
    lock_card
}

pub(crate) fn build_security_card(status_lbl: &Label) -> GtkBox {
    let sec_card = make_card(8);
    let sec_head = GtkBox::new(Orientation::Horizontal, 8);
    let st_t = Label::new(Some("Security Audit"));
    st_t.add_css_class("section-title");
    st_t.set_xalign(0.0);
    st_t.set_hexpand(true);
    let sec_audit = Button::with_label("Run Audit");
    sec_audit.add_css_class("ctrl-pill-btn");
    sec_head.append(&st_t);
    sec_head.append(&sec_audit);
    let (r_ufw, b_ufw) = status_row("Firewall (UFW)");
    let (r_ssh, b_ssh) = status_row("SSH Auth");
    let (r_upd, b_upd) = status_row("Auto Updates");
    let (r_lck, b_lck) = status_row("Auto-Lock");
    let (r_sud, b_sud) = status_row("Sudo Policy");
    sec_card.append(&sec_head);
    for r in [&r_ufw, &r_ssh, &r_upd, &r_lck, &r_sud] { sec_card.append(r); }
    let run_sec_probe: Rc<dyn Fn(bool)> = {
        let (bu, bs, bap, bl, bsu, sl) = (b_ufw.clone(), b_ssh.clone(), b_upd.clone(), b_lck.clone(), b_sud.clone(), status_lbl.clone());
        Rc::new(move |announce: bool| {
            let (bu, bs, bap, bl, bsu, sl) = (bu.clone(), bs.clone(), bap.clone(), bl.clone(), bsu.clone(), sl.clone());
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(move || {
                    let snap = probe_security();
                    let summary = if announce {
                        cmd_out_any("minios-sec-check", &[]).lines().last().unwrap_or("Done").to_string()
                    } else { String::new() };
                    (snap, summary)
                }).await;
                if let Ok((s, summary)) = res {
                    set_badge(&bu, s.ufw, "Active", "Off");
                    set_badge(&bs, s.ssh, "Key-only", "Default");
                    set_badge(&bap, s.upd, "Enabled", "Off");
                    set_badge(&bl, s.lock, "Active", "Off");
                    set_badge(&bsu, s.sudo_scoped, "Scoped", "Broad");
                    if announce && !summary.is_empty() { set_status(&sl, &format!("Security: {summary}")); }
                }
            });
        })
    };
    run_sec_probe(false);
    { let f = Rc::clone(&run_sec_probe); sec_audit.connect_clicked(move |_| f(true)); }
    sec_card
}

pub(crate) fn build_vault_card(status_lbl: &Label) -> GtkBox {
    let card = make_card(8);
    let head = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Encrypted Vault"));
    title.add_css_class("section-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let badge = Label::new(Some("Checking…"));
    badge.add_css_class("settings-badge");
    head.append(&title);
    head.append(&badge);
    let sub = Label::new(Some("AES-256-GCM encrypted folder (~/Vault via gocryptfs)"));
    sub.add_css_class("bento-sub");
    sub.set_xalign(0.0);
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let open_btn = Button::with_label("Open Vault");
    open_btn.add_css_class("ctrl-pill-btn");
    let lock_btn = Button::with_label("Lock Vault");
    lock_btn.add_css_class("ctrl-pill-btn");
    actions.append(&open_btn);
    actions.append(&lock_btn);
    let refresh_v: Rc<dyn Fn()> = {
        let (bd, lb) = (badge.clone(), lock_btn.clone());
        Rc::new(move || {
            let (bd, lb) = (bd.clone(), lb.clone());
            glib::spawn_future_local(async move {
                let st = gio::spawn_blocking(|| cmd_out_any("minios-vault", &["status"])).await.unwrap_or_default();
                let unlocked = st.to_ascii_lowercase().contains("unlocked");
                set_badge(&bd, unlocked, "Unlocked", "Locked");
                lb.set_sensitive(unlocked);
            });
        })
    };
    refresh_v();
    {
        let (st, rf) = (status_lbl.clone(), Rc::clone(&refresh_v));
        open_btn.connect_clicked(move |_| {
            myos_core::proc::spawn_detached("foot", &["-T", "MiniOS Vault", "minios-vault", "open"], None);
            set_status(&st, "Opening Encrypted Vault…");
            let rf2 = Rc::clone(&rf);
            glib::timeout_add_local_once(std::time::Duration::from_secs(2), move || rf2());
        });
    }
    {
        let (st, rf) = (status_lbl.clone(), Rc::clone(&refresh_v));
        lock_btn.connect_clicked(move |_| {
            let (st2, rf2) = (st.clone(), Rc::clone(&rf));
            glib::spawn_future_local(async move {
                let out = gio::spawn_blocking(|| cmd_out_any("minios-vault", &["lock"])).await.unwrap_or_default();
                set_status(&st2, if out.is_empty() { "Vault locked" } else { out.lines().last().unwrap_or("Vault locked") });
                rf2();
            });
        });
    }
    card.append(&head);
    card.append(&sub);
    card.append(&actions);
    card
}

pub(crate) fn build_keyboard_shortcuts_card(status_lbl: &Label) -> GtkBox {
    let kb_card = make_card(8);
    let kb_head = GtkBox::new(Orientation::Horizontal, 8);
    let kb_t = Label::new(Some("Keyboard & macOS Shortcuts"));
    kb_t.add_css_class("section-title");
    kb_t.set_xalign(0.0);
    kb_t.set_hexpand(true);
    let cur = cmd_out("minios-layout", &["get"]);
    let lbtn = Button::with_label(if cur.is_empty() { "EN / TH" } else { &cur });
    lbtn.add_css_class("ctrl-pill-btn");
    {
        let st = status_lbl.clone();
        lbtn.connect_clicked(move |b| {
            let nxt = cmd_out("minios-layout", &["toggle"]);
            if !nxt.is_empty() { b.set_label(&nxt); set_status(&st, &format!("Keyboard layout: {nxt}")); }
        });
    }
    kb_head.append(&kb_t);
    kb_head.append(&lbtn);
    kb_card.append(&kb_head);
    for (k, d) in [("⌘Tab", "Switch apps"), ("⌘Q / ⌘W", "Close window"), ("⌘C / ⌘V", "Copy / Paste"), ("⌘← / ⌘→", "Line start / end"), ("⌘,", "System Settings"), ("⌘L", "Lock screen"), ("⌘⇧3", "Screenshot"), ("⌘Space", "EN / TH layout")] {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let kl = Label::new(Some(k));
        kl.add_css_class("settings-keycap");
        kl.set_xalign(0.0);
        let dl = Label::new(Some(d));
        dl.add_css_class("bento-sub");
        dl.set_xalign(1.0);
        dl.set_hexpand(true);
        row.append(&kl);
        row.append(&dl);
        kb_card.append(&row);
    }
    kb_card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_rewrites_autostart_idle() {
        let base = "swaybg -i wall.png -m fill &\nGSK_RENDERER=cairo myos-bar &\n";
        assert_eq!(parse_autolock_secs(base), None);
        let w5 = rewrite_autostart_idle(base, Some(300));
        assert_eq!(parse_autolock_secs(&w5), Some(300));
        assert!(w5.contains("timeout 480"));
        assert!(w5.contains("timeout 600 'systemctl suspend'"));
        let w10 = rewrite_autostart_idle(&w5, Some(600));
        assert_eq!(parse_autolock_secs(&w10), Some(600));
        assert!(!w10.contains("timeout 300"));
        let off = rewrite_autostart_idle(&w10, None);
        assert_eq!(parse_autolock_secs(&off), None);
        assert!(off.contains("myos-bar"));
    }

}
