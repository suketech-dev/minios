use crate::proc::cmd_out;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
}

pub fn is_powered_from(raw: &str) -> bool {
    raw.lines().any(|l| l.trim().eq_ignore_ascii_case("Powered: yes"))
}

pub fn parse_devices(all: &str, paired_out: &str, connected_out: &str) -> Vec<BtDevice> {
    fn macs_from(out: &str) -> Vec<&str> {
        out.lines()
            .filter_map(|l| l.strip_prefix("Device ").and_then(|r| r.split_whitespace().next()))
            .collect()
    }
    let paired_macs = macs_from(paired_out);
    let conn_macs = macs_from(connected_out);
    let mut devs: Vec<BtDevice> = all
        .lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("Device ")?;
            let (mac, name) = rest.split_once(' ')?;
            let connected = conn_macs.contains(&mac);
            let paired = connected || paired_macs.contains(&mac);
            Some(BtDevice { mac: mac.to_string(), name: name.trim().to_string(), paired, connected })
        })
        .collect();
    devs.sort_by(|a, b| {
        b.connected.cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    devs
}

pub fn icon_name(powered: bool, connected_count: usize) -> &'static str {
    if !powered { "bluetooth-disabled-symbolic" }
    else if connected_count > 0 { "bluetooth-active-symbolic" }
    else { "bluetooth-symbolic" }
}

pub fn probe() -> (bool, Vec<BtDevice>) {
    let powered = is_powered_from(&cmd_out("bluetoothctl", &["show"]));
    let devs = if powered {
        parse_devices(
            &cmd_out("bluetoothctl", &["devices"]),
            &cmd_out("bluetoothctl", &["devices", "Paired"]),
            &cmd_out("bluetoothctl", &["devices", "Connected"]),
        )
    } else {
        Vec::new()
    };
    (powered, devs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts_bt_devices() {
        assert!(is_powered_from("Controller AA\n\tPowered: yes\n"));
        assert!(!is_powered_from("Controller AA\n\tPowered: no\n"));
        let all = "Device 11:11 Zeta\nDevice 22:22 Alpha\n";
        let devs = parse_devices(all, "Device 11:11 Zeta\n", "Device 11:11 Zeta\n");
        assert_eq!(devs.len(), 2);
        assert!(devs[0].connected && devs[0].mac == "11:11");
        assert_eq!(icon_name(true, 1), "bluetooth-active-symbolic");
    }
}
