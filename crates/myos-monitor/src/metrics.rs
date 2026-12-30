use std::collections::HashMap;
use std::fs;
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct CpuTicks {
    pub active: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Default)]
pub struct CpuSample {
    pub total: CpuTicks,
    pub cores: Vec<CpuTicks>,
}

#[derive(Clone, Debug, Default)]
pub struct MemInfo {
    pub total_kib: u64,
    pub used_kib: u64,
    pub swap_total_kib: u64,
    pub swap_used_kib: u64,
}

impl MemInfo {
    pub fn used_pct(&self) -> f64 {
        if self.total_kib == 0 {
            0.0
        } else {
            (self.used_kib as f64 / self.total_kib as f64 * 100.0).clamp(0.0, 100.0)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct DiskInfo {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
}

impl DiskInfo {
    pub fn used_pct(&self) -> f64 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64 * 100.0).clamp(0.0, 100.0)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct NetSample {
    pub iface: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct ProcEntry {
    pub pid: i32,
    pub name: String,
    pub user: String,
    pub cpu_pct: f64,
    pub mem_kib: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    Cpu,
    Mem,
    Name,
}

pub fn parse_cpu_stat(content: &str) -> CpuSample {
    let mut sample = CpuSample::default();
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(label) = parts.next() else { continue };
        if !label.starts_with("cpu") {
            continue;
        }
        let nums: Vec<u64> = parts.filter_map(|p| p.parse::<u64>().ok()).collect();
        if nums.len() < 4 {
            continue;
        }
        let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
        let total: u64 = nums.iter().sum();
        let ticks = CpuTicks {
            active: total.saturating_sub(idle),
            total,
        };
        if label == "cpu" {
            sample.total = ticks;
        } else {
            sample.cores.push(ticks);
        }
    }
    sample
}

pub fn read_cpu_sample() -> CpuSample {
    fs::read_to_string("/proc/stat")
        .map(|s| parse_cpu_stat(&s))
        .unwrap_or_default()
}

pub fn compute_cpu_usage(prev: &CpuSample, cur: &CpuSample) -> (f64, Vec<f64>) {
    let pct = |a: &CpuTicks, b: &CpuTicks| -> f64 {
        let dt = b.total.saturating_sub(a.total);
        if dt == 0 {
            0.0
        } else {
            let da = b.active.saturating_sub(a.active);
            (da as f64 / dt as f64 * 100.0).clamp(0.0, 100.0)
        }
    };
    let total = pct(&prev.total, &cur.total);
    let cores = prev
        .cores
        .iter()
        .zip(cur.cores.iter())
        .map(|(a, b)| pct(a, b))
        .collect();
    (total, cores)
}

pub fn parse_meminfo(content: &str) -> MemInfo {
    let mut map: HashMap<&str, u64> = HashMap::new();
    for line in content.lines() {
        let Some((k, rest)) = line.split_once(':') else { continue };
        if let Some(val) = rest.split_whitespace().next().and_then(|v| v.parse::<u64>().ok()) {
            map.insert(k.trim(), val);
        }
    }
    let total_kib = map.get("MemTotal").copied().unwrap_or(0);
    let avail_kib = map
        .get("MemAvailable")
        .copied()
        .unwrap_or_else(|| map.get("MemFree").copied().unwrap_or(0));
    let swap_total_kib = map.get("SwapTotal").copied().unwrap_or(0);
    let swap_free_kib = map.get("SwapFree").copied().unwrap_or(0);
    MemInfo {
        total_kib,
        used_kib: total_kib.saturating_sub(avail_kib),
        swap_total_kib,
        swap_used_kib: swap_total_kib.saturating_sub(swap_free_kib),
    }
}

pub fn read_meminfo() -> MemInfo {
    fs::read_to_string("/proc/meminfo")
        .map(|s| parse_meminfo(&s))
        .unwrap_or_default()
}

pub fn read_root_disk() -> DiskInfo {
    let out = Command::new("df")
        .args(["-B1", "--output=size,used,avail", "/"])
        .output();
    let Ok(out) = out else {
        return DiskInfo::default();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let Some(line) = text.lines().nth(1) else {
        return DiskInfo::default();
    };
    let nums: Vec<u64> = line
        .split_whitespace()
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.len() >= 3 {
        DiskInfo {
            total_bytes: nums[0],
            used_bytes: nums[1],
            avail_bytes: nums[2],
        }
    } else {
        DiskInfo::default()
    }
}

pub fn parse_net_dev(content: &str) -> NetSample {
    let mut rx_sum = 0u64;
    let mut tx_sum = 0u64;
    let mut primary = String::new();
    for line in content.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else { continue };
        let iface = iface.trim();
        if iface == "lo" || iface.is_empty() {
            continue;
        }
        let cols: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|v| v.parse::<u64>().ok())
            .collect();
        if cols.len() >= 9 {
            if primary.is_empty() {
                primary = iface.to_string();
            }
            rx_sum = rx_sum.saturating_add(cols[0]);
            tx_sum = tx_sum.saturating_add(cols[8]);
        }
    }
    NetSample {
        iface: if primary.is_empty() { "offline".to_string() } else { primary },
        rx_bytes: rx_sum,
        tx_bytes: tx_sum,
    }
}

pub fn read_net_sample() -> NetSample {
    fs::read_to_string("/proc/net/dev")
        .map(|s| parse_net_dev(&s))
        .unwrap_or_default()
}

pub fn read_cpu_temp_c() -> Option<f64> {
    let entries = fs::read_dir("/sys/class/thermal").ok()?;
    let mut fallback: Option<f64> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("thermal_zone") {
            continue;
        }
        let ztype = fs::read_to_string(path.join("type")).unwrap_or_default();
        let ztype = ztype.trim();
        let raw = fs::read_to_string(path.join("temp")).ok()?;
        let Ok(milli) = raw.trim().parse::<f64>() else { continue };
        let deg = milli / 1000.0;
        if ztype == "x86_pkg_temp" || ztype.contains("coretemp") {
            return Some(deg);
        }
        if fallback.is_none() && !ztype.starts_with("BAT") {
            fallback = Some(deg);
        }
    }
    fallback
}

pub fn read_load_and_uptime() -> (String, String) {
    let load = fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| s.split_whitespace().next().map(str::to_string))
        .unwrap_or_else(|| "0.00".to_string());
    let secs = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()))
        .unwrap_or(0.0) as u64;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let up = if h > 0 {
        format!("{h}h {m:02}m")
    } else {
        format!("{m}m")
    };
    (load, up)
}

fn load_uid_map() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let mut cols = line.split(':');
            let (Some(name), Some(_), Some(uid_str)) = (cols.next(), cols.next(), cols.next()) else {
                continue;
            };
            if let Ok(uid) = uid_str.parse::<u32>() {
                map.insert(uid, name.to_string());
            }
        }
    }
    map
}

pub struct ProcessTracker {
    prev_total_ticks: u64,
    prev_proc_ticks: HashMap<i32, u64>,
    uid_map: HashMap<u32, String>,
    num_cores: f64,
}

impl ProcessTracker {
    pub fn new(initial_total_ticks: u64, num_cores: usize) -> Self {
        Self {
            prev_total_ticks: initial_total_ticks,
            prev_proc_ticks: HashMap::new(),
            uid_map: load_uid_map(),
            num_cores: (num_cores.max(1)) as f64,
        }
    }

    pub fn sample(&mut self, cur_total_ticks: u64) -> Vec<ProcEntry> {
        let delta_total = cur_total_ticks.saturating_sub(self.prev_total_ticks);
        let mut next_ticks = HashMap::new();
        let mut list = Vec::new();

        let Ok(entries) = fs::read_dir("/proc") else {
            return list;
        };
        for entry in entries.flatten() {
            let fname = entry.file_name();
            let Ok(pid) = fname.to_string_lossy().parse::<i32>() else { continue };
            let pdir = entry.path();
            let Ok(stat) = fs::read_to_string(pdir.join("stat")) else { continue };
            let Some(rparen) = stat.rfind(')') else { continue };
            let after = &stat[rparen + 1..];
            let fields: Vec<&str> = after.split_whitespace().collect();
            if fields.len() < 14 {
                continue;
            }
            let utime = fields[11].parse::<u64>().unwrap_or(0);
            let stime = fields[12].parse::<u64>().unwrap_or(0);
            let proc_ticks = utime.saturating_add(stime);
            next_ticks.insert(pid, proc_ticks);

            let cpu_pct = if delta_total > 0 {
                let prev = self.prev_proc_ticks.get(&pid).copied().unwrap_or(proc_ticks);
                let dp = proc_ticks.saturating_sub(prev);
                (dp as f64 / delta_total as f64 * 100.0 * self.num_cores).clamp(0.0, 100.0 * self.num_cores)
            } else {
                0.0
            };

            let name = fs::read_to_string(pdir.join("comm"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| format!("pid-{pid}"));

            let mut mem_kib = 0u64;
            let mut uid = 0u32;
            if let Ok(status) = fs::read_to_string(pdir.join("status")) {
                for line in status.lines() {
                    if let Some(rest) = line.strip_prefix("VmRSS:") {
                        mem_kib = rest
                            .split_whitespace()
                            .next()
                            .and_then(|v| v.parse::<u64>().ok())
                            .unwrap_or(0);
                    } else if let Some(rest) = line.strip_prefix("Uid:") {
                        uid = rest
                            .split_whitespace()
                            .next()
                            .and_then(|v| v.parse::<u32>().ok())
                            .unwrap_or(0);
                    }
                }
            }
            let user = self
                .uid_map
                .get(&uid)
                .cloned()
                .unwrap_or_else(|| uid.to_string());

            list.push(ProcEntry {
                pid,
                name,
                user,
                cpu_pct,
                mem_kib,
            });
        }

        self.prev_total_ticks = cur_total_ticks;
        self.prev_proc_ticks = next_ticks;
        list
    }
}

pub fn sort_processes(procs: &mut [ProcEntry], sort_by: SortBy) {
    match sort_by {
        SortBy::Cpu => procs.sort_by(|a, b| {
            b.cpu_pct
                .total_cmp(&a.cpu_pct)
                .then_with(|| b.mem_kib.cmp(&a.mem_kib))
                .then_with(|| a.pid.cmp(&b.pid))
        }),
        SortBy::Mem => procs.sort_by(|a, b| {
            b.mem_kib
                .cmp(&a.mem_kib)
                .then_with(|| b.cpu_pct.total_cmp(&a.cpu_pct))
                .then_with(|| a.pid.cmp(&b.pid))
        }),
        SortBy::Name => procs.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.pid.cmp(&b.pid))
        }),
    }
}

pub fn terminate_process(pid: i32, force: bool) -> Result<(), String> {
    if pid <= 1 {
        return Err("Refusing to signal system PID <= 1".to_string());
    }
    let sig = if force { "-KILL" } else { "-TERM" };
    let status = Command::new("kill")
        .args([sig, &pid.to_string()])
        .status()
        .map_err(|e| format!("Failed to run kill: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Unable to signal PID {pid} (permission denied or already exited)"))
    }
}

pub fn format_kib(kib: u64) -> String {
    if kib >= 1024 * 1024 {
        format!("{:.2} GiB", kib as f64 / (1024.0 * 1024.0))
    } else if kib >= 1024 {
        format!("{:.1} MiB", kib as f64 / 1024.0)
    } else {
        format!("{kib} KiB")
    }
}

pub fn format_gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

pub fn format_rate(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1024.0 * 1024.0 {
        format!("{:.2} MB/s", bytes_per_sec / (1024.0 * 1024.0))
    } else if bytes_per_sec >= 1024.0 {
        format!("{:.1} KB/s", bytes_per_sec / 1024.0)
    } else {
        format!("{:.0} B/s", bytes_per_sec.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cpu_stat_and_computes_usage() {
        let s1 = parse_cpu_stat("cpu  100 0 50 850 0 0 0 0\ncpu0 50 0 25 425 0 0 0 0\n");
        let s2 = parse_cpu_stat("cpu  150 0 75 975 0 0 0 0\ncpu0 75 0 50 475 0 0 0 0\n");
        let (total, cores) = compute_cpu_usage(&s1, &s2);
        assert!((total - 37.5).abs() < 0.01);
        assert_eq!(cores.len(), 1);
        assert!((cores[0] - 50.0).abs() < 0.01);
    }

    #[test]
    fn parses_meminfo_and_swap() {
        let raw = "MemTotal:       4000000 kB\nMemAvailable:   2500000 kB\nSwapTotal:      2000000 kB\nSwapFree:       1500000 kB\n";
        let m = parse_meminfo(raw);
        assert_eq!(m.used_kib, 1_500_000);
        assert_eq!(m.swap_used_kib, 500_000);
        assert!((m.used_pct() - 37.5).abs() < 0.01);
    }

    #[test]
    fn parses_net_dev_skipping_loopback() {
        let raw = "Inter-| Receive\n face |bytes packets\n    lo: 9999 10 0 0 0 0 0 0 8888 10 0 0 0 0 0 0\nwlp3s0: 1024 1 0 0 0 0 0 0 2048 2 0 0 0 0 0 0\n";
        let n = parse_net_dev(raw);
        assert_eq!(n.iface, "wlp3s0");
        assert_eq!(n.rx_bytes, 1024);
        assert_eq!(n.tx_bytes, 2048);
    }

    #[test]
    fn formats_rates_and_sorts_processes() {
        assert_eq!(format_rate(512.0), "512 B/s");
        assert_eq!(format_rate(2048.0), "2.0 KB/s");
        assert_eq!(format_rate(2.0 * 1024.0 * 1024.0), "2.00 MB/s");

        let mut list = vec![
            ProcEntry { pid: 10, name: "zeta".into(), user: "u".into(), cpu_pct: 2.0, mem_kib: 5000 },
            ProcEntry { pid: 20, name: "alpha".into(), user: "u".into(), cpu_pct: 15.0, mem_kib: 1000 },
        ];
        sort_processes(&mut list, SortBy::Cpu);
        assert_eq!(list[0].pid, 20);
        sort_processes(&mut list, SortBy::Mem);
        assert_eq!(list[0].pid, 10);
        sort_processes(&mut list, SortBy::Name);
        assert_eq!(list[0].name, "alpha");
    }

    #[test]
    fn refuses_pid_one() {
        assert!(terminate_process(1, false).is_err());
        assert!(terminate_process(0, true).is_err());
    }
}
