use crate::ops::{cmd_ok, cmd_out, home_dir};
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct OutputInfo {
    pub name: String,
    pub enabled: bool,
    pub w_mm: u32,
    pub h_mm: u32,
    pub w_px: u32,
    pub h_px: u32,
    pub scale: f64,
}

fn parse_dim_pair(s: &str) -> Option<(u32, u32)> {
    for tok in s.split_whitespace() {
        if let Some((a, b)) = tok.split_once('x')
            && let (Ok(w), Ok(h)) = (a.parse::<u32>(), b.parse::<u32>())
        {
            return Some((w, h));
        }
    }
    None
}

pub fn parse_outputs(raw: &str) -> Vec<OutputInfo> {
    let mut outputs = Vec::new();
    let mut cur: Option<OutputInfo> = None;
    for line in raw.lines() {
        if !line.is_empty() && !line.starts_with(char::is_whitespace) {
            if let Some(o) = cur.take() {
                outputs.push(o);
            }
            let name = line.split_whitespace().next().unwrap_or("").to_string();
            cur = Some(OutputInfo { name, enabled: false, w_mm: 0, h_mm: 0, w_px: 0, h_px: 0, scale: 1.0 });
            continue;
        }
        let Some(ref mut o) = cur else { continue };
        let s = line.trim();
        if s.starts_with("Enabled:") {
            o.enabled = s.to_ascii_lowercase().contains("yes");
        } else if s.starts_with("Physical size:") {
            if let Some((w, h)) = parse_dim_pair(s) {
                o.w_mm = w;
                o.h_mm = h;
            }
        } else if s.contains("current)") {
            if let Some((w, h)) = parse_dim_pair(s) {
                o.w_px = w;
                o.h_px = h;
            }
        } else if let Some(rest) = s.strip_prefix("Scale:")
            && let Ok(v) = rest.trim().parse::<f64>()
        {
            o.scale = v;
        }
    }
    if let Some(o) = cur {
        outputs.push(o);
    }
    outputs.into_iter().filter(|o| o.enabled).collect()
}

pub fn recommend_scale(w_px: u32, w_mm: u32) -> (f64, f64) {
    if w_px == 0 || w_mm == 0 {
        return (0.0, 1.0);
    }
    let ppi = f64::from(w_px) / (f64::from(w_mm) / 25.4);
    let rec = if ppi >= 190.0 { 2.0 } else if ppi >= 145.0 { 1.5 } else { 1.0 };
    (ppi, rec)
}

fn read_dmi(name: &str) -> String {
    fs::read_to_string(format!("/sys/class/dmi/id/{name}"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Unknown".to_string())
}

fn has_prefix_entry(dir: &str, prefix: &str) -> bool {
    fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(prefix))
}

pub fn run_hw_profile(args: &[String]) -> u8 {
    let dry = args.iter().any(|a| a == "--dry-run" || a == "--status");
    let vendor = read_dmi("sys_vendor");
    let product = read_dmi("product_name");
    let is_laptop = has_prefix_entry("/sys/class/power_supply", "BAT");
    let override_scale = fs::read_to_string(home_dir().join(".config/myos/hw-scale-override"))
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|&v| (0.5..=3.0).contains(&v));
    let outputs = parse_outputs(&cmd_out("wlr-randr", &[]));
    let mut actions: Vec<String> = Vec::new();

    for o in &outputs {
        let (_, mut target) = recommend_scale(o.w_px, o.w_mm);
        if let Some(ov) = override_scale {
            target = ov;
        }
        if (o.scale - target).abs() > 0.05 {
            actions.push(format!("scale {} {:.2}->{:.2}", o.name, o.scale, target));
            if !dry {
                let s = format!("{target:.2}");
                let _ = cmd_ok("wlr-randr", &["--output", &o.name, "--scale", &s]);
            }
        }
    }

    let mut bl_pct: Option<u32> = None;
    if has_prefix_entry("/sys/class/backlight", "") {
        let raw = cmd_out("brightnessctl", &["-m"]);
        if let Ok(pct) = raw.split(',').nth(3).unwrap_or("").trim().trim_end_matches('%').parse::<u32>() {
            bl_pct = Some(pct);
            if pct < 10 {
                actions.push(format!("backlight {pct}%->40%"));
                if !dry {
                    let _ = cmd_ok("brightnessctl", &["set", "40%"]);
                }
            }
        }
    }

    if dry {
        println!("Hardware : {vendor} — {product} ({})", if is_laptop { "Laptop" } else { "Desktop" });
        for o in &outputs {
            let (ppi, rec) = recommend_scale(o.w_px, o.w_mm);
            println!("Display  : {} {}x{} ({}x{}mm, {ppi:.1} PPI) cur={:.2} rec={rec:.2}", o.name, o.w_px, o.h_px, o.w_mm, o.h_mm, o.scale);
        }
        println!("Backlight: {}", bl_pct.map(|p| format!("{p}%")).unwrap_or_else(|| "none".into()));
        println!("Actions  : {}", if actions.is_empty() { "none (optimal)".into() } else { actions.join(", ") });
    } else {
        let rdir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let act = if actions.is_empty() { "none".into() } else { actions.join(",") };
        let line = format!("hw={vendor} {product} laptop={} outputs={} bl={:?}% actions=[{act}]\n", u8::from(is_laptop), outputs.len(), bl_pct);
        let _ = fs::write(Path::new(&rdir).join("minios-hw-profile.log"), line);
    }
    0
}

fn mode_octal(p: &Path) -> Option<u32> {
    fs::metadata(p).ok().map(|m| m.permissions().mode() & 0o777)
}

pub fn run_sec_check() -> u8 {
    let home = home_dir();
    let (mut pass, mut warn) = (0u32, 0u32);
    let mut check = |cond: bool, ok_msg: &str, warn_msg: &str| {
        if cond { println!("PASS  {ok_msg}"); pass += 1; } else { println!("WARN  {warn_msg}"); warn += 1; }
    };
    check(cmd_out("sudo", &["ufw", "status"]).contains("Status: active"), "ufw active", "ufw inactive");
    let ports: BTreeSet<String> = cmd_out("ss", &["-tlnH"])
        .lines()
        .filter_map(|l| l.split_whitespace().nth(3)?.rsplit(':').next().map(String::from))
        .collect();
    let ports_str: Vec<&str> = ports.iter().map(String::as_str).collect();
    check(ports_str == ["22"], "only port 22 listening", &format!("open tcp ports: {}", ports_str.join(" ")));
    let ssh_cfg = cmd_out("sudo", &["cat", "/etc/ssh/sshd_config.d/99-minios-hardening.conf"]);
    check(ssh_cfg.lines().any(|l| l.starts_with("PasswordAuthentication no")), "ssh key-only", "ssh password auth check");
    check(ssh_cfg.lines().any(|l| l.starts_with("PermitRootLogin no")), "ssh root disabled", "ssh root login check");
    check(mode_octal(&home.join(".ssh")) == Some(0o700), "~/.ssh perms 700", "~/.ssh perms != 700");
    check(!cmd_ok("sudo", &["test", "-f", "/etc/sudoers.d/90-popsuke-nopasswd"]), "no broad NOPASSWD", "sudo NOPASSWD: ALL present");
    check(cmd_ok("pgrep", &["-x", "swayidle"]), "swayidle auto-lock running", "swayidle auto-lock not running");
    check(cmd_ok("systemctl", &["is-enabled", "--quiet", "unattended-upgrades"]), "unattended-upgrades enabled", "unattended-upgrades disabled");
    check(fs::read_to_string("/sys/module/apparmor/parameters/enabled").unwrap_or_default().trim() == "Y", "AppArmor active", "AppArmor inactive");
    check(Path::new("/etc/NetworkManager/conf.d/50-minios-privacy.conf").is_file(), "Wi-Fi scan MAC privacy enabled", "Wi-Fi scan MAC privacy not installed");
    let priv_txt = fs::read_to_string(home.join(".config/myos/privacy.conf")).unwrap_or_default();
    check(!priv_txt.lines().any(|l| l.trim() == "vault_autolock=0"), "Vault auto-lock on screen lock", "Vault auto-lock disabled");
    let aikey = home.join(".config/myos/ai.key");
    if aikey.is_file() {
        check(mode_octal(&aikey) == Some(0o600), "ai.key perms 600", "ai.key perms != 600");
    } else {
        check(true, "ai.key absent (no key exposed)", "");
    }
    let bad_bk = fs::read_dir(home.join("Backups")).ok().into_iter().flatten().flatten().any(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        n.starts_with("minios-vault-") && n.ends_with(".tar.gz") && mode_octal(&e.path()) != Some(0o600)
    });
    check(!bad_bk, "Vault backups perms 600", "Vault backup perms != 600");
    check(Path::new("/etc/firefox-esr/minios-hdd.js").is_file(), "Firefox HDD RAM-cache profile active", "Firefox HDD profile missing");
    println!("Summary: {pass} PASS, {warn} WARN");
    0
}
