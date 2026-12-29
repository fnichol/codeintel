//! The knowna and supported languages and servers.

pub mod rust;

/// Registry of all known languages.
///
/// # Implementation Note
///
/// As this type represents a registry, there only needs to be a single instance in memory, and is
/// therefore explicitly a `static` over a `const`.
pub static LANGUAGES: &[&LanguageEntry] = &[&rust::LANGUAGE];

/// Registry of all known servers.
///
/// # Implementation Note
///
/// As this type represents a registry, there only needs to be a single instance in memory, and is
/// therefore explicitly a `static` over a `const`.
pub static SERVERS: &[&ServerEntry] = &[&rust::RUST_ANALYZER];

pub struct LanguageEntry {
    pub name: &'static str,
}

/// An entry representing where [Mason] has installed a server.
///
/// [Mason]: https://github.com/mason-org/mason.nvim
pub struct MasonEntry {
    /// The directory under `packages/` and the name in the install hint
    pub package: &'static str,
    /// The file under `bin/`
    pub bin: &'static str,
    /// The prefix of the binary's file name in the package directory
    pub binary_prefix: &'static str,
}

/// An entry representing an installed server.
pub struct ServerEntry {
    pub name: &'static str,
    pub language: &'static LanguageEntry,
    pub override_var: &'static str,
    pub mason: MasonEntry,
    pub path_name: &'static str,
    pub root_markers: &'static [&'static str],
}

/// A language's servers, in table order.
pub fn servers_for(language: &LanguageEntry) -> impl Iterator<Item = &'static ServerEntry> {
    SERVERS
        .iter()
        .copied()
        .filter(move |server| server.language.name == language.name)
}
