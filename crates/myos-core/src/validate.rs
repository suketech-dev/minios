use crate::error::CoreError;

pub fn validate_ssid(ssid: &str) -> Result<(), CoreError> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Err(CoreError::InvalidInput(
            "SSID must be between 1 and 32 bytes".into(),
        ));
    }
    if ssid.starts_with('-') {
        return Err(CoreError::InvalidInput(
            "SSID must not start with '-'".into(),
        ));
    }
    if ssid.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(CoreError::InvalidInput(
            "SSID must not contain control characters".into(),
        ));
    }
    Ok(())
}

pub fn validate_wifi_password(password: &str) -> Result<(), CoreError> {
    if !(8..=63).contains(&password.len()) {
        return Err(CoreError::InvalidInput(
            "Wi-Fi password must be 8 to 63 ASCII characters".into(),
        ));
    }
    if !password.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
        return Err(CoreError::InvalidInput(
            "Wi-Fi password must contain printable ASCII only".into(),
        ));
    }
    Ok(())
}

pub fn validate_interface(iface: &str) -> Result<(), CoreError> {
    if iface.is_empty() || iface.len() > 15 {
        return Err(CoreError::InvalidInput(
            "interface name must be 1 to 15 characters".into(),
        ));
    }
    if iface.starts_with('-') {
        return Err(CoreError::InvalidInput(
            "interface name must not start with '-'".into(),
        ));
    }
    if !iface
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(CoreError::InvalidInput(
            "interface name contains invalid characters".into(),
        ));
    }
    Ok(())
}

pub fn validate_percent(value: u8, min: u8, max: u8, field: &str) -> Result<u8, CoreError> {
    if !(min..=max).contains(&value) {
        return Err(CoreError::InvalidInput(format!(
            "{field} must be between {min} and {max}, got {value}"
        )));
    }
    Ok(value)
}

pub fn validate_delta(delta: i8, max_abs: i8, field: &str) -> Result<i8, CoreError> {
    if delta == 0 || delta.saturating_abs() > max_abs {
        return Err(CoreError::InvalidInput(format!(
            "{field} delta must be non-zero and within ±{max_abs}, got {delta}"
        )));
    }
    Ok(delta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssid_validation() {
        assert!(validate_ssid("HomeWiFi_5G").is_ok());
        assert!(validate_ssid("").is_err());
        assert!(validate_ssid(&"a".repeat(33)).is_err());
        assert!(validate_ssid("-evil-flag").is_err());
        assert!(validate_ssid("bad\nssid").is_err());
        assert!(validate_ssid("bad\0ssid").is_err());
    }

    #[test]
    fn wifi_password_validation() {
        assert!(validate_wifi_password("correcthorse").is_ok());
        assert!(validate_wifi_password("short").is_err());
        assert!(validate_wifi_password(&"x".repeat(64)).is_err());
        assert!(validate_wifi_password("line1\nline2").is_err());
    }

    #[test]
    fn interface_validation() {
        assert!(validate_interface("wlp3s0").is_ok());
        assert!(validate_interface("wlan0").is_ok());
        assert!(validate_interface("").is_err());
        assert!(validate_interface("-a").is_err());
        assert!(validate_interface("eth0;rm -rf /").is_err());
        assert!(validate_interface("../etc").is_err());
    }

    #[test]
    fn percent_and_delta_validation() {
        assert_eq!(validate_percent(50, 0, 100, "volume").unwrap(), 50);
        assert!(validate_percent(0, 1, 100, "brightness").is_err());
        assert!(validate_percent(101, 0, 100, "volume").is_err());
        assert_eq!(validate_delta(-5, 100, "volume").unwrap(), -5);
        assert!(validate_delta(0, 100, "volume").is_err());
    }
}
