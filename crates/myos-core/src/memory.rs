use std::fs;

use crate::error::CoreError;

const MEMINFO_PATH: &str = "/proc/meminfo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryInfo {
    pub used_mb: u64,
    pub total_mb: u64,
    pub percent: u8,
}

pub fn read_default() -> Result<MemoryInfo, CoreError> {
    let raw = fs::read_to_string(MEMINFO_PATH).map_err(|source| CoreError::Io {
        context: format!("reading {MEMINFO_PATH}"),
        source,
    })?;
    parse_meminfo(&raw)
}

pub fn parse_meminfo(raw: &str) -> Result<MemoryInfo, CoreError> {
    let mut total_kb: Option<u64> = None;
    let mut avail_kb: Option<u64> = None;

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = parse_kb_value(rest);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = parse_kb_value(rest);
        }
        if total_kb.is_some() && avail_kb.is_some() {
            break;
        }
    }

    let total = total_kb.ok_or_else(|| CoreError::Parse("missing MemTotal".into()))?;
    if total == 0 {
        return Err(CoreError::Parse("MemTotal is zero".into()));
    }
    let avail = avail_kb.unwrap_or(0).min(total);
    let used = total.saturating_sub(avail);
    let percent = ((used.saturating_mul(100)) / total).min(100) as u8;

    Ok(MemoryInfo {
        used_mb: used / 1024,
        total_mb: total / 1024,
        percent,
    })
}

fn parse_kb_value(s: &str) -> Option<u64> {
    s.split_whitespace().next()?.parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_meminfo_usage() {
        let sample = "\
MemTotal:        3880000 kB
MemFree:         2100000 kB
MemAvailable:    3104000 kB
";
        let info = parse_meminfo(sample).unwrap();
        assert_eq!(info.total_mb, 3880000 / 1024);
        assert_eq!(info.used_mb, (3880000 - 3104000) / 1024);
        assert_eq!(info.percent, 20);
    }

    #[test]
    fn rejects_missing_or_zero_total() {
        assert!(parse_meminfo("MemAvailable: 100 kB\n").is_err());
        assert!(parse_meminfo("MemTotal: 0 kB\nMemAvailable: 0 kB\n").is_err());
    }
}
