use std::fs;
use std::path::Path;

use crate::error::CoreError;

const DEFAULT_SYSFS: &str = "/sys/class/power_supply";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryStatus {
    Charging,
    Discharging,
    Full,
    NotCharging,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryState {
    pub name: String,
    pub capacity: u8,
    pub status: BatteryStatus,
    pub time_remaining_mins: Option<u32>,
}

pub fn read_default() -> Result<BatteryState, CoreError> {
    read_from_sysfs(Path::new(DEFAULT_SYSFS))
}

pub fn read_from_sysfs(power_supply_dir: &Path) -> Result<BatteryState, CoreError> {
    let entries = fs::read_dir(power_supply_dir).map_err(|source| CoreError::Io {
        context: format!("reading `{}`", power_supply_dir.display()),
        source,
    })?;

    let mut dirs: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    for dir in dirs {
        let kind = read_trimmed(&dir.join("type")).unwrap_or_default();
        if kind != "Battery" {
            continue;
        }

        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("BAT0")
            .to_string();

        let cap_raw = read_trimmed(&dir.join("capacity"))?;
        let capacity = cap_raw
            .parse::<u8>()
            .map_err(|_| CoreError::Parse(format!("invalid battery capacity `{cap_raw}`")))?
            .min(100);

        let status = match read_trimmed(&dir.join("status"))
            .unwrap_or_default()
            .as_str()
        {
            "Charging" => BatteryStatus::Charging,
            "Discharging" => BatteryStatus::Discharging,
            "Full" => BatteryStatus::Full,
            "Not charging" => BatteryStatus::NotCharging,
            _ => BatteryStatus::Unknown,
        };

        let time_remaining_mins = estimate_minutes(&dir, status);

        return Ok(BatteryState {
            name,
            capacity,
            status,
            time_remaining_mins,
        });
    }

    Err(CoreError::NotFound(format!(
        "no battery device found under `{}`",
        power_supply_dir.display()
    )))
}

fn read_trimmed(path: &Path) -> Result<String, CoreError> {
    let content = fs::read_to_string(path).map_err(|source| CoreError::Io {
        context: format!("reading `{}`", path.display()),
        source,
    })?;
    Ok(content.trim().to_string())
}

fn read_u64(path: &Path) -> Option<u64> {
    read_trimmed(path).ok()?.parse::<u64>().ok()
}

fn estimate_minutes(dir: &Path, status: BatteryStatus) -> Option<u32> {
    let (now, full, rate) = match (
        read_u64(&dir.join("energy_now")),
        read_u64(&dir.join("energy_full")),
        read_u64(&dir.join("power_now")),
    ) {
        (Some(n), Some(f), Some(r)) if r > 0 => (n, f, r),
        _ => (
            read_u64(&dir.join("charge_now"))?,
            read_u64(&dir.join("charge_full"))?,
            read_u64(&dir.join("current_now")).filter(|&r| r > 0)?,
        ),
    };

    let hours = match status {
        BatteryStatus::Discharging => now as f64 / rate as f64,
        BatteryStatus::Charging if full > now => (full - now) as f64 / rate as f64,
        _ => return None,
    };

    Some((hours * 60.0).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_sysfs(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("myos_bat_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_battery_and_estimates_time() {
        let root = temp_sysfs("ok");
        let ac = root.join("ADP1");
        let bat = root.join("BAT0");
        fs::create_dir_all(&ac).unwrap();
        fs::create_dir_all(&bat).unwrap();

        fs::write(ac.join("type"), "Mains\n").unwrap();
        fs::write(bat.join("type"), "Battery\n").unwrap();
        fs::write(bat.join("capacity"), "72\n").unwrap();
        fs::write(bat.join("status"), "Discharging\n").unwrap();
        fs::write(bat.join("charge_now"), "3000000\n").unwrap();
        fs::write(bat.join("charge_full"), "5000000\n").unwrap();
        fs::write(bat.join("current_now"), "1500000\n").unwrap();

        let state = read_from_sysfs(&root).unwrap();
        assert_eq!(state.name, "BAT0");
        assert_eq!(state.capacity, 72);
        assert_eq!(state.status, BatteryStatus::Discharging);
        assert_eq!(state.time_remaining_mins, Some(120));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn returns_not_found_when_no_battery() {
        let root = temp_sysfs("empty");
        assert!(matches!(read_from_sysfs(&root), Err(CoreError::NotFound(_))));
        let _ = fs::remove_dir_all(&root);
    }
}
