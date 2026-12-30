use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Image, Label, Orientation, ScrolledWindow};

use crate::widgets::make_card;
use crate::wifi_ui::set_status;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BtDevice {
    pub mac: String,
    pub name: String,
    pub connected: bool,
}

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
        out.push(String::new());
        out.push(format!("# Auto-lock ({}m), display off ({}m), and lock before sleep", secs / 60, off / 60));
        out.push("swayidle -w \\".into());
        out.push(format!("  timeout {secs} 'minios-lock -d' \\"));
        out.push(format!("  timeout {off} 'wlopm --off \"*\"' resume 'wlopm --on \"*\"' \\"));
        out.push("  before-sleep 'minios-lock -d' \\".into());
        out.push("  after-resume 'wlopm --on \"*\"' \\".into());
        out.push("  lock 'minios-lock -d' >/dev/null 2>&1 &".into());
    }
    let mut res = out.join("\n");
    res.push('\n');
    res
}

pub(crate) fn parse_bt_devices(all_out: &str, conn_out: &str) -> Vec<BtDevice> {
    let conn: std::collections::HashSet<&str> = conn_out
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            if it.next() == Some("Device") { it.next() } else { None }
        })
        .collect();
    let mut devs = Vec::new();
    for line in all_out.lines() {
        if let Some((mac, name)) = line.strip_prefix("Device ").and_then(|r| r.split_once(' ')) {
            devs.push(BtDevice {
                mac: mac.to_string(),
                name: name.trim().to_string(),
                connected: conn.contains(mac),
            });
        }
    }
    devs.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
    devs
}

fn autostart_paths() -> (PathBuf, PathBuf) {
    let h = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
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
        let off = secs + 180;
        let cmd = format!(
            "setsid -f swayidle -w timeout {secs} 'minios-lock -d' timeout {off} 'wlopm --off \"*\"' resume 'wlopm --on \"*\"' before-sleep 'minios-lock -d' after-resume 'wlopm --on \"*\"' lock 'minios-lock -d' >/dev/null 2>&1"
        );
        Command::new("sh").args(["-c", &cmd]).status().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn cmd_out(prog: &str, args: &[&str]) -> String {
    Command::new(prog).args(args).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn fetch_bt() -> Vec<BtDevice> {
    parse_bt_devices(&cmd_out("bluetoothctl", &["devices"]), &cmd_out("bluetoothctl", &["devices", "Connected"]))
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

fn populate_bt(list: &GtkBox, st: &Label, busy: &Rc<Cell<bool>>) {
    if busy.get() { return; }
    busy.set(true);
    let (lb, sl, fl) = (list.clone(), st.clone(), busy.clone());
    glib::spawn_future_local(async move {
        let devs = gio::spawn_blocking(fetch_bt).await.unwrap_or_default();
        fl.set(false);
        while let Some(c) = lb.first_child() { lb.remove(&c); }
        if devs.is_empty() {
            let e = Label::new(Some("No paired Bluetooth devices"));
            e.add_css_class("bento-sub");
            e.set_xalign(0.0);
            lb.append(&e);
            return;
        }
        for d in devs {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.add_css_class("settings-row");
            let nm = Label::new(Some(&d.name));
            nm.add_css_class("ctrl-label");
            nm.set_xalign(0.0);
            nm.set_hexpand(true);
            nm.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let btn = Button::with_label(if d.connected { "Disconnect" } else { "Connect" });
            btn.add_css_class("ctrl-pill-btn");
            let (mac, dn, conn, lb2, st2, fl2) = (d.mac, d.name, d.connected, lb.clone(), sl.clone(), fl.clone());
            btn.connect_clicked(move |b| {
                b.set_sensitive(false);
                let act = if conn { "disconnect" } else { "connect" };
                set_status(&st2, &format!("{act}ing {dn}…"));
                let (m, n, lb3, st3, fl3) = (mac.clone(), dn.clone(), lb2.clone(), st2.clone(), fl2.clone());
                glib::spawn_future_local(async move {
                    let ok = gio::spawn_blocking(move || {
                        Command::new("bluetoothctl").args([act, &m]).status().map(|s| s.success()).unwrap_or(false)
                    }).await.unwrap_or(false);
                    set_status(&st3, &if ok { format!("Bluetooth updated: {n}") } else { format!("Failed to {act} {n}") });
                    populate_bt(&lb3, &st3, &fl3);
                });
            });
            row.append(&nm);
            row.append(&btn);
            lb.append(&row);
        }
    });
}

pub(crate) fn build_settings_page(status_lbl: &Label) -> GtkBox {
    let cols = GtkBox::new(Orientation::Horizontal, 12);
    cols.set_homogeneous(true);
    let left = GtkBox::new(Orientation::Vertical, 12);
    let right = GtkBox::new(Orientation::Vertical, 12);

    // 1. Lock & Display
    let lock_card = make_card(10);
    let lt = Label::new(Some("Lock & Display"));
    lt.add_css_class("section-title");
    lt.set_xalign(0.0);
    let ls = Label::new(Some("Auto-lock screen & turn off display"));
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

    // 3. Security Status
    let sec_card = make_card(8);
    let sec_head = GtkBox::new(Orientation::Horizontal, 8);
    let st_t = Label::new(Some("Security"));
    st_t.add_css_class("section-title");
    st_t.set_xalign(0.0);
    st_t.set_hexpand(true);
    let sec_audit = Button::with_label("Audit");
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
                        cmd_out("minios-sec-check", &[]).lines().last().unwrap_or("Done").to_string()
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

    for (btn, val) in seg_btns.iter() {
        let (all, st, bl, chosen) = (seg_btns.clone(), status_lbl.clone(), b_lck.clone(), *val);
        btn.connect_clicked(move |_| {
            for (b, v) in all.iter() {
                if *v == chosen { b.add_css_class("active"); } else { b.remove_css_class("active"); }
            }
            match apply_autolock(chosen) {
                Ok(()) => {
                    set_status(&st, &chosen.map_or_else(|| "Auto-lock disabled".into(), |s| format!("Auto-lock set to {} min", s / 60)));
                    set_badge(&bl, chosen.is_some(), "Active", "Off");
                }
                Err(e) => set_status(&st, &format!("Auto-lock error: {e}")),
            }
        });
    }
    lock_card.append(&lt);
    lock_card.append(&ls);
    lock_card.append(&seg);

    // 2. Bluetooth
    let bt_card = make_card(8);
    bt_card.set_vexpand(true);
    let bt_head = GtkBox::new(Orientation::Horizontal, 8);
    let bt_t = Label::new(Some("Bluetooth"));
    bt_t.add_css_class("section-title");
    bt_t.set_xalign(0.0);
    bt_t.set_hexpand(true);
    let bt_ref = Button::new();
    let r_img = Image::from_icon_name("view-refresh-symbolic");
    r_img.set_pixel_size(14);
    bt_ref.set_child(Some(&r_img));
    bt_ref.add_css_class("ctrl-pill-btn");
    bt_head.append(&bt_t);
    bt_head.append(&bt_ref);
    let bt_list = GtkBox::new(Orientation::Vertical, 6);
    let bt_scroll = ScrolledWindow::builder().min_content_height(140).vexpand(true).child(&bt_list).build();
    let bt_busy = Rc::new(Cell::new(false));
    populate_bt(&bt_list, status_lbl, &bt_busy);
    {
        let (lb, st, fl) = (bt_list.clone(), status_lbl.clone(), bt_busy.clone());
        bt_ref.connect_clicked(move |_| populate_bt(&lb, &st, &fl));
    }
    bt_card.append(&bt_head);
    bt_card.append(&bt_scroll);

    // 4. Keyboard & macOS Cmd Shortcuts
    let kb_card = make_card(8);
    let kb_head = GtkBox::new(Orientation::Horizontal, 8);
    let kb_t = Label::new(Some("Keyboard & Cmd"));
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
    for (k, d) in [("⌘Tab", "Switch apps"), ("⌘Q / ⌘W", "Close window"), ("⌘C / ⌘V", "Copy / Paste"), ("⌘← / ⌘→", "Line start / end"), ("⌘,", "Control Center"), ("⌘L", "Lock screen"), ("⌘⇧3", "Screenshot"), ("⌘Space", "EN / TH layout")] {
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

    left.append(&lock_card);
    left.append(&bt_card);
    right.append(&sec_card);
    right.append(&kb_card);
    cols.append(&left);
    cols.append(&right);
    cols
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
        let w10 = rewrite_autostart_idle(&w5, Some(600));
        assert_eq!(parse_autolock_secs(&w10), Some(600));
        assert!(!w10.contains("timeout 300"));
        let off = rewrite_autostart_idle(&w10, None);
        assert_eq!(parse_autolock_secs(&off), None);
        assert!(off.contains("myos-bar"));
    }

    #[test]
    fn parses_bt_devices_and_sorts_connected_first() {
        let all = "Device AA:BB:CC:11:22:33 AirPods Pro\nDevice DD:EE:FF:44:55:66 MX Master 3\n";
        let conn = "Device DD:EE:FF:44:55:66 MX Master 3\n";
        let list = parse_bt_devices(all, conn);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "MX Master 3");
        assert!(list[0].connected);
        assert_eq!(list[1].name, "AirPods Pro");
        assert!(!list[1].connected);
    }
}
