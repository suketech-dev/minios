use std::process::Command;

use crate::error::CoreError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
}

/// Executes system binaries directly via `Command` (never through a shell).
pub trait CommandRunner {
    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, CoreError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, CoreError> {
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|source| CoreError::Io {
                context: format!("spawning `{program}`"),
                source,
            })?;

        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

        if !output.status.success() {
            // Do not include `args` here so secrets (e.g. Wi-Fi PSK) never leak in errors.
            return Err(CoreError::CommandFailed {
                program: program.to_string(),
                code: output.status.code(),
                stderr,
            });
        }

        Ok(CommandOutput { stdout, stderr })
    }
}

#[cfg(test)]
pub(crate) mod mock {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::{CommandOutput, CommandRunner};
    use crate::error::CoreError;

    pub struct MockRunner {
        responses: RefCell<VecDeque<Result<CommandOutput, CoreError>>>,
        calls: RefCell<Vec<(String, Vec<String>)>>,
    }

    impl MockRunner {
        pub fn with_stdout(stdout: &str) -> Self {
            Self::new(vec![Ok(CommandOutput {
                stdout: stdout.to_string(),
                stderr: String::new(),
            })])
        }

        pub fn new(responses: Vec<Result<CommandOutput, CoreError>>) -> Self {
            Self {
                responses: RefCell::new(responses.into()),
                calls: RefCell::new(Vec::new()),
            }
        }

        pub fn calls(&self) -> Vec<(String, Vec<String>)> {
            self.calls.borrow().clone()
        }
    }

    impl CommandRunner for MockRunner {
        fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, CoreError> {
            self.calls.borrow_mut().push((
                program.to_string(),
                args.iter().map(|s| (*s).to_string()).collect(),
            ));
            self.responses
                .borrow_mut()
                .pop_front()
                .expect("MockRunner ran out of scripted responses")
        }
    }
}
