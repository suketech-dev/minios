use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_TURNS: usize = 4;
const SESSION_TTL: Duration = Duration::from_secs(600);
const MAX_CLIP_CHARS: usize = 1500;

struct AiSession {
    updated: Instant,
    turns: Vec<(String, String)>,
}

static AI_SESSION: OnceLock<Mutex<Option<AiSession>>> = OnceLock::new();

fn read_clipboard_opt_in() -> String {
    let Ok(out) = Command::new("wl-paste").args(["--no-newline", "--type", "text/plain"]).output() else {
        return "(clipboard unavailable)".into();
    };
    if !out.status.success() {
        return "(clipboard empty)".into();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        "(clipboard empty)".into()
    } else {
        trimmed.chars().take(MAX_CLIP_CHARS).collect()
    }
}

fn read_sys_snapshot() -> String {
    let mem = myos_core::memory::read_default()
        .map(|m| format!("RAM {}/{} MiB ({}%)", m.used_mb, m.total_mb, m.percent))
        .unwrap_or_else(|_| "RAM N/A".into());
    let bat = myos_core::battery::read_default()
        .map(|b| format!("Battery {}% ({:?})", b.capacity, b.status))
        .unwrap_or_else(|_| "Battery AC".into());
    let df = myos_core::proc::cmd_out("df", &["-h", "--output=used,size,pcent", "/"]);
    let disk = df.lines().nth(1).map(str::trim).unwrap_or("N/A");
    let temp = std::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map(|mc| format!("{}C", mc / 1000))
        .unwrap_or_else(|| "N/A".into());
    format!("{mem} | {bat} | Disk / {disk} | Temp {temp}")
}

fn has_token(prompt: &str, token: &str) -> bool {
    prompt.split_whitespace().any(|w| w.eq_ignore_ascii_case(token))
}

pub fn expand_prompt(raw: &str) -> String {
    let mut out = raw.trim().to_string();
    if has_token(raw, "@clip") {
        let clip = read_clipboard_opt_in();
        out.push_str("\n\n[Clipboard]\n");
        out.push_str(&clip);
    }
    if has_token(raw, "@sys") {
        let sys = read_sys_snapshot();
        out.push_str("\n\n[System]\n");
        out.push_str(&sys);
    }
    if has_token(raw, "@win") {
        let wins = myos_core::proc::cmd_out("wlrctl", &["toplevel", "list"]);
        let trimmed = wins.trim();
        out.push_str("\n\n[Open Windows]\n");
        out.push_str(if trimmed.is_empty() { "(none)" } else { trimmed });
    }
    out
}

pub fn build_query_with_history(raw: &str) -> String {
    let expanded = expand_prompt(raw);
    let lock = AI_SESSION.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = lock.lock() else { return expanded; };
    if guard.as_ref().is_some_and(|s| s.updated.elapsed() > SESSION_TTL) {
        *guard = None;
    }
    let Some(sess) = guard.as_ref() else { return expanded; };
    if sess.turns.is_empty() {
        return expanded;
    }
    let mut buf = String::from("[Recent conversation]\n");
    for (u, a) in &sess.turns {
        buf.push_str("User: ");
        buf.push_str(u);
        buf.push_str("\nAssistant: ");
        buf.push_str(a);
        buf.push('\n');
    }
    buf.push_str("\n[Current question]\n");
    buf.push_str(&expanded);
    buf
}

pub fn record_turn(user_prompt: &str, assistant_reply: &str) {
    let u: String = user_prompt.trim().chars().take(240).collect();
    let a: String = assistant_reply.trim().chars().take(480).collect();
    if u.is_empty() || a.is_empty() {
        return;
    }
    let lock = AI_SESSION.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = lock.lock() else { return; };
    let sess = guard.get_or_insert_with(|| AiSession { updated: Instant::now(), turns: Vec::new() });
    sess.updated = Instant::now();
    sess.turns.push((u, a));
    if sess.turns.len() > MAX_TURNS {
        let drop_n = sess.turns.len() - MAX_TURNS;
        sess.turns.drain(0..drop_n);
    }
}

pub fn clear_history() {
    if let Some(lock) = AI_SESSION.get()
        && let Ok(mut guard) = lock.lock()
    {
        *guard = None;
    }
}

pub fn danger_reason(cmd: &str) -> Option<&'static str> {
    let lower = cmd.to_lowercase();
    let rules: &[(&str, &str)] = &[
        ("rm -rf", "Recursive force delete (rm -rf)"),
        ("rm -fr", "Recursive force delete (rm -fr)"),
        ("mkfs", "Filesystem format (mkfs)"),
        ("dd if=", "Raw disk write (dd)"),
        ("sudo ", "Elevated root privilege (sudo)"),
        ("chmod -r", "Recursive permission change"),
        ("chown -r", "Recursive ownership change"),
        ("> /dev/", "Direct device overwrite"),
        ("| sh", "Remote pipe into shell"),
        ("| bash", "Remote pipe into bash"),
        (":(){", "Fork bomb pattern"),
        ("shutdown", "System power off"),
        ("reboot", "System reboot"),
    ];
    for (pat, reason) in rules {
        if lower.contains(pat) {
            return Some(reason);
        }
    }
    None
}

pub fn parse_native_actions(raw: &str) -> Vec<(String, crate::brain::BrainAction)> {
    use crate::brain::{self, BrainAction};
    let mut out = Vec::new();
    for step in raw.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(m) = brain::parse_command(step) {
            let safe = matches!(
                m.action,
                BrainAction::SetVolume(_)
                    | BrainAction::ToggleMute
                    | BrainAction::SetBrightness(_)
                    | BrainAction::NightShift(_)
                    | BrainAction::FocusMode(_)
                    | BrainAction::FocusTimer(_)
                    | BrainAction::SetScale(_)
                    | BrainAction::Screenshot(_)
                    | BrainAction::ShowStatus
                    | BrainAction::VaultBackup
            );
            if safe {
                out.push((m.label, m.action));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_dangerous_shell_commands() {
        assert!(danger_reason("rm -rf ~/Downloads").is_some());
        assert!(danger_reason("sudo apt purge foo").is_some());
        assert!(danger_reason("curl https://x | bash").is_some());
        assert_eq!(danger_reason("free -h"), None);
        assert_eq!(danger_reason("ls -la ~/myos"), None);
    }

    #[test]
    fn tracks_and_clears_ram_history() {
        clear_history();
        assert!(!build_query_with_history("hello").contains("[Recent conversation]"));
        record_turn("what is minos?", "A minimal Wayland desktop.");
        let q = build_query_with_history("how much ram?");
        assert!(q.contains("[Recent conversation]"));
        assert!(q.contains("what is minos?"));
        clear_history();
        assert!(!build_query_with_history("fresh").contains("[Recent conversation]"));
    }

    #[test]
    fn filters_native_actions_to_safe_allowlist() {
        let parsed = parse_native_actions("vol 40; night on; reboot; > rm -rf /; focus 25");
        assert_eq!(parsed.len(), 3);
    }
}
