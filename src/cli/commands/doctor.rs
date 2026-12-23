//! `codeintel doctor`: which server binaries the project gets, and whether they run.

use std::path::Path;

use serde::Serialize;

use crate::{
    cli::{
        error::CommandError,
        helper::CommandHelper,
        output::{Label, OutputMode, Ui, to_json},
    },
    lang::{SERVERS, ServerEntry, servers_for},
    project::languages_at,
    resolve::{Resolution, resolve_on_path, resolve_server},
};

/// Check which language servers this project gets, and whether they run
#[derive(clap::Args)]
pub struct DoctorArgs {}

#[derive(Debug, Serialize)]
pub struct DoctorReport {
    pub project_root: String,
    pub servers: Vec<ToolReport>,
    pub ast_grep: ToolReport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Found,
    Missing,
    Broken,
}

#[derive(Debug, Serialize)]
pub struct ToolReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<&'static str>,
    name: &'static str,
    state: State,
    label: Label,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    binary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    hints: Vec<String>,
}

impl ToolReport {
    pub fn server(server: &'static ServerEntry, resolution: Resolution) -> Self {
        let package = server.mason.package;
        let install =
            format!("install the Mason package `{package}` (in NeoVim, `:MasonInstall {package}`)");
        Self {
            language: Some(server.language.name),
            ..Self::new(server.name, resolution, "not in Mason or on PATH", install)
        }
    }

    pub fn ast_grep(resolution: Resolution) -> Self {
        let install = "install `ast-grep` with your package manager, or run `mise use -g ast-grep`";
        Self::new("ast-grep", resolution, "not on PATH", install.into())
    }

    /// `looked_in` and `install` are the reason and the hint when there's no binary.
    fn new(name: &'static str, resolution: Resolution, looked_in: &str, install: String) -> Self {
        let (state, candidate, version, reason) = match resolution {
            Resolution::Found { candidate, version } => {
                (State::Found, Some(candidate), Some(version), None)
            }
            Resolution::Broken { candidate, reason } => (
                State::Broken,
                Some(candidate),
                None,
                Some(reason.to_string()),
            ),
            Resolution::Missing => (State::Missing, None, None, Some(looked_in.to_string())),
        };
        Self {
            language: None,
            name,
            state,
            label: match state {
                State::Found => Label::Ready,
                State::Missing | State::Broken => Label::Failed,
            },
            source: candidate.as_ref().map(|c| c.source.to_string()),
            version,
            binary: candidate.map(|c| display(&c.binary)),
            reason,
            hints: match state {
                State::Missing => vec![install],
                State::Found | State::Broken => vec![],
            },
        }
    }
}

pub fn cmd_doctor(
    ui: &mut Ui,
    helper: &CommandHelper,
    _args: &DoctorArgs,
) -> Result<(), CommandError> {
    let root = helper.project_root()?;
    let inputs = helper.resolve_inputs();
    // shortcut: languages without a marker at the root are left out, even if looked up before, slice 4.2.
    let servers = languages_at(root)
        .into_iter()
        .flat_map(servers_for)
        .map(|server| ToolReport::server(server, resolve_server(server, root, inputs)))
        .collect();
    let report = DoctorReport {
        project_root: display(root),
        servers,
        ast_grep: ToolReport::ast_grep(resolve_on_path("ast-grep", root, inputs)),
    };
    ui.write_stdout(&match ui.mode() {
        OutputMode::Compact => render_compact(&report),
        OutputMode::Json => to_json(&report),
    })
}

pub fn render_compact(report: &DoctorReport) -> String {
    let mut text = format!("project: {}\n", report.project_root);
    if report.servers.is_empty() {
        let markers: Vec<_> = SERVERS
            .iter()
            .flat_map(|s| s.root_markers)
            .copied()
            .collect();
        text += &format!(
            "no supported language at the project root (looked for {})\n",
            markers.join(", ")
        );
    }
    for tool in report.servers.iter().chain([&report.ast_grep]) {
        text += &render_tool(tool);
    }
    text
}

fn render_tool(tool: &ToolReport) -> String {
    let [source, version, binary, reason] =
        [&tool.source, &tool.version, &tool.binary, &tool.reason]
            .map(|field| field.as_deref().unwrap_or_default());
    let head = format!("{} {}", tool.label.symbol(), tool.name);
    let mut text = match tool.state {
        State::Found => format!("{head} found: {source}, {version}\n  {binary}\n"),
        State::Missing => format!("{head} missing: {reason}\n"),
        State::Broken => format!("{head} broken: {reason}\n  {binary} ({source})\n"),
    };
    for hint in &tool.hints {
        text += &format!("  hint: {hint}\n");
    }
    text
}

/// Lossy, so an odd file name can't make the JSON fail.
fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{
        lang::rust::RUST_ANALYZER,
        resolve::{Candidate, Source, probe::Broken},
    };

    fn trouble() -> DoctorReport {
        DoctorReport {
            project_root: "/w".into(),
            servers: vec![ToolReport::server(
                &RUST_ANALYZER,
                Resolution::Broken {
                    candidate: Candidate {
                        binary: "/m/rust-analyzer".into(),
                        source: Source::Mason,
                    },
                    reason: Broken::TimedOut(Duration::from_secs(5)),
                },
            )],
            ast_grep: ToolReport::ast_grep(Resolution::Missing),
        }
    }

    #[test]
    fn trouble_in_compact_form() {
        insta::assert_snapshot!(render_compact(&trouble()), @r"
        project: /w
        ✗ rust-analyzer broken: no answer to --version within 5s
          /m/rust-analyzer (Mason)
        ✗ ast-grep missing: not on PATH
          hint: install `ast-grep` with your package manager, or run `mise use -g ast-grep`
        ");
    }

    #[test]
    fn trouble_as_json() {
        insta::assert_snapshot!(to_json(&trouble()), @r#"
        {
          "project_root": "/w",
          "servers": [
            {
              "language": "rust",
              "name": "rust-analyzer",
              "state": "broken",
              "label": "failed",
              "source": "Mason",
              "binary": "/m/rust-analyzer",
              "reason": "no answer to --version within 5s",
              "hints": []
            }
          ],
          "ast_grep": {
            "name": "ast-grep",
            "state": "missing",
            "label": "failed",
            "reason": "not on PATH",
            "hints": [
              "install `ast-grep` with your package manager, or run `mise use -g ast-grep`"
            ]
          }
        }
        "#);
    }

    #[test]
    fn no_language_says_what_it_looked_for() {
        let report = DoctorReport {
            project_root: "/w".into(),
            servers: vec![],
            ast_grep: ToolReport::ast_grep(Resolution::Found {
                candidate: Candidate {
                    binary: "/usr/bin/ast-grep".into(),
                    source: Source::Path,
                },
                version: "0.51.1".into(),
            }),
        };
        insta::assert_snapshot!(render_compact(&report), @r"
        project: /w
        no supported language at the project root (looked for Cargo.toml)
        ✓ ast-grep found: PATH, 0.51.1
          /usr/bin/ast-grep
        ");
    }
}
