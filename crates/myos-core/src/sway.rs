use crate::command::CommandRunner;
use crate::error::CoreError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub num: u8,
    pub name: String,
    pub focused: bool,
    pub urgent: bool,
}

pub fn list_workspaces(runner: &impl CommandRunner) -> Result<Vec<Workspace>, CoreError> {
    let out = runner.run("swaymsg", &["-t", "get_workspaces"])?;
    Ok(parse_workspaces_json(&out.stdout))
}

pub fn focus_workspace(runner: &impl CommandRunner, num: u8) -> Result<(), CoreError> {
    if num == 0 || num > 20 {
        return Err(CoreError::InvalidInput(format!(
            "workspace number must be 1..=20, got {num}"
        )));
    }
    let cmd = format!("workspace number {num}");
    runner.run("swaymsg", &[&cmd])?;
    Ok(())
}

pub fn get_keyboard_layout(runner: &impl CommandRunner) -> Result<String, CoreError> {
    let out = runner.run("swaymsg", &["-t", "get_inputs"])?;
    Ok(parse_keyboard_layout_json(&out.stdout))
}

pub fn switch_keyboard_layout_next(runner: &impl CommandRunner) -> Result<(), CoreError> {
    runner.run("swaymsg", &["input type:keyboard xkb_switch_layout next"])?;
    Ok(())
}

fn split_top_level_objects(json: &str) -> Vec<&str> {
    let mut objects = Vec::new();
    let mut depth = 0usize;
    let mut obj_start = None;
    let mut in_str = false;
    let mut escape = false;

    for (idx, ch) in json.char_indices() {
        if in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => {
                if depth == 0 {
                    obj_start = Some(idx);
                }
                depth += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let Some(start) = obj_start.take() {
                        objects.push(&json[start..=idx]);
                    }
                }
            }
            _ => {}
        }
    }

    objects
}

/// Minimal zero-dependency parser for `swaymsg -t get_workspaces` JSON output.
fn parse_workspaces_json(json: &str) -> Vec<Workspace> {
    let mut result: Vec<Workspace> = split_top_level_objects(json)
        .into_iter()
        .filter_map(parse_workspace_object)
        .collect();
    result.sort_by_key(|w| w.num);
    result
}

fn is_virtual_button(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("power button")
        || lower.contains("sleep button")
        || lower.contains("video bus")
        || lower.contains("lid switch")
}

fn layout_code(layout_name: &str) -> String {
    let lower = layout_name.to_ascii_lowercase();
    if lower.contains("thai") {
        return "TH".to_string();
    }
    if lower.contains("english") || lower == "us" {
        return "EN".to_string();
    }
    let code: String = layout_name
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .take(2)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if code.is_empty() {
        "EN".to_string()
    } else {
        code
    }
}

fn parse_keyboard_layout_json(json: &str) -> String {
    let mut fallback: Option<String> = None;
    for obj in split_top_level_objects(json) {
        if extract_string(obj, "\"type\":").as_deref() != Some("keyboard") {
            continue;
        }
        let Some(layout) = extract_string(obj, "\"xkb_active_layout_name\":") else {
            continue;
        };
        let name = extract_string(obj, "\"name\":").unwrap_or_default();
        if !is_virtual_button(&name) {
            return layout_code(&layout);
        }
        if fallback.is_none() {
            fallback = Some(layout_code(&layout));
        }
    }
    fallback.unwrap_or_else(|| "EN".to_string())
}

fn parse_workspace_object(obj: &str) -> Option<Workspace> {
    let num = extract_u8(obj, "\"num\":")?;
    let name = extract_string(obj, "\"name\":").unwrap_or_else(|| num.to_string());
    let focused = extract_bool(obj, "\"focused\":").unwrap_or(false);
    let urgent = extract_bool(obj, "\"urgent\":").unwrap_or(false);
    Some(Workspace {
        num,
        name,
        focused,
        urgent,
    })
}

fn extract_u8(obj: &str, key: &str) -> Option<u8> {
    let rest = obj.split_once(key)?.1.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn extract_bool(obj: &str, key: &str) -> Option<bool> {
    let rest = obj.split_once(key)?.1.trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn extract_string(obj: &str, key: &str) -> Option<String> {
    let rest = obj.split_once(key)?.1.trim_start();
    let mut chars = rest.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    let mut escape = false;
    for ch in chars {
        if escape {
            out.push(ch);
            escape = false;
        } else if ch == '\\' {
            escape = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::mock::MockRunner;

    #[test]
    fn parses_sway_workspaces() {
        let raw = r#"[{"id":1,"num":2,"name":"2","focused":false,"urgent":false},{"id":2,"num":1,"name":"1","focused":true,"urgent":false}]"#;
        let runner = MockRunner::with_stdout(raw);
        let ws = list_workspaces(&runner).unwrap();
        assert_eq!(ws.len(), 2);
        assert_eq!(ws[0].num, 1);
        assert!(ws[0].focused);
        assert_eq!(ws[1].num, 2);
        assert!(!ws[1].focused);
    }

    #[test]
    fn focus_workspace_validates_range() {
        let runner = MockRunner::with_stdout("");
        focus_workspace(&runner, 3).unwrap();
        assert_eq!(
            runner.calls()[0],
            ("swaymsg".into(), vec!["workspace number 3".into()])
        );

        let noop = MockRunner::new(vec![]);
        assert!(focus_workspace(&noop, 0).is_err());
        assert!(focus_workspace(&noop, 21).is_err());
        assert!(noop.calls().is_empty());
    }

    #[test]
    fn parses_keyboard_layout_skipping_virtual_buttons() {
        let raw = r#"[{"identifier":"0:1:Power_Button","name":"Power Button","type":"keyboard","xkb_active_layout_name":"English (US)"},{"identifier":"1452:657:Apple_Internal","name":"Apple Inc. Apple Internal Keyboard / Trackpad","type":"keyboard","xkb_active_layout_name":"Thai"}]"#;
        let runner = MockRunner::with_stdout(raw);
        assert_eq!(get_keyboard_layout(&runner).unwrap(), "TH");
    }

    #[test]
    fn switch_keyboard_layout_runs_swaymsg() {
        let runner = MockRunner::with_stdout("");
        switch_keyboard_layout_next(&runner).unwrap();
        assert_eq!(
            runner.calls()[0],
            (
                "swaymsg".into(),
                vec!["input type:keyboard xkb_switch_layout next".into()]
            )
        );
    }
}
