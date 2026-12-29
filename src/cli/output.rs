//! Output formatting and targeting.

use std::{
    collections::BTreeMap,
    io::{self, Write},
};

use serde::Serialize;

use super::error::{CommandError, ErrorKind};

/// Output mode target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    /// A tersely formatted output, intended for humans.
    Compact,
    /// A pure JSON output for machine consumption.
    Json,
}

/// Semantic label for a line of output.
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
    /// Returns a symbol representation for this label as a `char`.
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

/// Generates a pretty-printed JSON string with a final newline from the given value.
pub fn to_json(value: &impl Serialize) -> String {
    let json = serde_json::to_string_pretty(value).expect("reports hold only strings and lists");
    json + "\n"
}

/// Generates an error string for the given `CommandError` suitable for the provided `OutputMode`.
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

/// Command line user interface formatting and output.
pub struct Ui {
    mode: OutputMode,
}

impl Ui {
    /// Builds a new `Ui`.
    pub fn new(mode: OutputMode) -> Self {
        Self { mode }
    }

    /// Gets the output mode.
    pub fn mode(&self) -> OutputMode {
        self.mode
    }

    /// Writes the text to the `stdout` stream and flushes it.
    pub fn write_stdout(&mut self, text: &str) -> Result<(), CommandError> {
        let mut stdout = io::stdout().lock();
        stdout.write_all(text.as_bytes())?;
        Ok(stdout.flush()?)
    }

    /// Writes an error report, if appropriate.
    pub fn report_error(&mut self, error: &CommandError) {
        // Don't print anything for a broken pipe
        if error.kind == ErrorKind::BrokenPipe {
            return;
        }

        let text = render_error(error, self.mode);

        let _ = match self.mode {
            // Compact is printed to the `stderr` stream
            OutputMode::Compact => io::stderr().write_all(text.as_bytes()).map_err(Into::into),
            // Json is printed to the `stdout` stream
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
