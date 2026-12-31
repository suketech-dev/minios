use std::path::PathBuf;

const DEFAULTS: &[(&str, &str)] = &[
    ("work", "focus 25; night off"),
    ("chill", "focus stop; night on; vol 35"),
];

pub fn parse_macros(text: &str) -> Vec<(String, Vec<String>)> {
    let mut list: Vec<(String, Vec<String>)> = DEFAULTS
        .iter()
        .map(|(k, v)| ((*k).to_string(), v.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()))
        .collect();
    for line in text.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let Some((name, rhs)) = s.split_once('=') else { continue; };
        let key = name.trim().to_lowercase();
        let steps: Vec<String> = rhs.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        if key.is_empty() || steps.is_empty() {
            continue;
        }
        if let Some(slot) = list.iter_mut().find(|(k, _)| k == &key) {
            slot.1 = steps;
        } else {
            list.push((key, steps));
        }
    }
    list
}

pub fn lookup(raw: &str) -> Option<(String, Vec<String>)> {
    let key = raw.trim().to_lowercase();
    if key.is_empty() || key.contains(' ') {
        return None;
    }
    let text = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".config/myos/macros.conf"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    parse_macros(&text).into_iter().find(|(k, _)| k == &key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_and_user_overrides() {
        let parsed = parse_macros("# comment\nwork = focus 45; vol 20\ndemo = bright 90; mute\n");
        let work = parsed.iter().find(|(k, _)| k == "work").map(|(_, v)| v.clone());
        let demo = parsed.iter().find(|(k, _)| k == "demo").map(|(_, v)| v.clone());
        assert_eq!(work, Some(vec!["focus 45".into(), "vol 20".into()]));
        assert_eq!(demo, Some(vec!["bright 90".into(), "mute".into()]));
    }
}
