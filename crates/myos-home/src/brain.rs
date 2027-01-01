use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    AiCommand(String),
    CopyClip(String),
    ClearClip,
    Screenshot(bool),
    FocusMode(bool),
    FocusTimer(u16),
    SetScale(Option<u16>),
    ShowHelp,
    VaultBackup,
    ShowStatus,
    FocusWindow { app_id: String, title: String },
    RunMacro { name: String, steps: Vec<String> },
    AiNativeAction(String),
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

static CLIP_HISTORY: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

pub fn start_clipboard_watcher() {
    let lock = CLIP_HISTORY.get_or_init(|| Mutex::new(Vec::new()));
    let _ = lock;
    std::thread::spawn(|| loop {
        if let Ok(out) = Command::new("wl-paste").args(["--no-newline", "--type", "text/plain"]).output()
            && out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).into_owned();
                if !text.trim().is_empty() && text.len() <= 4096
                    && let Some(m) = CLIP_HISTORY.get()
                        && let Ok(mut hist) = m.lock()
                            && hist.first().map(|s| s.as_str()) != Some(text.as_str()) {
                                hist.retain(|s| s != &text);
                                hist.insert(0, text);
                                hist.truncate(8);
                            }
            }
        std::thread::sleep(Duration::from_secs(2));
    });
}


fn parse_toplevel_list(out: &str, filter: &str, max_hits: usize) -> Vec<BrainMatch> {
    let needle = filter.trim();
    let mut hits: Vec<(i32, BrainMatch)> = out.lines()
        .filter_map(|ln| ln.split_once(':'))
        .map(|(a, t)| (a.trim(), t.trim()))
        .filter(|(a, _)| !a.is_empty() && !matches!(*a, "myos-home" | "myos-bar" | "myos-launcher"))
        .filter_map(|(a, t)| {
            let preview: String = t.chars().take(36).collect();
            let lbl = if preview.is_empty() { format!("Window: {a}") } else { format!("Window: {preview} ({a})") };
            let s = if needle.is_empty() {
                crate::fuzzy::frecency_bonus(&lbl)
            } else {
                crate::fuzzy::score(needle, a).max(crate::fuzzy::score(needle, t))? + crate::fuzzy::frecency_bonus(&lbl)
            };
            Some((s, item(lbl, "object-select-symbolic", BrainAction::FocusWindow { app_id: a.to_string(), title: t.to_string() })))
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.label.cmp(&b.1.label)));
    hits.into_iter().take(max_hits).map(|(_, m)| m).collect()
}

pub fn search_windows(filter: &str, max_hits: usize) -> Vec<BrainMatch> {
    let out = myos_core::proc::cmd_out("wlrctl", &["toplevel", "list"]);
    parse_toplevel_list(&out, filter, max_hits)
}

pub fn search_clipboard(filter: &str, max_hits: usize) -> Vec<BrainMatch> {
    let needle = filter.trim().to_lowercase();
    let Some(m) = CLIP_HISTORY.get() else { return Vec::new(); };
    let Ok(hist) = m.lock() else { return Vec::new(); };
    hist.iter()
        .filter(|s| needle.is_empty() || s.to_lowercase().contains(&needle))
        .take(max_hits)
        .map(|s| {
            let preview: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(46).collect();
            item(format!("Clip: {preview}"), "edit-find-symbolic", BrainAction::CopyClip(s.clone()))
        })
        .collect()
}

pub fn parse_command(raw: &str) -> Option<BrainMatch> {
    let q = raw.trim();
    if let Some(rest) = q.strip_prefix("do ").or_else(|| q.strip_prefix("DO ")) {
        let task = rest.trim();
        if !task.is_empty() {
            return Some(item(format!("AI Actions: {task}"), "object-select-symbolic", BrainAction::AiNativeAction(task.to_string())));
        }
    }
    if let Some(rest) = q.strip_prefix('!') {
        let prompt = rest.trim();
        if !prompt.is_empty() {
            return Some(item(format!("AI Command: {prompt}"), "utilities-terminal-symbolic", BrainAction::AiCommand(prompt.to_string())));
        }
    }
    if let Some(rest) = q.strip_prefix('?') {
        let prompt = rest.trim();
        if prompt.eq_ignore_ascii_case("cmds") || prompt.eq_ignore_ascii_case("help") {
            return Some(item("Spotlight Commands & Shortcuts", "search-symbolic", BrainAction::ShowHelp));
        }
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
        ("vol" | "volume" | "เสียง", Some(n), None) => {
            let v: u8 = n.trim_end_matches('%').parse().ok()?;
            if v <= 100 { Some(item(format!("Set Volume to {v}%"), "audio-volume-high-symbolic", BrainAction::SetVolume(v))) } else { None }
        }
        ("mute" | "unmute" | "ปิดเสียง" | "เปิดเสียง", None, None) => Some(item("Toggle Mute", "audio-volume-muted-symbolic", BrainAction::ToggleMute)),
        ("bright" | "brightness" | "แสง" | "ความสว่าง", Some(n), None) => {
            let v: u8 = n.trim_end_matches('%').parse().ok()?;
            if (5..=100).contains(&v) { Some(item(format!("Set Brightness to {v}%"), "display-brightness-symbolic", BrainAction::SetBrightness(v))) } else { None }
        }
        ("night" | "nightshift", Some("on"), None) | ("โหมดกลางคืน", None | Some("เปิด"), None) => Some(item("Enable Night Shift (4200K)", "weather-clear-night-symbolic", BrainAction::NightShift(true))),
        ("night" | "nightshift", Some("off"), None) | ("ปิดโหมดกลางคืน", None, None) | ("โหมดกลางคืน", Some("ปิด"), None) => Some(item("Disable Night Shift", "weather-clear-symbolic", BrainAction::NightShift(false))),
        ("sleep" | "suspend" | "พักเครื่อง", None, None) => Some(item("Sleep (Suspend)", "sleep-symbolic", BrainAction::Power(PowerKind::Suspend))),
        ("reboot" | "restart" | "รีสตาร์ท", None, None) => Some(item("Restart Computer", "reboot-symbolic", BrainAction::Power(PowerKind::Reboot))),
        ("shutdown" | "poweroff" | "ปิดเครื่อง", None, None) => Some(item("Shut Down Computer", "system-shutdown-symbolic", BrainAction::Power(PowerKind::PowerOff))),
        ("shot" | "screenshot" | "แคปจอ", None | Some("area"), None) => Some(item("Screenshot Area -> Clipboard", "edit-find-symbolic", BrainAction::Screenshot(false))),
        ("shot" | "screenshot", Some("full"), None) | ("แคปทั้งจอ", None, None) => Some(item("Screenshot Full Screen -> Clipboard", "edit-find-symbolic", BrainAction::Screenshot(true))),
        ("focus", Some("on"), None) | ("dnd", None | Some("on"), None) | ("โฟกัส", None | Some("เปิด"), None) => Some(item("Enable Focus Mode (Mute Notifications)", "weather-clear-night-symbolic", BrainAction::FocusMode(true))),
        ("focus" | "dnd", Some("off" | "stop"), None) | ("หยุดโฟกัส" | "ปิดโฟกัส", None, None) | ("โฟกัส", Some("ปิด" | "หยุด"), None) => Some(item("Stop Focus Mode / Timer (Restore Notifications)", "weather-clear-symbolic", BrainAction::FocusMode(false))),
        ("focus" | "โฟกัส", Some(n), None | Some("นาที")) => {
            let mins: u16 = n.trim_end_matches('m').parse().ok()?;
            if (1..=240).contains(&mins) {
                Some(item(format!("Focus Timer {mins}m (DND on)"), "weather-clear-night-symbolic", BrainAction::FocusTimer(mins)))
            } else { None }
        }
        ("scale", Some("auto" | "reset"), None) => Some(item("Display Scale Auto (HiDPI Profile)", "display-brightness-symbolic", BrainAction::SetScale(None))),
        ("scale", Some(v), None) => {
            let pct = match v.trim_end_matches('x') {
                "1" | "1.0" | "100%" => 100,
                "1.25" | "125%" => 125,
                "1.5" | "150%" => 150,
                "1.75" | "175%" => 175,
                "2" | "2.0" | "200%" => 200,
                _ => return None,
            };
            Some(item(format!("Set Display Scale to {:.2}x", f32::from(pct) / 100.0), "display-brightness-symbolic", BrainAction::SetScale(Some(pct))))
        }
        ("sys" | "status" | "info" | "ip" | "สถานะ" | "ไอพี", None, None) => Some(item("System Status (RAM · Battery · IP · Vault)", "search-symbolic", BrainAction::ShowStatus)),
        ("help" | "cmds" | "?cmds" | "?" | "ช่วยเหลือ" | "คำสั่ง", None, None) => Some(item("Spotlight Commands & Shortcuts", "search-symbolic", BrainAction::ShowHelp)),
        ("vault", Some("backup"), None) | ("backup", Some("vault"), None) | ("สำรอง" | "แบ็คอัพ", Some("vault"), None) => Some(item("Backup Encrypted Vault -> ~/Backups", "lock-symbolic", BrainAction::VaultBackup)),
        ("clip", Some("clear"), None) => Some(item("Clear Clipboard History", "edit-delete-symbolic", BrainAction::ClearClip)),
        _ => crate::macros::lookup(q).map(|(name, steps)| {
            let summary = steps.join(" · ");
            item(format!("Macro: {name} ({summary})"), "object-select-symbolic", BrainAction::RunMacro { name, steps })
        }),
    }
}

struct CachedEntry { name_lower: String, label: String, is_dir: bool, mtime_secs: u64, path: PathBuf }
struct FileCache { updated: Instant, entries: Vec<CachedEntry> }
static FILE_CACHE: OnceLock<Mutex<Option<FileCache>>> = OnceLock::new();

fn build_file_cache(home: &Path) -> Vec<CachedEntry> {
    let mut entries = Vec::new();
    let mut stack: Vec<(PathBuf, u8)> = SEARCH_SUBDIRS.iter().rev().map(|d| home.join(d)).filter(|p| p.is_dir()).map(|p| (p, 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        if entries.len() >= MAX_SCAN { break; }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue; };
        for entry in rd.flatten() {
            if entries.len() >= MAX_SCAN { break; }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') { continue; }
            let path = entry.path();
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if is_dir && SKIP_DIRS.contains(&name.as_str()) { continue; }
            let rel = path.strip_prefix(home).map(|p| format!("~/{}", p.display())).unwrap_or_else(|_| path.display().to_string());
            let mtime_secs = entry.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            entries.push(CachedEntry { name_lower: name.to_lowercase(), label: format!("{name}  —  {rel}"), is_dir, mtime_secs, path: path.clone() });
            if is_dir && depth < 3 { stack.push((path, depth + 1)); }
        }
    }
    entries
}

static FILE_CACHE_REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn warm_file_cache_bg() {
    use std::sync::atomic::Ordering;
    if FILE_CACHE_REFRESHING.swap(true, Ordering::AcqRel) { return; }
    std::thread::spawn(|| {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let entries = build_file_cache(&home);
            let lock = FILE_CACHE.get_or_init(|| Mutex::new(None));
            if let Ok(mut g) = lock.lock() {
                *g = Some(FileCache { updated: Instant::now(), entries });
            }
        }
        FILE_CACHE_REFRESHING.store(false, Ordering::Release);
    });
}

pub fn search_files(raw: &str, max_hits: usize) -> Vec<BrainMatch> {
    let needle = raw.trim().to_lowercase();
    if needle.is_empty() || max_hits == 0 { return Vec::new(); }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new(); };
    let lock = FILE_CACHE.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = lock.lock() else { return Vec::new(); };
    let stale = guard.as_ref().is_none_or(|c| c.updated.elapsed() > Duration::from_secs(90));
    if guard.is_none() {
        *guard = Some(FileCache { updated: Instant::now(), entries: build_file_cache(&home) });
    } else if stale {
        warm_file_cache_bg();
    }
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let ext_mode = needle.starts_with('.') && needle.len() >= 2;
    guard.as_ref().map(|c| {
        let mut hits: Vec<(i32, u64, &CachedEntry)> = c.entries.iter()
            .filter_map(|e| {
                let rec = if now_secs.saturating_sub(e.mtime_secs) <= 86_400 { 15 } else { 0 };
                let base = if ext_mode {
                    if !e.is_dir && e.name_lower.ends_with(&needle) { Some(100) } else { None }
                } else {
                    crate::fuzzy::score(&needle, &e.name_lower)
                }?;
                Some((base + rec + crate::fuzzy::frecency_bonus(&e.label), e.mtime_secs, e))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)).then_with(|| a.2.name_lower.cmp(&b.2.name_lower)));
        hits.into_iter().take(max_hits)
            .map(|(_, _, e)| item(e.label.clone(), if e.is_dir { "folder" } else { "text-x-generic" }, BrainAction::OpenPath(e.path.clone())))
            .collect()
    }).unwrap_or_default()
}

#[cfg(test)]
fn search_files_in_roots(raw: &str, home: &Path, roots: &[PathBuf], max_hits: usize) -> Vec<BrainMatch> {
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
    spawn_detached_env("notify-send", &["-a", "Minos", "-t", "2200", title, body], None, &[]);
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
            spawn_detached_env("myos-term", &["-e", "bash", "-lc", &script], None, &[]);
        }
        BrainAction::OpenPath(path) => {
            let s = path.to_string_lossy().into_owned();
            if path.is_dir() { spawn_detached_env("pcmanfm", &[&s], None, &[("GSK_RENDERER", "cairo")]); }
            else { spawn_detached_env("xdg-open", &[&s], None, &[]); }
        }
        BrainAction::CopyClip(txt) => {
            spawn_detached_env("wl-copy", &["--", &txt], None, &[]);
            toast("Clipboard", "Copied item to clipboard");
        }
        BrainAction::ClearClip => {
            if let Some(m) = CLIP_HISTORY.get() && let Ok(mut h) = m.lock() { h.clear(); }
            let _ = Command::new("wl-copy").arg("--clear").status();
            toast("Clipboard", "History cleared");
        }
        BrainAction::Screenshot(full) => {
            std::thread::sleep(Duration::from_millis(260));
            let script = if full {
                "grim - | wl-copy -t image/png && notify-send -a Minos -t 2200 Screenshot 'Full screen copied to clipboard'"
            } else {
                r#"g=$(slurp) && [ -n "$g" ] && grim -g "$g" - | wl-copy -t image/png && notify-send -a Minos -t 2200 Screenshot 'Selection copied to clipboard'"#
            };
            spawn_detached_env("sh", &["-c", script], None, &[]);
        }
        BrainAction::FocusMode(on) => {
            if !on { let _ = std::fs::remove_file(myos_core::focus_timer_path()); }
            let flag = if on { "-a" } else { "-r" };
            let _ = Command::new("makoctl").args(["mode", flag, "do-not-disturb"]).status();
            if !on { toast("Focus Mode", "Notifications restored"); }
        }
        BrainAction::FocusTimer(mins) => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let until = now.saturating_add(u64::from(mins) * 60);
            let _ = std::fs::write(myos_core::focus_timer_path(), until.to_string());
            let _ = Command::new("makoctl").args(["mode", "-a", "do-not-disturb"]).status();
        }
        BrainAction::SetScale(opt) => {
            let home = std::env::var("HOME").unwrap_or_default();
            let cfg = PathBuf::from(&home).join(".config/myos");
            let ov = cfg.join("hw-scale-override");
            let msg = match opt {
                Some(pct) => {
                    let s = format!("{:.2}", f32::from(pct) / 100.0);
                    let _ = std::fs::create_dir_all(&cfg);
                    let _ = std::fs::write(&ov, format!("{s}\n"));
                    format!("Set to {s}x")
                }
                None => {
                    let _ = std::fs::remove_file(&ov);
                    "Auto HiDPI profile restored".to_string()
                }
            };
            let _ = Command::new("minios-hw-profile").status();
            toast("Display Scale", &msg);
        }
        BrainAction::FocusWindow { app_id, title } => {
            let ok = Command::new("wlrctl")
                .args(["toplevel", "focus", &format!("app_id:{app_id}"), &format!("title:{title}")])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                let _ = Command::new("wlrctl").args(["toplevel", "focus", &format!("app_id:{app_id}")]).status();
            }
        }
        BrainAction::VaultBackup => {
            match Command::new("minios-vault").arg("backup").output() {
                Ok(o) if o.status.success() => {
                    let msg = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    toast("Vault Backup", if msg.is_empty() { "Saved to ~/Backups" } else { &msg });
                }
                Ok(o) => {
                    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                    toast("Vault Backup Failed", if err.is_empty() { "Could not back up Vault" } else { &err });
                }
                Err(_) => toast("Vault Backup Failed", "minios-vault not found"),
            }
        }
        BrainAction::RunMacro { name, steps } => {
            for step in &steps {
                if let Some(m) = parse_command(step) {
                    execute(&m.action);
                    std::thread::sleep(Duration::from_millis(80));
                }
            }
            toast("Macro", &format!("Ran {name}"));
        }
        BrainAction::AskAi(_) | BrainAction::AiCommand(_) | BrainAction::AiNativeAction(_) | BrainAction::ShowHelp | BrainAction::ShowStatus => {}
    });
}

fn parse_grep_output(out: &str, home: &Path, max_hits: usize) -> Vec<BrainMatch> {
    out.lines()
        .filter_map(|ln| {
            let (p, rest) = ln.split_once(':')?;
            let (lineno, snippet) = rest.split_once(':')?;
            let path = PathBuf::from(p);
            let name = path.file_name()?.to_string_lossy();
            let rel = path.strip_prefix(home).map(|r| format!("~/{}", r.display())).unwrap_or_else(|_| p.to_string());
            let snip: String = snippet.trim().chars().take(34).collect();
            Some(item(format!("Grep: {name}:{lineno}  —  {snip} ({rel})"), "edit-find-symbolic", BrainAction::OpenPath(path)))
        })
        .take(max_hits)
        .collect()
}

pub fn search_content(raw: &str, max_hits: usize) -> Vec<BrainMatch> {
    let q = raw.trim();
    if q.len() < 2 || max_hits == 0 {
        return Vec::new();
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new(); };
    let roots: Vec<PathBuf> = ["Documents", "myos"].iter().map(|d| home.join(d)).filter(|p| p.is_dir()).collect();
    if roots.is_empty() {
        return Vec::new();
    }
    let mut cmd = Command::new("grep");
    cmd.args(["-rnI", "-m", "1", "--exclude-dir=.git", "--exclude-dir=target", "--exclude-dir=node_modules", "--exclude-dir=__pycache__", "--", q]);
    for r in &roots {
        cmd.arg(r);
    }
    let Ok(out) = cmd.output() else { return Vec::new(); };
    parse_grep_output(&String::from_utf8_lossy(&out.stdout), &home, max_hits)
}

pub fn run_ai_action(prompt: &str) -> (i32, String) {
    let bin = if Path::new("/usr/local/bin/minios-ai").exists() { "/usr/local/bin/minios-ai" } else { "minios-ai" };
    let full = crate::ai_ctx::expand_prompt(prompt);
    match Command::new(bin).args(["--action", &full]).output() {
        Ok(o) => {
            let code = o.status.code().unwrap_or(1);
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            (code, if !out.is_empty() { out } else { err })
        }
        Err(e) => (1, format!("Failed to launch minios-ai: {e}")),
    }
}

pub fn run_ai_cmd(prompt: &str) -> (i32, String) {
    let bin = if Path::new("/usr/local/bin/minios-ai").exists() { "/usr/local/bin/minios-ai" } else { "minios-ai" };
    let full = crate::ai_ctx::expand_prompt(prompt);
    match Command::new(bin).args(["--cmd", &full]).output() {
        Ok(o) => {
            let code = o.status.code().unwrap_or(1);
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            (code, if !out.is_empty() { out } else { err })
        }
        Err(e) => (1, format!("Failed to launch minios-ai: {e}")),
    }
}

pub fn run_ai_query(prompt: &str) -> (i32, String) {
    let bin = if Path::new("/usr/local/bin/minios-ai").exists() { "/usr/local/bin/minios-ai" } else { "minios-ai" };
    let full = crate::ai_ctx::build_query_with_history(prompt);
    match Command::new(bin).arg(&full).output() {
        Ok(o) => {
            let code = o.status.code().unwrap_or(1);
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if code == 0 && !out.is_empty() {
                crate::ai_ctx::record_turn(prompt, &out);
            }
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
        assert_eq!(parse_command("! disk usage").map(|m| m.action), Some(BrainAction::AiCommand("disk usage".into())));
        assert_eq!(parse_command("shot").map(|m| m.action), Some(BrainAction::Screenshot(false)));
        assert_eq!(parse_command("shot full").map(|m| m.action), Some(BrainAction::Screenshot(true)));
        assert_eq!(parse_command("focus on").map(|m| m.action), Some(BrainAction::FocusMode(true)));
        assert_eq!(parse_command("focus 25").map(|m| m.action), Some(BrainAction::FocusTimer(25)));
        assert_eq!(parse_command("focus 45m").map(|m| m.action), Some(BrainAction::FocusTimer(45)));
        assert_eq!(parse_command("focus 0").map(|m| m.action), None);
        assert_eq!(parse_command("focus stop").map(|m| m.action), Some(BrainAction::FocusMode(false)));
        assert_eq!(parse_command("clip clear").map(|m| m.action), Some(BrainAction::ClearClip));
        assert_eq!(parse_command("scale 1.5").map(|m| m.action), Some(BrainAction::SetScale(Some(150))));
        assert_eq!(parse_command("scale 2").map(|m| m.action), Some(BrainAction::SetScale(Some(200))));
        assert_eq!(parse_command("scale auto").map(|m| m.action), Some(BrainAction::SetScale(None)));
        assert_eq!(parse_command("scale 9").map(|m| m.action), None);
        assert_eq!(parse_command("help").map(|m| m.action), Some(BrainAction::ShowHelp));
        assert_eq!(parse_command("?cmds").map(|m| m.action), Some(BrainAction::ShowHelp));
        assert_eq!(parse_command("vault backup").map(|m| m.action), Some(BrainAction::VaultBackup));
        assert_eq!(parse_command("backup vault").map(|m| m.action), Some(BrainAction::VaultBackup));
        assert_eq!(parse_command("sys").map(|m| m.action), Some(BrainAction::ShowStatus));
        assert_eq!(parse_command("ip").map(|m| m.action), Some(BrainAction::ShowStatus));
    }
    #[test]
    fn parses_thai_natural_commands() {
        assert_eq!(parse_command("เสียง 40").map(|m| m.action), Some(BrainAction::SetVolume(40)));
        assert_eq!(parse_command("ปิดเสียง").map(|m| m.action), Some(BrainAction::ToggleMute));
        assert_eq!(parse_command("แสง 70").map(|m| m.action), Some(BrainAction::SetBrightness(70)));
        assert_eq!(parse_command("โฟกัส 25 นาที").map(|m| m.action), Some(BrainAction::FocusTimer(25)));
        assert_eq!(parse_command("แคปทั้งจอ").map(|m| m.action), Some(BrainAction::Screenshot(true)));
        assert_eq!(parse_command("สถานะ").map(|m| m.action), Some(BrainAction::ShowStatus));
    }

    #[test]
    fn parses_grep_output_safely() {
        let h = PathBuf::from("/home/u");
        let hits = parse_grep_output("/home/u/myos/README.md:12:Minos Wayland
", &h, 5);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].label.contains("README.md:12"));
    }

    #[test]
    fn parses_wlrctl_toplevels() {
        let sample = "myos-bar: bar\nfirefox-esr: Rust: Docs — Firefox\nfoot: popsuke@minios\n";
        let all = parse_toplevel_list(sample, "", 5);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].action, BrainAction::FocusWindow { app_id: "firefox-esr".into(), title: "Rust: Docs — Firefox".into() });
        let filtered = parse_toplevel_list(sample, "docs", 5);
        assert_eq!(filtered.len(), 1);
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
