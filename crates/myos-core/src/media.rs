use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaInfo {
    pub bus: String,
    pub playing: bool,
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    PlayPause,
    Next,
    Previous,
}

impl MediaAction {
    fn method(self) -> &'static str {
        match self {
            Self::PlayPause => "PlayPause",
            Self::Next => "Next",
            Self::Previous => "Previous",
        }
    }
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.pop();
        out.push('…');
    }
    out
}

pub fn parse_bus_names(list_out: &str) -> Vec<String> {
    list_out
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| name.starts_with("org.mpris.MediaPlayer2."))
        .map(ToString::to_string)
        .collect()
}

pub fn parse_quoted_after(raw: &str, marker: &str) -> Option<String> {
    let idx = raw.find(marker)?;
    let rest = &raw[idx + marker.len()..];
    let q_start = rest.find('"')?;
    let bytes = &rest.as_bytes()[q_start + 1..];
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            if i + 3 < bytes.len()
                && (b'0'..=b'7').contains(&bytes[i + 1])
                && (b'0'..=b'7').contains(&bytes[i + 2])
                && (b'0'..=b'7').contains(&bytes[i + 3])
            {
                let val = u16::from(bytes[i + 1] - b'0') * 64
                    + u16::from(bytes[i + 2] - b'0') * 8
                    + u16::from(bytes[i + 3] - b'0');
                if val <= 255 {
                    out.push(val as u8);
                    i += 4;
                    continue;
                }
            }
            let esc = match bytes[i + 1] {
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                other => other,
            };
            out.push(esc);
            i += 2;
        } else if bytes[i] == b'"' {
            return Some(String::from_utf8_lossy(&out).into_owned());
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    None
}

pub fn parse_playback_playing(raw: &str) -> Option<bool> {
    let s = parse_quoted_after(raw, "s ")?;
    match s.as_str() {
        "Playing" => Some(true),
        "Paused" => Some(false),
        _ => None,
    }
}

fn busctl_prop(bus: &str, prop: &str) -> Option<String> {
    let out = Command::new("busctl")
        .args([
            "--user", "get-property", bus,
            "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", prop,
        ])
        .output()
        .ok()?;
    if !out.status.success() { return None; }
    String::from_utf8(out.stdout).ok()
}

pub fn query_active() -> Option<MediaInfo> {
    let list = Command::new("busctl")
        .args(["--user", "list", "--no-legend", "--no-pager"])
        .output()
        .ok()?;
    if !list.status.success() { return None; }
    let buses = parse_bus_names(&String::from_utf8_lossy(&list.stdout));
    let mut paused_fallback: Option<MediaInfo> = None;
    for bus in buses {
        let Some(status_raw) = busctl_prop(&bus, "PlaybackStatus") else { continue };
        let Some(playing) = parse_playback_playing(&status_raw) else { continue };
        let meta = busctl_prop(&bus, "Metadata").unwrap_or_default();
        let title = parse_quoted_after(&meta, "\"xesam:title\" s ")
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| "Media".to_string());
        let artist = parse_quoted_after(&meta, "\"xesam:artist\" as ")
            .unwrap_or_default();
        let info = MediaInfo { bus, playing, title, artist };
        if playing { return Some(info); }
        if paused_fallback.is_none() { paused_fallback = Some(info); }
    }
    paused_fallback
}

pub fn control(bus: &str, action: MediaAction) {
    let _ = Command::new("busctl")
        .args([
            "--user", "call", bus,
            "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", action.method(),
        ])
        .output();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mpris_bus_and_metadata() {
        let list = "org.freedesktop.DBus 1 -\norg.mpris.MediaPlayer2.firefox.instance_1_5 123 firefox\n";
        assert_eq!(parse_bus_names(list), vec!["org.mpris.MediaPlayer2.firefox.instance_1_5"]);
        assert_eq!(parse_playback_playing("s \"Playing\"\n"), Some(true));
        assert_eq!(parse_playback_playing("s \"Paused\"\n"), Some(false));
        assert_eq!(parse_playback_playing("s \"Stopped\"\n"), None);
        let meta = r#"a{sv} 2 "xesam:title" s "Lofi \"Chill\" ไทย" "xesam:artist" as 1 "Minos Radio""#;
        assert_eq!(parse_quoted_after(meta, "\"xesam:title\" s ").as_deref(), Some("Lofi \"Chill\" ไทย"));
        assert_eq!(parse_quoted_after(meta, "\"xesam:artist\" as ").as_deref(), Some("Minos Radio"));
        let busctl_thai = r#"a{sv} 1 "xesam:title" s "\340\271\204\340\270\241\340\271\210\340\270\252\340\270\241 - Live""#;
        assert_eq!(parse_quoted_after(busctl_thai, "\"xesam:title\" s ").as_deref(), Some("ไม่สม - Live"));
        assert_eq!(truncate_chars("1234567890", 6), "12345…");
    }
}
