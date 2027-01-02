use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

use crate::{brain, calc, convert, fuzzy, spawn_detached};

const MAX_RESULTS: usize = 6;

#[derive(Clone)]
pub(crate) enum SearchAction {
    App(&'static str, &'static str, &'static [&'static str]),
    Command(&'static [&'static str]),
    CopyText(String),
    Brain(brain::BrainAction),
    WebSearch(String),
}

#[derive(Clone)]
pub(crate) struct SearchItem {
    pub(crate) label: String,
    pub(crate) icon_file: &'static str,
    pub(crate) fallback_icon: &'static str,
    pub(crate) action: SearchAction,
}

pub(crate) struct AppDef {
    pub(crate) name: &'static str,
    pub(crate) keywords: &'static [&'static str],
    pub(crate) icon_file: &'static str,
    pub(crate) fallback_icon: &'static str,
    pub(crate) action: fn() -> SearchAction,
}

pub(crate) const APPS: &[AppDef] = &[
    AppDef {
        name: "Terminal",
        keywords: &["terminal", "term", "myos-term", "foot", "shell", "bash", "cmd", "เทอร์มินัล"],
        icon_file: "terminal.svg",
        fallback_icon: "utilities-terminal-symbolic",
        action: || SearchAction::App("1", "dev.minos.Term", &["myos-term"]),
    },
    AppDef {
        name: "Firefox",
        keywords: &["firefox", "browser", "web", "internet", "เว็บ", "เบราว์เซอร์"],
        icon_file: "browser.svg",
        fallback_icon: "web-browser-symbolic",
        action: || SearchAction::App("2", "firefox-esr", &["firefox-esr"]),
    },
    AppDef {
        name: "Files",
        keywords: &["files", "file", "pcmanfm", "folder", "finder", "ไฟล์", "โฟลเดอร์"],
        icon_file: "files.svg",
        fallback_icon: "system-file-manager-symbolic",
        action: || SearchAction::App("3", "dev.minios.files", &["myos-files"]),
    },
    AppDef {
        name: "Minos Code",
        keywords: &["minos code", "minios code", "myos-code", "code", "editor", "ide", "vscode", "โค้ด"],
        icon_file: "code.svg",
        fallback_icon: "text-editor-symbolic",
        action: || SearchAction::Command(&["myos-code"]),
    },
    AppDef {
        name: "Minos Notes",
        keywords: &["minos notes", "minios notes", "myos-notes", "notes", "note", "notion", "markdown", "md", "โน้ต", "บันทึก"],
        icon_file: "notes.svg",
        fallback_icon: "accessories-text-editor-symbolic",
        action: || SearchAction::Command(&["myos-notes"]),
    },
    AppDef {
        name: "System Settings",
        keywords: &["settings", "system", "preferences", "config", "display", "sound", "wifi", "bluetooth", "touchpad", "ตั้งค่า"],
        icon_file: "settings.svg",
        fallback_icon: "emblem-system-symbolic",
        action: || SearchAction::Command(&["myos-settings"]),
    },
    AppDef {
        name: "Open Vault",
        keywords: &["vault", "unlock", "encrypted", "secret", "privacy", "ตู้เซฟ"],
        icon_file: "vault.svg",
        fallback_icon: "changes-prevent-symbolic",
        action: || SearchAction::Command(&["myos-term", "-e", "minios-vault", "open"]),
    },
    AppDef {
        name: "Lock Vault",
        keywords: &["vault", "lock", "close"],
        icon_file: "vault.svg",
        fallback_icon: "lock-symbolic",
        action: || SearchAction::Command(&["minios-vault", "lock"]),
    },
    AppDef {
        name: "Lock Screen",
        keywords: &["lock", "gtklock", "sleep", "ล็อกจอ"],
        icon_file: "",
        fallback_icon: "lock-symbolic",
        action: || SearchAction::Command(&["minios-lock"]),
    },
];


pub(crate) fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

pub(crate) fn match_rank(app: &AppDef, query: &str) -> Option<i32> {
    let name_score = fuzzy::score(query, app.name).map(|s| s + 40);
    let kw_score = if query.chars().count() >= 2 {
        app.keywords.iter().filter_map(|k| fuzzy::score(query, k)).max()
    } else {
        None
    };
    name_score.max(kw_score).map(|s| s + fuzzy::frecency_bonus(app.name))
}

pub(crate) fn looks_like_ai_question(q: &str) -> bool {
    let t = q.trim();
    if t.len() < 4 || t.starts_with("http://") || t.starts_with("https://") {
        return false;
    }
    if t.split_whitespace().any(|w| w.eq_ignore_ascii_case("@clip") || w.eq_ignore_ascii_case("@sys") || w.eq_ignore_ascii_case("@win")) {
        return true;
    }
    if t.ends_with('?') {
        return true;
    }
    let lower = t.to_lowercase();
    let mut words = lower.split_whitespace();
    let Some(first) = words.next() else { return false; };
    let has_more = words.next().is_some();
    const TH_STARTS: &[&str] = &["ทำไม", "ยังไง", "อะไร", "แปล", "สรุป", "อธิบาย", "เปรียบเทียบ", "ช่วย"];
    if TH_STARTS.iter().any(|p| lower.starts_with(p)) {
        return t.chars().count() >= 5;
    }
    has_more && matches!(first, "how" | "what" | "why" | "when" | "where" | "who" | "explain" | "compare" | "translate" | "summarize")
}

pub(crate) fn build_results(raw: &str) -> Vec<SearchItem> {
    let q = raw.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let lower = q.to_lowercase();
    let mut scored: Vec<(i32, &AppDef)> = APPS
        .iter()
        .filter_map(|app| match_rank(app, &lower).map(|r| (r, app)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(b.1.name)));

    let mut items: Vec<SearchItem> = Vec::new();
    let to_item = |m: brain::BrainMatch| SearchItem {
        label: m.label, icon_file: "", fallback_icon: m.fallback_icon, action: SearchAction::Brain(m.action),
    };
    if let Some(m) = brain::parse_command(q) {
        items.push(to_item(m));
    }
    if q.starts_with('!') {
        let fq = q.trim_start_matches('!').trim();
        let wq = if fq.is_empty() { q } else { fq };
        items.push(SearchItem { label: format!("Search the web for \"{wq}\""), icon_file: "browser.svg", fallback_icon: "system-search-symbolic", action: SearchAction::WebSearch(wq.to_string()) });
        return items;
    }
    if q.starts_with('?') {
        let fq = q.trim_start_matches('?').trim();
        let wq = if fq.is_empty() { q } else { fq };
        items.push(SearchItem { label: format!("Search the web for \"{wq}\""), icon_file: "browser.svg", fallback_icon: "system-search-symbolic", action: SearchAction::WebSearch(wq.to_string()) });
        return items;
    }
    if q.starts_with('>') {
        items.push(SearchItem { label: format!("Search the web for \"{q}\""), icon_file: "browser.svg", fallback_icon: "system-search-symbolic", action: SearchAction::WebSearch(q.to_string()) });
        return items;
    }
    if lower == "w" || lower.starts_with("w ") || lower == "win" || lower.starts_with("win ") {
        let wq = if lower.starts_with("win") { q.get(3..) } else { q.get(1..) }.unwrap_or("").trim();
        items.extend(brain::search_windows(wq, MAX_RESULTS).into_iter().map(to_item));
        return items;
    }
    if lower == "clip" || lower.starts_with("clip ") {
        let cq = q.get(4..).unwrap_or("").trim();
        if !cq.eq_ignore_ascii_case("clear") {
            items.extend(brain::search_clipboard(cq, MAX_RESULTS.saturating_sub(1)).into_iter().map(to_item));
            if items.is_empty() {
                items.push(SearchItem { label: "Clipboard history is empty".to_string(), icon_file: "", fallback_icon: "edit-find-symbolic", action: SearchAction::Brain(brain::BrainAction::ClearClip) });
            }
        }
        return items;
    }
    if q.starts_with("do ") || q.starts_with("DO ") {
        return items;
    }
    if let Some(gq) = q.strip_prefix("g ").or_else(|| q.strip_prefix("grep ")) {
        items.extend(brain::search_content(gq, MAX_RESULTS).into_iter().map(to_item));
        return items;
    }
    if let Some(fq) = q.strip_prefix("f ").or_else(|| q.strip_prefix("file ")) {
        items.extend(brain::search_files(fq, MAX_RESULTS.saturating_sub(1)).into_iter().map(to_item));
        items.push(SearchItem { label: format!("Search the web for \"{q}\""), icon_file: "browser.svg", fallback_icon: "system-search-symbolic", action: SearchAction::WebSearch(q.to_string()) });
        return items;
    }
    if let Some(ans) = calc::eval_expr(q) {
        items.push(SearchItem { label: format!("= {ans}  (Enter to copy)"), icon_file: "", fallback_icon: "object-select-symbolic", action: SearchAction::CopyText(ans) });
    } else if let Some(hit) = convert::eval_convert(q) {
        items.push(SearchItem { label: format!("= {}  (Enter to copy)", hit.display), icon_file: "", fallback_icon: "object-select-symbolic", action: SearchAction::CopyText(hit.copy_value) });
    }
    let rem = MAX_RESULTS.saturating_sub(1 + items.len());
    items.extend(scored.into_iter().take(rem).map(|(_, app)| SearchItem {
        label: app.name.to_string(), icon_file: app.icon_file, fallback_icon: app.fallback_icon, action: (app.action)(),
    }));
    if q.chars().count() >= 3 && items.len() + 1 < MAX_RESULTS {
        let left = MAX_RESULTS.saturating_sub(1 + items.len());
        items.extend(brain::search_files(q, left).into_iter().map(to_item));
    }

    if items.is_empty() && looks_like_ai_question(q) {
        items.push(SearchItem {
            label: format!("Ask AI: {q}"),
            icon_file: "",
            fallback_icon: "search-symbolic",
            action: SearchAction::Brain(brain::BrainAction::AskAi(q.to_string())),
        });
    }
    items.push(SearchItem {
        label: format!("Search the web for \"{q}\""),
        icon_file: "browser.svg",
        fallback_icon: "system-search-symbolic",
        action: SearchAction::WebSearch(q.to_string()),
    });

    items
}

pub(crate) fn run_action(action: &SearchAction) {
    match action {
        SearchAction::App(ws, app_id, cmd) => {
            if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
                let helper = home.join(".local/bin/minios-ws");
                if helper.exists() {
                    let mut args = vec![*ws, *app_id];
                    args.extend_from_slice(cmd);
                    spawn_detached(&helper.to_string_lossy(), &args);
                    return;
                }
            }
            if std::env::var_os("SWAYSOCK").is_some() { let _ = Command::new("swaymsg").args(["workspace", "number", ws]).status(); }
            spawn_detached(cmd[0], &cmd[1..]);
        }
        SearchAction::Command(cmd) => {
            if let Some((prog, rest)) = cmd.split_first() {
                spawn_detached(prog, rest);
            }
        }
        SearchAction::CopyText(val) => {
            spawn_detached("wl-copy", &["--", val]);
        }
        SearchAction::Brain(act) => brain::execute(act),
        SearchAction::WebSearch(q) => {
            let url = if q.starts_with("http://") || q.starts_with("https://") {
                q.clone()
            } else if !q.contains(' ') && q.contains('.') && !q.starts_with('.') && !q.ends_with('.') {
                format!("https://{q}")
            } else {
                format!("https://www.google.com/search?q={}", percent_encode(q))
            };
            if std::env::var_os("SWAYSOCK").is_some() { let _ = Command::new("swaymsg").args(["workspace", "number", "2"]).status(); }
            spawn_detached("firefox-esr", &[&url]);
        }
    }
}


#[cfg(test)]
mod minos_code_tests {
    use super::*;

    #[test]
    fn finds_minos_code_for_code_and_minios_queries() {
        let app = APPS.iter().find(|a| a.name == "Minos Code");
        assert!(app.is_some());
        let app = app.unwrap();
        assert!(match_rank(app, "code").is_some());
        assert!(match_rank(app, "minos code").is_some());
        assert!(match_rank(app, "minios code").is_some());
    }
}
