use crate::command::CommandRunner;
use crate::error::CoreError;
use crate::validate::{validate_delta, validate_percent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrightnessState {
    pub device: String,
    pub current: u32,
    pub max: u32,
    pub percent: u8,
}

pub fn get_state(runner: &impl CommandRunner) -> Result<BrightnessState, CoreError> {
    let out = runner.run("brightnessctl", &["-m"])?;
    parse_brightnessctl_csv(&out.stdout)
}

/// Sets backlight percentage. Floor is 1% to prevent accidental blackout on laptops.
pub fn set_percent(runner: &impl CommandRunner, percent: u8) -> Result<(), CoreError> {
    let pct = validate_percent(percent, 1, 100, "brightness")?;
    let arg = format!("{pct}%");
    runner.run("brightnessctl", &["set", &arg])?;
    Ok(())
}

pub fn adjust_percent(runner: &impl CommandRunner, delta: i8) -> Result<(), CoreError> {
    let delta = validate_delta(delta, 100, "brightness")?;
    if delta > 0 {
        let arg = format!("{}%+", delta.unsigned_abs());
        runner.run("brightnessctl", &["set", &arg])?;
    } else {
        let arg = format!("{}%-", delta.unsigned_abs());
        runner.run("brightnessctl", &["--min-value=1", "set", &arg])?;
    }
    Ok(())
}

fn parse_brightnessctl_csv(stdout: &str) -> Result<BrightnessState, CoreError> {
    // Expected format: "intel_backlight,backlight,450,50%,900"
    let line = stdout
        .lines()
        .find(|l| !l.trim().is_empty())
        .ok_or_else(|| CoreError::Parse("empty brightnessctl output".into()))?;
    let cols: Vec<&str> = line.split(',').collect();
    if cols.len() < 5 {
        return Err(CoreError::Parse(format!(
            "unexpected brightnessctl CSV: `{line}`"
        )));
    }

    let current: u32 = cols[2]
        .parse()
        .map_err(|_| CoreError::Parse(format!("invalid current brightness `{}`", cols[2])))?;
    let percent: u8 = cols[3]
        .trim_end_matches('%')
        .parse()
        .map_err(|_| CoreError::Parse(format!("invalid brightness percent `{}`", cols[3])))?;
    let max: u32 = cols[4]
        .parse()
        .map_err(|_| CoreError::Parse(format!("invalid max brightness `{}`", cols[4])))?;

    Ok(BrightnessState {
        device: cols[0].to_string(),
        current,
        max,
        percent: percent.min(100),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::mock::MockRunner;

    #[test]
    fn parses_machine_readable_output() {
        let runner = MockRunner::with_stdout("intel_backlight,backlight,450,50%,900\n");
        let state = get_state(&runner).unwrap();
        assert_eq!(
            state,
            BrightnessState {
                device: "intel_backlight".into(),
                current: 450,
                max: 900,
                percent: 50,
            }
        );
    }

    #[test]
    fn enforces_non_zero_floor() {
        let noop = MockRunner::new(vec![]);
        assert!(set_percent(&noop, 0).is_err());
        assert!(set_percent(&noop, 101).is_err());
        assert!(noop.calls().is_empty());

        let runner_up = MockRunner::with_stdout("");
        adjust_percent(&runner_up, 10).unwrap();
        assert_eq!(runner_up.calls()[0].1, vec!["set", "10%+"]);

        let runner_down = MockRunner::with_stdout("");
        adjust_percent(&runner_down, -10).unwrap();
        assert_eq!(
            runner_down.calls()[0].1,
            vec!["--min-value=1", "set", "10%-"]
        );
    }
}
