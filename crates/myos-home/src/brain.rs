use std::path::{Path, PathBuf};
use std::process::Command;

use myos_core::power::{self, PowerAction};
use myos_core::proc::spawn_detached_env;
use myos_core::{audio, brightness, SystemRunner};

const SKIP_DIRS: &[&str] = &["target", "node_modules", "__pycache__", "dist", "build"];
const SEARCH_SUBDIRS: &[&str] = &["Desktop", "Documents", "Downloads", "Pictures", "myos"];
const MAX_SCAN: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerKind { Suspend, Reboot, PowerOff }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainAction {
    SetVolume(u8),
    ToggleMute,
    SetBrightness(u8),
    NightShift(bool),
    Power(PowerKind),
    RunTerminal(String),
    OpenPath(PathBuf),
    AskAi(String),
}

#[derive(Clone, Debug)]
pub struct BrainMatch {
    pub label: String,
    pub fallback_icon: &'static str,
    pub action: BrainAction,
}

fn item(label: impl Into<String>, icon: &'static str, action: BrainAction) -> BrainMatch {
    BrainMatch { label: label.into(), fallback_icon: icon, action }
}

pub fn parse_command(raw: &str) -> Option<BrainMatch> {
    let q = raw.trim();
    if let Some(rest) = q.strip_prefix('?') {
        let prompt = rest.trim();
        if !prompt.is_empty() {
            return Some(item(format!("Ask AI: {prompt}"), "search-symbolic", BrainAction::AskAi(prompt.to_string())));
        }
    }
    if let Some(rest) = q.strip_prefix('>') {
        let cmd = rest.trim();
        if !cmd.is_empty() {
            return Some(item(format!("Run in Terminal: {cmd}"), "utilities-terminal-symbolic", BrainAction::RunTerminal(cmd.to_string())));
        }
    }
    let lower = q.to_lowercase();
    let mut parts = lower.split_whitespace();
    let head = parts.next()?;
    let arg = parts.next();
    match (head, arg, parts.next()) {
        ("vol" | "volume", Some(n), None) => {
            let v: u8 = n.trim_end_matches('%').parse().ok()?;
            if v <= 100 { Some(item(format!("Set Volume to {v}%"), "audio-volume-high-symbolic", BrainAction::SetVolume(v))) } else { None }
        }
        ("mute" | "unmute", None, None) => Some(item("Toggle Mute", "audio-volume-muted-symbolic", BrainAction::ToggleMute)),
        ("bright" | "brightness", Some(n), None) => {
            let v: u8 = n.trim_end_matches('%').parse().ok()?;
            if (5..=100).contains(&v) { Some(item(format!("Set Brightness to {v}%"), "display-brightness-symbolic", BrainAction::SetBrightness(v))) } else { None }
        }
        ("night" | "nightshift", Some("on"), None) => Some(item("Enable Night Shift (4200K)", "weather-clear-night-symbolic", BrainAction::NightShift(true))),
        ("night" | "nightshift", Some("off"), None) => Some(item("Disable Night Shift", "weather-clear-symbolic", BrainAction::NightShift(false))),
        ("sleep" | "suspend", None, None) => Some(item("Sleep (Suspend)", "sleep-symbolic", BrainAction::Power(PowerKind::Suspend))),
        ("reboot" | "restart", None, None) => Some(item("Restart Computer", "reboot-symbolic", BrainAction::Power(PowerKind::Reboot))),
        ("shutdown" | "poweroff", None, None) => Some(item("Shut Down Computer", "system-shutdown-symbolic", BrainAction::Power(PowerKind::PowerOff))),
        _ => None,
    }
}

pub fn search_files(raw: &str, max_hits: usize) -> Vec<BrainMatch> {
    if max_hits == 0 { return Vec::new(); }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new(); };
    let roots: Vec<PathBuf> = SEARCH_SUBDIRS.iter().map(|d| home.join(d)).filter(|p| p.is_dir()).collect();
    search_files_in_roots(raw, &home, &roots, max_hits)
}

pub fn search_files_in_roots(raw: &str, home: &Path, roots: &[PathBuf], max_hits: usize) -> Vec<BrainMatch> {
    let needle = raw.trim().to_lowercase();
    if needle.is_empty() || max_hits == 0 { return Vec::new(); }
    let mut hits = Vec::new();
    let mut scanned = 0usize;
    let mut stack: Vec<(PathBuf, u8)> = roots.iter().rev().map(|p| (p.clone(), 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        if hits.len() >= max_hits || scanned >= MAX_SCAN { break; }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue; };
        for entry in rd.flatten() {
            scanned += 1;
            if scanned >= MAX_SCAN || hits.len() >= max_hits { break; }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') { continue; }
            let path = entry.path();
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if is_dir && SKIP_DIRS.contains(&name.as_str()) { continue; }
            if name.to_lowercase().contains(&needle) {
                let rel = path.strip_prefix(home).map(|p| format!("~/{}", p.display())).unwrap_or_else(|_| path.display().to_string());
                let icon = if is_dir { "folder" } else { "text-x-generic" };
                hits.push(item(format!("{name}  —  {rel}"), icon, BrainAction::OpenPath(path.clone())));
            }
            if is_dir && depth < 3 { stack.push((path, depth + 1)); }
        }
    }
    hits
}

fn toast(title: &str, body: &str) {
    spawn_detached_env("notify-send", &["-a", "MiniOS", "-t", "2200", title, body], None, &[]);
}

pub fn execute(action: &BrainAction) {
    let act = action.clone();
    std::thread::spawn(move || match act {
        BrainAction::SetVolume(v) => { if audio::set_volume(&SystemRunner, v).is_ok() { toast("Volume", &format!("Set to {v}%")); } }
        BrainAction::ToggleMute => { if audio::toggle_mute(&SystemRunner).is_ok() { toast("Audio", "Toggled mute"); } }
        BrainAction::SetBrightness(v) => { if brightness::set_percent(&SystemRunner, v).is_ok() { toast("Brightness", &format!("Set to {v}%")); } }
        BrainAction::NightShift(true) => {
            let _ = Command::new("pkill").args(["-x", "wlsunset"]).status();
            spawn_detached_env("wlsunset", &["-T", "4200", "-t", "4199"], None, &[]);
            toast("Night Shift", "Enabled (4200K)");
        }
        BrainAction::NightShift(false) => { let _ = Command::new("pkill").args(["-x", "wlsunset"]).status(); toast("Night Shift", "Disabled"); }
        BrainAction::Power(k) => {
            let pa = match k { PowerKind::Suspend => PowerAction::Suspend, PowerKind::Reboot => PowerAction::Reboot, PowerKind::PowerOff => PowerAction::PowerOff };
            let _ = power::execute(&SystemRunner, pa);
        }
        BrainAction::RunTerminal(cmd) => {
            let script = format!("{cmd}; printf '\\n[Done — press Enter]'; read -r _");
            spawn_detached_env("foot", &["-e", "bash", "-lc", &script], None, &[]);
        }
        BrainAction::OpenPath(path) => {
            let s = path.to_string_lossy().into_owned();
            if path.is_dir() { spawn_detached_env("pcmanfm", &[&s], None, &[("GSK_RENDERER", "cairo")]); }
            else { spawn_detached_env("xdg-open", &[&s], None, &[]); }
        }
        BrainAction::AskAi(_) => {}
    });
}

pub fn run_ai_query(prompt: &str) -> (i32, String) {
    let bin = if Path::new("/usr/local/bin/minios-ai").exists() { "/usr/local/bin/minios-ai" } else { "minios-ai" };
    match Command::new(bin).arg(prompt).output() {
        Ok(o) => {
            let code = o.status.code().unwrap_or(1);
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            (code, if !out.is_empty() { out } else { err })
        }
        Err(e) => (1, format!("Failed to launch minios-ai: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_system_and_terminal_commands() {
        assert_eq!(parse_command("vol 65").map(|m| m.action), Some(BrainAction::SetVolume(65)));
        assert_eq!(parse_command("bright 80%").map(|m| m.action), Some(BrainAction::SetBrightness(80)));
        assert_eq!(parse_command("bright 2").map(|m| m.action), None);
        assert_eq!(parse_command("mute").map(|m| m.action), Some(BrainAction::ToggleMute));
        assert_eq!(parse_command("night on").map(|m| m.action), Some(BrainAction::NightShift(true)));
        assert_eq!(parse_command("reboot").map(|m| m.action), Some(BrainAction::Power(PowerKind::Reboot)));
        assert_eq!(parse_command("> htop").map(|m| m.action), Some(BrainAction::RunTerminal("htop".into())));
        assert_eq!(parse_command("? hi").map(|m| m.action), Some(BrainAction::AskAi("hi".into())));
    }
    #[test]
    fn searches_files_skipping_hidden_and_target() {
        let base = std::env::temp_dir().join("minios_brain_test");
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::create_dir_all(base.join("Documents"));
        let _ = std::fs::create_dir_all(base.join("Documents/target"));
        let _ = std::fs::write(base.join("Documents/notes_v2.md"), "ok");
        let _ = std::fs::write(base.join("Documents/target/notes_v2.md"), "skip");
        let hits = search_files_in_roots("notes_v2", &base, &[base.join("Documents")], 5);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].label.contains("notes_v2.md"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
