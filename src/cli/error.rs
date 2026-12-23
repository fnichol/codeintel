//! Errors as the caller sees them.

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
    /// `codeintel` itself failed.
    Internal,
}

impl ErrorKind {
    /// 2 is missing here because clap uses it for bad usage.
    pub fn exit_code(self) -> u8 {
        match self {
            Self::User => 1,
            Self::ServerUnavailable => 3,
            Self::BrokenPipe => 141, // what a shell reports for SIGPIPE
            Self::Internal => 255,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CommandError {
    pub kind: ErrorKind,
    pub message: String,
    pub hints: Vec<String>,
}

impl CommandError {
    pub fn user(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::User, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }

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
