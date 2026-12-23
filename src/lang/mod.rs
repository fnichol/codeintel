//! The languages and servers `codeintel` knows. Each language has its own file.

pub mod rust;

pub struct LanguageEntry {
    pub name: &'static str,
}

/// Where Mason puts a server.
pub struct MasonEntry {
    /// The folder under `packages/`, and the name in the install hint.
    pub package: &'static str,
    /// The file under `bin/`.
    pub bin: &'static str,
    /// What the binary's name starts with in the package folder. The rest is the platform.
    pub binary_prefix: &'static str,
}

pub struct ServerEntry {
    pub name: &'static str,
    pub language: &'static LanguageEntry,
    pub override_var: &'static str,
    pub mason: MasonEntry,
    pub path_name: &'static str,
    pub root_markers: &'static [&'static str],
}

pub static LANGUAGES: &[&LanguageEntry] = &[&rust::LANGUAGE];
pub static SERVERS: &[&ServerEntry] = &[&rust::RUST_ANALYZER];

/// A language's servers, in table order.
pub fn servers_for(language: &LanguageEntry) -> impl Iterator<Item = &'static ServerEntry> {
    SERVERS
        .iter()
        .copied()
        .filter(move |server| server.language.name == language.name)
}
