use crate::command::CommandRunner;
use crate::error::CoreError;
use crate::validate::{validate_delta, validate_percent};

const DEFAULT_SINK: &str = "@DEFAULT_AUDIO_SINK@";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioState {
    pub volume_percent: u8,
    pub muted: bool,
}

pub fn get_state(runner: &impl CommandRunner) -> Result<AudioState, CoreError> {
    let out = runner.run("wpctl", &["get-volume", DEFAULT_SINK])?;
    parse_wpctl_volume(&out.stdout)
}

pub fn set_volume(runner: &impl CommandRunner, percent: u8) -> Result<(), CoreError> {
    let pct = validate_percent(percent, 0, 100, "volume")?;
    let arg = format!("{pct}%");
    runner.run("wpctl", &["set-volume", "-l", "1.0", DEFAULT_SINK, &arg])?;
    Ok(())
}

pub fn adjust_volume(runner: &impl CommandRunner, delta: i8) -> Result<(), CoreError> {
    let delta = validate_delta(delta, 100, "volume")?;
    let sign = if delta > 0 { '+' } else { '-' };
    let arg = format!("{}%{sign}", delta.unsigned_abs());
    runner.run("wpctl", &["set-volume", "-l", "1.0", DEFAULT_SINK, &arg])?;
    Ok(())
}

pub fn toggle_mute(runner: &impl CommandRunner) -> Result<(), CoreError> {
    runner.run("wpctl", &["set-mute", DEFAULT_SINK, "toggle"])?;
    Ok(())
}

pub fn set_mute(runner: &impl CommandRunner, muted: bool) -> Result<(), CoreError> {
    let flag = if muted { "1" } else { "0" };
    runner.run("wpctl", &["set-mute", DEFAULT_SINK, flag])?;
    Ok(())
}

fn parse_wpctl_volume(stdout: &str) -> Result<AudioState, CoreError> {
    // Expected format: "Volume: 0.45" or "Volume: 0.45 [MUTED]"
    let trimmed = stdout.trim();
    let rest = trimmed
        .strip_prefix("Volume:")
        .ok_or_else(|| CoreError::Parse(format!("unexpected wpctl output: `{trimmed}`")))?
        .trim();

    let mut parts = rest.split_whitespace();
    let raw_float = parts
        .next()
        .ok_or_else(|| CoreError::Parse("missing volume scalar".into()))?;
    let scalar: f32 = raw_float
        .parse()
        .map_err(|_| CoreError::Parse(format!("invalid volume scalar `{raw_float}`")))?;

    if !scalar.is_finite() || scalar < 0.0 {
        return Err(CoreError::Parse(format!("out-of-range volume `{scalar}`")));
    }

    let volume_percent = (scalar * 100.0).round().clamp(0.0, 100.0) as u8;
    let muted = parts.any(|tok| tok == "[MUTED]");

    Ok(AudioState {
        volume_percent,
        muted,
    })
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSink {
    pub id: u32,
    pub name: String,
    pub is_default: bool,
}

pub fn list_sinks(runner: &impl CommandRunner) -> Result<Vec<AudioSink>, CoreError> {
    let out = runner.run("wpctl", &["status"])?;
    Ok(parse_wpctl_sinks(&out.stdout))
}

pub fn set_default_sink(runner: &impl CommandRunner, id: u32) -> Result<(), CoreError> {
    let id_str = id.to_string();
    runner.run("wpctl", &["set-default", &id_str])?;
    Ok(())
}

fn parse_wpctl_sinks(stdout: &str) -> Vec<AudioSink> {
    let mut in_audio = false;
    let mut in_sinks = false;
    let mut sinks = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if !line.starts_with(' ') && !line.starts_with('\t') && !line.starts_with('├') && !line.starts_with('│') && !line.starts_with('└') {
            in_audio = trimmed == "Audio";
            in_sinks = false;
            continue;
        }
        if !in_audio {
            continue;
        }
        if trimmed.contains("Sinks:") {
            in_sinks = true;
            continue;
        }
        if in_sinks && (trimmed.contains("Sources:") || trimmed.contains("Filters:") || trimmed.contains("Streams:") || trimmed.contains("Devices:")) {
            break;
        }
        if !in_sinks {
            continue;
        }
        let clean = trimmed.trim_start_matches(['│', '├', '└', '─', ' ']);
        if clean.is_empty() {
            continue;
        }
        let (is_default, rest) = match clean.strip_prefix('*') {
            Some(r) => (true, r.trim()),
            None => (false, clean),
        };
        let Some((id_part, name_part)) = rest.split_once('.') else {
            continue;
        };
        let Ok(id) = id_part.trim().parse::<u32>() else {
            continue;
        };
        let name = name_part
            .split('[')
            .next()
            .unwrap_or(name_part)
            .trim()
            .to_string();
        if !name.is_empty() {
            sinks.push(AudioSink { id, name, is_default });
        }
    }
    sinks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::mock::MockRunner;

    #[test]
    fn parses_unmuted_and_muted_volume() {
        let s1 = get_state(&MockRunner::with_stdout("Volume: 0.65\n")).unwrap();
        assert_eq!(
            s1,
            AudioState {
                volume_percent: 65,
                muted: false
            }
        );

        let s2 = get_state(&MockRunner::with_stdout("Volume: 0.00 [MUTED]\n")).unwrap();
        assert_eq!(
            s2,
            AudioState {
                volume_percent: 0,
                muted: true
            }
        );
    }

    #[test]
    fn set_and_adjust_volume_validate_bounds() {
        let runner = MockRunner::with_stdout("");
        set_volume(&runner, 75).unwrap();
        assert_eq!(
            runner.calls()[0].1,
            vec!["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", "75%"]
        );

        let runner_adj = MockRunner::with_stdout("");
        adjust_volume(&runner_adj, -5).unwrap();
        assert_eq!(
            runner_adj.calls()[0].1,
            vec!["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", "5%-"]
        );

        let noop = MockRunner::new(vec![]);
        assert!(set_volume(&noop, 105).is_err());
        assert!(adjust_volume(&noop, 0).is_err());
        assert!(noop.calls().is_empty());
    }

    #[test]
    fn toggle_mute_calls_wpctl() {
        let runner = MockRunner::with_stdout("");
        toggle_mute(&runner).unwrap();
        assert_eq!(
            runner.calls()[0],
            (
                "wpctl".into(),
                vec![
                    "set-mute".into(),
                    "@DEFAULT_AUDIO_SINK@".into(),
                    "toggle".into()
                ]
            )
        );
    }

    #[test]
    fn parses_audio_sinks_ignoring_video_section() {
        let sample = "Audio\n ├─ Sinks:\n │  *   56. Built-in Audio Analog Stereo [vol: 0.43]\n │      72. AirPods Pro [vol: 0.80]\n ├─ Sources:\nVideo\n ├─ Sinks:\n │      99. Virtual Camera\n";
        let sinks = list_sinks(&MockRunner::with_stdout(sample)).unwrap();
        assert_eq!(sinks.len(), 2);
        assert_eq!(sinks[0], AudioSink { id: 56, name: "Built-in Audio Analog Stereo".into(), is_default: true });
        assert_eq!(sinks[1], AudioSink { id: 72, name: "AirPods Pro".into(), is_default: false });
    }

    #[test]
    fn set_default_sink_calls_wpctl() {
        let mock = MockRunner::with_stdout("");
        set_default_sink(&mock, 72).unwrap();
        assert_eq!(mock.calls(), vec![("wpctl".to_string(), vec!["set-default".into(), "72".into()])]);
    }
}
