use std::fs;
use crate::proc::cmd_out;

fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn os_name() -> String {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|v| v.trim_matches('"').to_string()))
        .unwrap_or_else(|| "Debian GNU/Linux".to_string())
}

pub fn kernel_release() -> String {
    read_trimmed("/proc/sys/kernel/osrelease").unwrap_or_else(|| "unknown".to_string())
}

pub fn format_uptime(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3_600;
    let m = (secs % 3_600) / 60;
    if d > 0 { format!("{d}d {h}h {m}m") }
    else if h > 0 { format!("{h}h {m}m") }
    else { format!("{m}m") }
}

pub fn uptime() -> String {
    read_trimmed("/proc/uptime")
        .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
        .map(|s| format_uptime(s as u64))
        .unwrap_or_else(|| "—".to_string())
}

pub fn root_disk() -> String {
    let text = cmd_out("df", &["-h", "/"]);
    let Some(line) = text.lines().nth(1) else { return "—".to_string(); };
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() >= 5 { format!("{} / {} ({})", cols[2], cols[1], cols[4]) } else { "—".to_string() }
}

pub fn product_name() -> String {
    read_trimmed("/sys/class/dmi/id/product_name").unwrap_or_else(|| "Linux PC".to_string())
}

pub fn cpu_model() -> String {
    fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split(':').nth(1)).map(|v| v.trim().to_string()))
        .unwrap_or_else(|| "Unknown CPU".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_uptime_ranges() {
        assert_eq!(format_uptime(300), "5m");
        assert_eq!(format_uptime(3_660), "1h 1m");
        assert_eq!(format_uptime(90_060), "1d 1h 1m");
    }
}
