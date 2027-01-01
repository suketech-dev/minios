pub mod audio;
pub mod battery;
pub mod brightness;
pub mod command;
pub mod error;
pub mod memory;
pub mod power;
pub mod proc;
pub mod sway;
pub mod validate;
pub mod bluetooth;
pub mod sysinfo;
pub mod vault;
pub mod wifi;

pub use command::{CommandOutput, CommandRunner, SystemRunner};
pub use error::CoreError;

pub fn focus_timer_path() -> std::path::PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    std::path::PathBuf::from(dir).join("minios-focus-until")
}
pub mod media;
