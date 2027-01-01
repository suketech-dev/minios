use crate::proc::{cmd_out, spawn_detached};

pub fn parse_unlocked(raw: &str) -> bool {
    raw.trim().eq_ignore_ascii_case("UNLOCKED")
}

pub fn status() -> String {
    let raw = cmd_out("minios-vault", &["status"]);
    if raw.is_empty() { "LOCKED".to_string() } else { raw }
}

pub fn is_unlocked() -> bool {
    parse_unlocked(&status())
}

pub fn lock() {
    spawn_detached("minios-vault", &["lock"], None);
}

pub fn open_in_terminal() {
    spawn_detached("myos-term", &["-e", "minios-vault", "open"], None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_vault_state() {
        assert!(parse_unlocked("UNLOCKED\n"));
        assert!(!parse_unlocked("LOCKED"));
        assert!(!parse_unlocked(""));
    }
}
