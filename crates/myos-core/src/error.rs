use std::fmt;

#[derive(Debug)]
pub enum CoreError {
    InvalidInput(String),
    CommandFailed {
        program: String,
        code: Option<i32>,
        stderr: String,
    },
    Io {
        context: String,
        source: std::io::Error,
    },
    Parse(String),
    NotFound(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(msg) => write!(f, "invalid input: {msg}"),
            Self::CommandFailed {
                program,
                code,
                stderr,
            } => write!(
                f,
                "command `{program}` failed (exit {:?}): {}",
                code,
                stderr.trim()
            ),
            Self::Io { context, source } => write!(f, "I/O error ({context}): {source}"),
            Self::Parse(msg) => write!(f, "parse error: {msg}"),
            Self::NotFound(msg) => write!(f, "not found: {msg}"),
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
