use super::{LanguageEntry, MasonEntry, ServerEntry};

/// Language entry for the [Rust] programming language.
///
/// [Rust]: https://rust-lang.org/
pub static LANGUAGE: LanguageEntry = LanguageEntry { name: "rust" };

/// Server entry for the [rust-analyzer] LSP.
///
/// [rust-analyzer]: https://rust-analyzer.github.io/
pub static RUST_ANALYZER: ServerEntry = ServerEntry {
    name: "rust-analyzer",
    language: &LANGUAGE,
    override_var: "CODEINTEL_RUST_ANALYZER",
    mason: MasonEntry {
        package: "rust-analyzer",
        bin: "rust-analyzer",
        binary_prefix: "rust-analyzer-",
    },
    path_name: "rust-analyzer",
    root_markers: &["Cargo.toml"],
};
