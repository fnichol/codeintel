//! User facing errors for program.

use std::io;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The caller asked for something wrong, such as a bad path.
    User,
    /// A server exists for the language but can't answer. The signal to fall back, and to say so.
    ServerUnavailable,
    BrokenPipe,
    /// Internal program or business logic failed.
    Internal,
}

impl ErrorKind {
    /// Gets the exit code associated with the error.
    ///
    /// Note that exit code `2` is missing here as `clap` uses it for bad usage.
    pub fn exit_code(self) -> u8 {
        match self {
            Self::User => 1,
            Self::ServerUnavailable => 3,
            Self::BrokenPipe => 141, // what a shell reports for SIGPIPE
            Self::Internal => 255,
        }
    }
}

/// Error when running a command with context and information for a user.
#[derive(Debug, Clone, Serialize)]
pub struct CommandError {
    /// Error kind
    pub kind: ErrorKind,
    /// Error message
    pub message: String,
    /// User hints to help them resolve any issues
    pub hints: Vec<String>,
}

impl CommandError {
    /// Builds a new user error.
    pub fn user(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::User, message)
    }

    /// Builds a new internal error.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }

    /// Adds a hint to this error.
    pub fn hinted(mut self, hint: impl Into<String>) -> Self {
        self.hints.push(hint.into());
        self
    }

    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            hints: Vec::new(),
        }
    }
}

impl From<io::Error> for CommandError {
    fn from(error: io::Error) -> Self {
        let kind = match error.kind() {
            io::ErrorKind::BrokenPipe => ErrorKind::BrokenPipe,
            _ => ErrorKind::Internal,
        };

        Self::new(kind, error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_its_exit_code() {
        assert_eq!(ErrorKind::User.exit_code(), 1);
        assert_eq!(ErrorKind::ServerUnavailable.exit_code(), 3);
        assert_eq!(ErrorKind::BrokenPipe.exit_code(), 141);
        assert_eq!(ErrorKind::Internal.exit_code(), 255);
        assert_eq!(
            CommandError::from(io::Error::from(io::ErrorKind::BrokenPipe)).kind,
            ErrorKind::BrokenPipe
        );
        assert_eq!(
            CommandError::from(io::Error::from(io::ErrorKind::NotFound)).kind,
            ErrorKind::Internal
        );
    }
}
