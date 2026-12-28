use crate::command::CommandRunner;
use crate::error::CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Suspend,
    Reboot,
    PowerOff,
}

impl PowerAction {
    fn as_systemctl_verb(self) -> &'static str {
        match self {
            Self::Suspend => "suspend",
            Self::Reboot => "reboot",
            Self::PowerOff => "poweroff",
        }
    }
}

pub fn execute(runner: &impl CommandRunner, action: PowerAction) -> Result<(), CoreError> {
    runner.run("systemctl", &[action.as_systemctl_verb()])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::mock::MockRunner;

    #[test]
    fn maps_power_actions_to_systemctl_verbs() {
        for (action, verb) in [
            (PowerAction::Suspend, "suspend"),
            (PowerAction::Reboot, "reboot"),
            (PowerAction::PowerOff, "poweroff"),
        ] {
            let runner = MockRunner::with_stdout("");
            execute(&runner, action).unwrap();
            assert_eq!(runner.calls()[0], ("systemctl".into(), vec![verb.into()]));
        }
    }
}
