use crate::ops::home_dir;
use std::fs;
use std::process::{Command, Stdio};

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn decode_json_string(bytes: &[u8], start: usize) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((out, i + 1)),
            b'\\' if i + 1 < bytes.len() => {
                i += 1;
                match bytes[i] {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' if i + 4 < bytes.len() => {
                        if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 5])
                            && let Ok(code) = u32::from_str_radix(hex, 16)
                            && let Some(c) = char::from_u32(code)
                        {
                            out.push(c);
                        }
                        i += 4;
                    }
                    other => out.push(other as char),
                }
                i += 1;
            }
            _ => {
                let rest = std::str::from_utf8(&bytes[i..]).ok()?;
                let ch = rest.chars().next()?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    None
}

pub fn extract_gemini_text(json: &str) -> String {
    let bytes = json.as_bytes();
    let mut result = String::new();
    let mut i = 0;
    while i + 6 < bytes.len() {
        if &bytes[i..i + 6] == b"\"text\"" {
            let mut j = i + 6;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() { j += 1; }
            if j < bytes.len() && bytes[j] == b':' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() { j += 1; }
                if j < bytes.len() && bytes[j] == b'"'
                    && let Some((s, next)) = decode_json_string(bytes, j + 1)
                {
                    result.push_str(&s);
                    i = next;
                    continue;
                }
            }
        }
        i += 1;
    }
    result.trim().to_string()
}

pub fn run_ai(args: &[String]) -> u8 {
    let (mode, rest) = match args.first().map(String::as_str) {
        Some("--cmd") => ("cmd", &args[1..]),
        Some("--action") => ("action", &args[1..]),
        _ => ("chat", args),
    };
    let prompt = rest.join(" ");
    let prompt = prompt.trim();
    if prompt.is_empty() {
        println!("Empty prompt.");
        return 1;
    }
    let key = std::env::var("GEMINI_API_KEY").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        .or_else(|| fs::read_to_string(home_dir().join(".config/myos/ai.key")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
    let Some(key) = key else {
        println!("No Gemini API key yet.\nSet it once:\n  echo YOUR_KEY > ~/.config/myos/ai.key && chmod 600 ~/.config/myos/ai.key");
        return 2;
    };
    let sys_inst = match mode {
        "cmd" => "Return ONLY a single safe Debian Linux bash command on one line. No markdown fences, no backticks, no explanation.",
        "action" => "Translate the user request into semicolon-separated Minos commands on ONE line using ONLY: vol 0..100, mute, bright 5..100, night on, night off, focus 1..240, focus on, focus off, scale 1|1.25|1.5|2|auto, shot, shot full, sys, vault backup. Return ONLY the commands, no markdown or explanation.",
        _ => "Answer concisely in plain text (no markdown tables, max 6 short lines) in the user's language.",
    };
    let primary = std::env::var("MINIOS_AI_MODEL").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "gemini-flash-lite-latest".into());
    let mut models = vec![primary];
    for m in ["gemini-3.5-flash-lite", "gemini-flash-latest"] {
        if !models.iter().any(|x| x == m) {
            models.push(m.to_string());
        }
    }
    let body = format!(
        "{{\"system_instruction\":{{\"parts\":[{{\"text\":\"{}\"}}]}},\"contents\":[{{\"parts\":[{{\"text\":\"{}\"}}]}}]}}",
        json_escape(sys_inst),
        json_escape(prompt)
    );
    let mut last_err = "Unknown error".to_string();
    for model in &models {
        let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
        let out = Command::new("curl")
            .args(["-sS", "--max-time", "10", "-H", "Content-Type: application/json", "-H", &format!("x-goog-api-key: {key}"), "-d", &body, "-w", "\n%{http_code}", &url])
            .stderr(Stdio::null())
            .output();
        let Ok(out) = out else { last_err = "Request failed: curl unavailable".into(); continue; };
        let raw = String::from_utf8_lossy(&out.stdout);
        let (resp_body, code_str) = raw.rsplit_once('\n').unwrap_or(("", raw.trim()));
        let code: u16 = code_str.trim().parse().unwrap_or(0);
        if code == 200 {
            let mut text = extract_gemini_text(resp_body);
            if matches!(mode, "cmd" | "action") {
                text = text.lines().map(|l| l.trim().trim_matches('`')).find(|l| !l.is_empty() && !l.starts_with("```")).unwrap_or("").to_string();
            }
            println!("{}", if text.is_empty() { "(Empty response)" } else { &text });
            return 0;
        }
        last_err = format!("API error HTTP {code}");
        if matches!(code, 404 | 429 | 500 | 503 | 0) {
            continue;
        }
        println!("{last_err}");
        return 1;
    }
    println!("{last_err}");
    1
}
