//! The language of a document: from its file's extension, or chosen by hand.
//! It says whether the text is coloured and how a wrapped line goes on.

use std::path::Path;

use y_text::lexer::{Syntax, syntax_of};

/// A language's name and the extensions of its files.
const LANGUAGES: &[(&str, &[&str])] = &[
    ("Plain text", &["txt", "text", "log"]),
    ("Markdown", &["md", "markdown"]),
    ("C", &["c", "h"]),
    ("C#", &["cs"]),
    ("C++", &["cc", "cpp", "hpp"]),
    ("Go", &["go"]),
    ("Java", &["java"]),
    ("JavaScript", &["js", "mjs", "jsx"]),
    ("JSON", &["json"]),
    ("Kotlin", &["kt"]),
    ("PHP", &["php"]),
    ("Python", &["py"]),
    ("Rust", &["rs"]),
    ("Swift", &["swift"]),
    ("TOML", &["toml"]),
    ("TypeScript", &["ts", "tsx"]),
    (
        "XML",
        &[
            "xml", "xaml", "svg", "csproj", "vcxproj", "props", "targets", "manifest", "config",
            "resx",
        ],
    ),
    ("HTML", &["html", "htm"]),
    ("CSS", &["css"]),
    ("PowerShell", &["ps1", "psm1", "psd1"]),
    ("Shell", &["sh", "bash", "zsh"]),
    ("Batch", &["bat", "cmd"]),
    ("SQL", &["sql"]),
    ("YAML", &["yml", "yaml"]),
    ("INI", &["ini", "cfg", "properties", "editorconfig"]),
];

/// One of the languages known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Language(usize);

impl Language {
    pub const PLAIN: Self = Self(0);
    pub const MARKDOWN: Self = Self(1);

    /// Every language, plain text first.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..LANGUAGES.len()).map(Self)
    }

    /// The one called `name`.
    pub const fn named(name: &str) -> Self {
        let mut at = 0;
        while at < LANGUAGES.len() {
            if same(LANGUAGES[at].0.as_bytes(), name.as_bytes()) {
                return Self(at);
            }
            at += 1;
        }
        panic!("no such language");
    }

    /// The one a settings file calls `name`, whatever its case.
    pub fn find(name: &str) -> Option<Self> {
        let at = LANGUAGES
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(name));
        at.map(Self)
    }

    /// The language of the file at `path`: plain text if its extension says
    /// nothing.
    pub fn of(path: &Path) -> Self {
        let Some(extension) = path.extension().and_then(|e| e.to_str()) else {
            return Self::PLAIN;
        };
        let found = LANGUAGES
            .iter()
            .position(|(_, all)| all.iter().any(|e| e.eq_ignore_ascii_case(extension)));
        found.map_or(Self::PLAIN, Self)
    }

    pub fn name(self) -> &'static str {
        LANGUAGES[self.0].0
    }

    /// Whether it is code, not prose (plain text, Markdown): a wrapped line
    /// goes on under its indent, and the indentation is looked for.
    pub fn is_code(self) -> bool {
        self != Self::PLAIN && self != Self::MARKDOWN
    }

    /// What colours it; none for plain text.
    pub fn syntax(self) -> Option<&'static Syntax> {
        syntax_of(LANGUAGES[self.0].1[0])
    }
}

/// `==` of two byte strings, usable in a `const`.
const fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut at = 0;
    while at < a.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use y_text::lexer;

    #[test]
    fn all_but_plain_text_is_coloured() {
        for (at, (name, extensions)) in LANGUAGES.iter().enumerate() {
            assert_eq!(Language::named(name), Language(at));
            for extension in *extensions {
                let coloured = Language(at) != Language::PLAIN;
                assert_eq!(lexer::handles(extension), coloured, "{extension}");
            }
        }
        assert_eq!(Language::of(Path::new("a.RS")).name(), "Rust");
        assert_eq!(Language::of(Path::new("README")), Language::PLAIN);
    }
}
