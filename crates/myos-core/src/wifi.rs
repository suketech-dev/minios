use std::collections::HashMap;

use crate::command::CommandRunner;
use crate::error::CoreError;
use crate::validate::{validate_interface, validate_ssid, validate_wifi_password};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub active: bool,
    pub ssid: String,
    pub signal: u8,
    pub security: String,
}

pub fn is_enabled(runner: &impl CommandRunner) -> Result<bool, CoreError> {
    let out = runner.run("nmcli", &["-t", "-f", "WIFI", "general"])?;
    match out.stdout.trim() {
        "enabled" => Ok(true),
        "disabled" => Ok(false),
        other => Err(CoreError::Parse(format!(
            "unexpected nmcli WIFI state: `{other}`"
        ))),
    }
}

pub fn set_enabled(runner: &impl CommandRunner, enabled: bool) -> Result<(), CoreError> {
    let state = if enabled { "on" } else { "off" };
    runner.run("nmcli", &["radio", "wifi", state])?;
    Ok(())
}

pub fn list_networks(runner: &impl CommandRunner) -> Result<Vec<WifiNetwork>, CoreError> {
    list_networks_inner(runner, false)
}

pub fn rescan_and_list(runner: &impl CommandRunner) -> Result<Vec<WifiNetwork>, CoreError> {
    let _ = runner.run("nmcli", &["dev", "wifi", "rescan"]);
    list_networks_inner(runner, true).or_else(|_| list_networks_inner(runner, false))
}

fn list_networks_inner(runner: &impl CommandRunner, rescan: bool) -> Result<Vec<WifiNetwork>, CoreError> {
    let args: &[&str] = if rescan {
        &["-t", "-f", "ACTIVE,SSID,SIGNAL,SECURITY", "dev", "wifi", "list", "--rescan", "yes"]
    } else {
        &["-t", "-f", "ACTIVE,SSID,SIGNAL,SECURITY", "dev", "wifi", "list"]
    };
    let out = runner.run("nmcli", args)?;

    let mut by_ssid: HashMap<String, WifiNetwork> = HashMap::new();
    for line in out.stdout.lines().filter(|l| !l.trim().is_empty()) {
        let fields = split_nmcli_escaped(line);
        if fields.len() < 4 {
            continue;
        }
        let active = fields[0] == "yes";
        let ssid = fields[1].clone();
        if ssid.is_empty() {
            continue;
        }
        let signal = fields[2].parse::<u8>().unwrap_or(0).min(100);
        let security = fields[3].clone();

        let candidate = WifiNetwork {
            active,
            ssid: ssid.clone(),
            signal,
            security,
        };
        by_ssid
            .entry(ssid)
            .and_modify(|existing| {
                if candidate.active || (!existing.active && candidate.signal > existing.signal) {
                    *existing = candidate.clone();
                }
            })
            .or_insert(candidate);
    }

    let mut networks: Vec<WifiNetwork> = by_ssid.into_values().collect();
    networks.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    Ok(networks)
}

pub fn connect(
    runner: &impl CommandRunner,
    ssid: &str,
    password: Option<&str>,
) -> Result<(), CoreError> {
    validate_ssid(ssid)?;
    if let Some(pw) = password {
        validate_wifi_password(pw)?;
        runner.run("nmcli", &["dev", "wifi", "connect", ssid, "password", pw])?;
    } else {
        runner.run("nmcli", &["dev", "wifi", "connect", ssid])?;
    }
    Ok(())
}

pub fn disconnect(runner: &impl CommandRunner, iface: &str) -> Result<(), CoreError> {
    validate_interface(iface)?;
    runner.run("nmcli", &["dev", "disconnect", "--", iface])?;
    Ok(())
}

/// Splits `nmcli -t` colon-delimited fields while preserving `\:` and `\\` escapes.
fn split_nmcli_escaped(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars();

    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    current.push('\\');
                }
            }
            ':' => {
                fields.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
    }
    fields.push(current);
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::mock::MockRunner;

    #[test]
    fn parses_wifi_enabled_and_disabled() {
        assert!(is_enabled(&MockRunner::with_stdout("enabled\n")).unwrap());
        assert!(!is_enabled(&MockRunner::with_stdout("disabled\n")).unwrap());
        assert!(is_enabled(&MockRunner::with_stdout("unknown\n")).is_err());
    }

    #[test]
    fn rescan_and_list_parses_networks() {
        use crate::command::CommandOutput;
        let runner = MockRunner::new(vec![
            Ok(CommandOutput { stdout: String::new(), stderr: String::new() }),
            Ok(CommandOutput {
                stdout: "yes:HomeNet:88:WPA2\nno:Office:60:WPA2\n".to_string(),
                stderr: String::new(),
            }),
        ]);
        let nets = rescan_and_list(&runner).unwrap();
        assert_eq!(nets.len(), 2);
        assert_eq!(nets[0].ssid, "HomeNet");
        let calls = runner.calls();
        assert_eq!(calls.len(), 2);
        assert!(calls[0].1.iter().any(|a| a == "rescan"));
        assert!(calls[1].1.iter().any(|a| a == "--rescan"));
    }

    #[test]
    fn lists_dedupes_and_handles_escaped_colons() {
        let output = "\
no:Cafe\\:Guest:55:WPA2
yes:HomeNet:82:WPA2 WPA3
no:HomeNet:40:WPA2
no::90:WPA2
";
        let runner = MockRunner::with_stdout(output);
        let nets = list_networks(&runner).unwrap();
        assert_eq!(nets.len(), 2);
        assert_eq!(nets[0].ssid, "HomeNet");
        assert!(nets[0].active);
        assert_eq!(nets[0].signal, 82);
        assert_eq!(nets[1].ssid, "Cafe:Guest");
        assert!(!nets[1].active);
    }

    #[test]
    fn connect_validates_and_passes_separator() {
        let runner = MockRunner::with_stdout("Device 'wlp3s0' successfully activated.\n");
        connect(&runner, "MyWiFi", Some("secretpass123")).unwrap();
        assert_eq!(
            runner.calls()[0],
            (
                "nmcli".into(),
                vec![
                    "dev".into(),
                    "wifi".into(),
                    "connect".into(),
                    "MyWiFi".into(),
                    "password".into(),
                    "secretpass123".into(),
                ]
            )
        );

        let bad_runner = MockRunner::new(vec![]);
        assert!(connect(&bad_runner, "-badflag", None).is_err());
        assert!(bad_runner.calls().is_empty());
    }

    #[test]
    fn disconnect_rejects_invalid_interface() {
        let runner = MockRunner::new(vec![]);
        assert!(disconnect(&runner, "wlp3s0;id").is_err());
        assert!(runner.calls().is_empty());
    }
}
