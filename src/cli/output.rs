//! What gets printed, and where.

use std::{
    collections::BTreeMap,
    io::{self, Write},
};

use serde::Serialize;

use super::error::{CommandError, ErrorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Compact,
    Json,
}

/// What a line means. Compact output shows the symbol, JSON the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Label {
    Ready,
    Warning,
    Busy,
    Idle,
    Failed,
}

impl Label {
    pub fn symbol(self) -> char {
        match self {
            Self::Ready => '✓',
            Self::Warning => '⚠',
            Self::Busy => '⠋',
            Self::Idle => '○',
            Self::Failed => '✗',
        }
    }
}

/// Pretty-printed, with a final newline.
pub fn to_json(value: &impl Serialize) -> String {
    let json = serde_json::to_string_pretty(value).expect("reports hold only strings and lists");
    json + "\n"
}

pub fn render_error(error: &CommandError, mode: OutputMode) -> String {
    match mode {
        OutputMode::Compact => {
            let mut text = format!("error: {}\n", error.message);
            for hint in &error.hints {
                text += &format!("hint: {hint}\n");
            }
            text
        }
        OutputMode::Json => to_json(&BTreeMap::from([("error", error)])),
    }
}

pub struct Ui {
    mode: OutputMode,
}

impl Ui {
    pub fn new(mode: OutputMode) -> Self {
        Self { mode }
    }

    pub fn mode(&self) -> OutputMode {
        self.mode
    }

    /// Writes all of `text` to stdout and flushes it.
    pub fn write_stdout(&mut self, text: &str) -> Result<(), CommandError> {
        let mut stdout = io::stdout().lock();
        stdout.write_all(text.as_bytes())?;
        Ok(stdout.flush()?)
    }

    /// Compact goes to stderr, JSON to stdout. Prints nothing for `BrokenPipe`. Ignores write errors.
    pub fn report_error(&mut self, error: &CommandError) {
        if error.kind == ErrorKind::BrokenPipe {
            return;
        }
        let text = render_error(error, self.mode);
        let _ = match self.mode {
            OutputMode::Compact => io::stderr().write_all(text.as_bytes()).map_err(Into::into),
            OutputMode::Json => self.write_stdout(&text),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_have_symbols_and_names() {
        let labels = [
            Label::Ready,
            Label::Warning,
            Label::Busy,
            Label::Idle,
            Label::Failed,
        ];
        assert_eq!(labels.map(Label::symbol), ['✓', '⚠', '⠋', '○', '✗']);
        assert_eq!(
            serde_json::to_string(&labels).unwrap(),
            r#"["ready","warning","busy","idle","failed"]"#
        );
    }

    #[test]
    fn errors_carry_hints_in_both_forms() {
        let error = CommandError::user("not a folder: /nope").hinted("try another");
        insta::assert_snapshot!(render_error(&error, OutputMode::Compact), @r"
        error: not a folder: /nope
        hint: try another
        ");
        insta::assert_snapshot!(render_error(&error, OutputMode::Json), @r#"
        {
          "error": {
            "kind": "user",
            "message": "not a folder: /nope",
            "hints": [
              "try another"
            ]
          }
        }
        "#);
    }
}
