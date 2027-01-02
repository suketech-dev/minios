mod ops;
mod ai;
mod sys;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn runtime_dir() -> PathBuf {
    if let Ok(d) = std::env::var("XDG_RUNTIME_DIR")
        && !d.is_empty()
    {
        return PathBuf::from(d);
    }
    let uid = ops::cmd_out("id", &["-u"]);
    PathBuf::from(format!("/run/user/{}", uid.trim()))
}

fn emit_island(payload: &str) {
    let evt = runtime_dir().join("myos-island.evt");
    let tmp = runtime_dir().join("myos-island.evt.tmp");
    if fs::write(&tmp, format!("{payload}\n")).is_ok() {
        let _ = fs::rename(&tmp, &evt);
    }
}

fn parse_wpctl_volume(out: &str) -> (u32, bool) {
    let muted = out.contains("[MUTED]");
    let val = out
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let pct = (val * 100.0 + 0.5).clamp(0.0, 200.0) as u32;
    (pct, muted)
}

fn parse_brightnessctl_pct(out: &str) -> String {
    out.split(',')
        .nth(3)
        .unwrap_or("0")
        .trim()
        .trim_end_matches('%')
        .to_string()
}

fn vol_emit() {
    let out = ops::cmd_out("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]);
    let (pct, muted) = parse_wpctl_volume(&out);
    if muted {
        emit_island(&format!("mute:1:{pct}"));
    } else {
        emit_island(&format!("vol:{pct}"));
    }
}

fn run_osd(args: &[String]) -> u8 {
    match args.first().map(String::as_str).unwrap_or("") {
        "vol-up" => { let _ = ops::cmd_ok("wpctl", &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", "5%+"]); vol_emit(); 0 }
        "vol-down" => { let _ = ops::cmd_ok("wpctl", &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", "5%-"]); vol_emit(); 0 }
        "vol-mute" => { let _ = ops::cmd_ok("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]); vol_emit(); 0 }
        "bri-up" => {
            let _ = ops::cmd_ok("brightnessctl", &["set", "5%+"]);
            emit_island(&format!("bri:{}", parse_brightnessctl_pct(&ops::cmd_out("brightnessctl", &["-m"]))));
            0
        }
        "bri-down" => {
            let _ = ops::cmd_ok("brightnessctl", &["--min-value=1", "set", "5%-"]);
            emit_island(&format!("bri:{}", parse_brightnessctl_pct(&ops::cmd_out("brightnessctl", &["-m"]))));
            0
        }
        "kbd-up" => {
            let _ = ops::cmd_ok("brightnessctl", &["-d", "smc::kbd_backlight", "set", "10%+"]);
            emit_island(&format!("kbd:{}", parse_brightnessctl_pct(&ops::cmd_out("brightnessctl", &["-m", "-d", "smc::kbd_backlight"]))));
            0
        }
        "kbd-down" => {
            let _ = ops::cmd_ok("brightnessctl", &["-d", "smc::kbd_backlight", "set", "10%-"]);
            emit_island(&format!("kbd:{}", parse_brightnessctl_pct(&ops::cmd_out("brightnessctl", &["-m", "-d", "smc::kbd_backlight"]))));
            0
        }
        "pulse" => {
            let icon = args.get(1).map(String::as_str).unwrap_or("dialog-information-symbolic");
            let tone = args.get(2).map(String::as_str).unwrap_or("accent");
            let label = args.get(3).map(String::as_str).unwrap_or("Minos");
            emit_island(&format!("pulse:{icon}:{tone}:{label}"));
            0
        }
        _ => {
            eprintln!("Usage: minios-osd {{vol-up|vol-down|vol-mute|bri-up|bri-down|kbd-up|kbd-down|pulse}}");
            2
        }
    }
}

fn parse_primary_layout(content: &str) -> String {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("XKB_DEFAULT_LAYOUT=") {
            return rest.split(',').next().unwrap_or("us").trim().to_string();
        }
    }
    "us".to_string()
}

fn update_layout_content(content: &str, next: &str) -> String {
    let mut found = false;
    let mut out: Vec<String> = content
        .lines()
        .map(|l| {
            if l.starts_with("XKB_DEFAULT_LAYOUT=") {
                found = true;
                format!("XKB_DEFAULT_LAYOUT={next}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        out.push(format!("XKB_DEFAULT_LAYOUT={next}"));
    }
    format!("{}\n", out.join("\n"))
}

fn label_for(code: &str) -> &'static str {
    if code == "th" { "TH" } else { "EN" }
}

pub fn layout_set(next: &str) -> u8 {
    let env_file = ops::home_dir().join(".config/labwc/environment");
    if let Some(p) = env_file.parent() {
        let _ = fs::create_dir_all(p);
    }
    let cur = fs::read_to_string(&env_file).unwrap_or_default();
    if fs::write(&env_file, update_layout_content(&cur, next)).is_err() {
        return 1;
    }
    let _ = ops::cmd_ok("pkill", &["-HUP", "-x", "labwc"]);
    0
}

fn run_layout(args: &[String]) -> u8 {
    let env_file = ops::home_dir().join(".config/labwc/environment");
    let cur = parse_primary_layout(&fs::read_to_string(&env_file).unwrap_or_default());
    match args.first().map(String::as_str).unwrap_or("get") {
        "get" => { println!("{}", label_for(&cur)); 0 }
        "toggle" => {
            let next = if cur == "th" { "us" } else { "th" };
            let rc = layout_set(next);
            println!("{}", label_for(next));
            rc
        }
        "set" => {
            let next = match args.get(1).map(String::as_str).unwrap_or("us") {
                "th" | "TH" => "th",
                "us" | "US" | "en" | "EN" => "us",
                _ => { eprintln!("Usage: minios-layout set [us|th]"); return 1; }
            };
            let rc = layout_set(next);
            println!("{}", label_for(next));
            rc
        }
        _ => { eprintln!("Usage: minios-layout [get|toggle|set us|th]"); 1 }
    }
}

fn resolve_invocation(argv: &[String]) -> (&'static str, usize) {
    let prog = argv.first().and_then(|s| Path::new(s).file_name()).and_then(|s| s.to_str()).unwrap_or("myos-ctl");
    match prog {
        "minios-osd" => ("osd", 1),
        "minios-layout" => ("layout", 1),
        "minios-lock" => ("lock", 1),
        "minios-ws" => ("ws", 1),
        "minios-vault" => ("vault", 1),
        "minios-theme" => ("theme", 1),
        "minios-css-build" => ("css-build", 1),
        "minios-hw-profile" => ("hw-profile", 1),
        "minios-sec-check" => ("sec-check", 1),
        "minios-ai" => ("ai", 1),
        _ => match argv.get(1).map(String::as_str).unwrap_or("") {
            "osd" => ("osd", 2),
            "layout" => ("layout", 2),
            "lock" => ("lock", 2),
            "ws" => ("ws", 2),
            "vault" => ("vault", 2),
            "theme" => ("theme", 2),
            "css-build" => ("css-build", 2),
            "hw-profile" => ("hw-profile", 2),
            "sec-check" => ("sec-check", 2),
            "ai" => ("ai", 2),
            "dnd" => ("dnd", 2),
            _ => ("help", 1),
        },
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    let (cmd, skip) = resolve_invocation(&argv);
    let rest = argv.get(skip..).unwrap_or(&[]);
    let code = match cmd {
        "osd" => run_osd(rest),
        "layout" => run_layout(rest),
        "lock" => ops::run_lock(rest),
        "ws" => ops::run_ws(rest),
        "vault" => ops::run_vault(rest),
        "theme" => ops::run_theme(),
        "css-build" => ops::run_css_build(rest),
        "hw-profile" => sys::run_hw_profile(rest),
        "sec-check" => sys::run_sec_check(),
        "ai" => ai::run_ai(rest),
        "dnd" => ops::run_dnd(rest),
        _ => {
            eprintln!("Usage: myos-ctl <osd|layout|lock|ws|vault|theme|css-build|hw-profile|sec-check|ai|dnd> [args...]");
            2
        }
    };
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wpctl_parsing() {
        assert_eq!(parse_wpctl_volume("Volume: 0.55"), (55, false));
        assert_eq!(parse_wpctl_volume("Volume: 0.40 [MUTED]"), (40, true));
        assert_eq!(parse_wpctl_volume(""), (0, false));
    }
    #[test]
    fn brightness_parsing() {
        assert_eq!(parse_brightnessctl_pct("intel_backlight,backlight,420,45%,937"), "45");
    }
    #[test]
    fn layout_parsing_and_update() {
        assert_eq!(parse_primary_layout("XKB_DEFAULT_LAYOUT=th,us\n"), "th");
        assert_eq!(parse_primary_layout("FOO=bar\n"), "us");
        let updated = update_layout_content("A=1\nXKB_DEFAULT_LAYOUT=us\nB=2\n", "th");
        assert_eq!(updated, "A=1\nXKB_DEFAULT_LAYOUT=th\nB=2\n");
        assert_eq!(update_layout_content("A=1\n", "th"), "A=1\nXKB_DEFAULT_LAYOUT=th\n");
    }
    #[test]
    fn privacy_conf_parsing() {
        assert_eq!(ops::parse_privacy_conf(""), (true, true));
        assert_eq!(ops::parse_privacy_conf("vault_autolock=0\n"), (false, true));
        assert_eq!(ops::parse_privacy_conf("clipboard_autoclear=0\n"), (true, false));
    }
    #[test]
    fn ai_json_roundtrip() {
        assert_eq!(ai::json_escape("a\"b\nc"), "a\\\"b\\nc");
        let sample = r#"{"candidates":[{"content":{"parts":[{"text":"hi \"minos\"\n\u0e01"}]}}]}"#;
        assert_eq!(ai::extract_gemini_text(sample), "hi \"minos\"\nก");
    }
    #[test]
    fn hw_profile_parsing() {
        let raw = "eDP-1 \"Apple\"\n  Physical size: 290x180 mm\n  Enabled: yes\n  Modes:\n    1440x900 px, 60.00 Hz (current)\n  Scale: 1.000000\n";
        let outs = sys::parse_outputs(raw);
        assert_eq!(outs.len(), 1);
        assert_eq!((outs[0].w_px, outs[0].h_px, outs[0].w_mm), (1440, 900, 290));
        assert_eq!(sys::recommend_scale(1440, 290).1, 1.0);
        assert_eq!(sys::recommend_scale(2560, 290).1, 2.0);
    }
    #[test]
    fn multicall_resolution() {
        let a = vec!["/usr/local/bin/minios-osd".into(), "vol-up".into()];
        assert_eq!(resolve_invocation(&a), ("osd", 1));
        let b = vec!["myos-ctl".into(), "layout".into(), "get".into()];
        assert_eq!(resolve_invocation(&b), ("layout", 2));
    }
}
