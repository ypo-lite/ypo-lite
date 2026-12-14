//! The languages known to the lexer: a table each.

/// How a language's text is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// Words, strings, comments: most languages.
    Code,
    Css,
    /// XML and HTML (`lexer/markup.rs`).
    Markup,
    /// Prose with marks (`lexer/markdown.rs`).
    Markdown,
}

/// What the lexer knows of a language.
#[derive(Debug)]
pub struct Syntax {
    pub(super) shape: Shape,
    /// What starts a comment to the line's end; the first is the one written.
    line_comments: &'static [&'static str],
    /// They are comments only at the start of a line.
    comments_lead: bool,
    /// Or only after a blank (`$#` and `a#b` are not).
    pub(super) comment_needs_blank: bool,
    pub(super) block: Option<(&'static str, &'static str)>,
    /// Block comments nest.
    pub(super) nests: bool,
    pub(super) quotes: &'static [u8],
    /// The quotes whose strings may go over lines.
    pub(super) multiline: &'static [u8],
    pub(super) escape: Option<u8>,
    /// Nothing is escaped between single quotes.
    pub(super) raw_single: bool,
    /// Three quotes open a string.
    pub(super) triples: bool,
    /// `'x'` is a character (and `'a` may be a lifetime).
    pub(super) characters: bool,
    pub(super) quotes_start_values: bool,
    /// `#include`, `#region`.
    pub(super) directives: bool,
    /// `[section]` lines.
    pub(super) sections: bool,
    /// What ends the key of a `key = value` line.
    pub(super) key_separator: Option<u8>,
    pub(super) dashed_words: bool,
    keywords: &'static [&'static str],
    any_case: bool,
}

impl Syntax {
    /// What comments out a line, if the language has such a thing.
    pub fn line_comment(&self) -> Option<&'static str> {
        self.line_comments.first().copied()
    }

    /// What opens and closes a comment.
    pub fn block_comment(&self) -> Option<(&'static str, &'static str)> {
        self.block
    }

    /// Whether `rest` starts a line comment; `leading`: it is the line's
    /// first text.
    pub(super) fn comment_here(&self, rest: &[u8], leading: bool) -> bool {
        if self.comments_lead != leading {
            return false;
        }
        self.line_comments.iter().any(|token| {
            let token = token.as_bytes();
            let starts =
                rest.len() >= token.len() && rest[..token.len()].eq_ignore_ascii_case(token);
            // `REM` is a word: `remove` is not a comment.
            let whole = !token[0].is_ascii_alphabetic()
                || rest.get(token.len()).is_none_or(u8::is_ascii_whitespace);
            starts && whole
        })
    }

    pub(super) fn is_keyword(&self, word: &[u8]) -> bool {
        self.keywords.iter().any(|k| {
            if self.any_case {
                k.as_bytes().eq_ignore_ascii_case(word)
            } else {
                k.as_bytes() == word
            }
        })
    }
}

const NONE: Syntax = Syntax {
    shape: Shape::Code,
    line_comments: &[],
    comments_lead: false,
    comment_needs_blank: false,
    block: None,
    nests: false,
    quotes: b"\"",
    multiline: b"",
    escape: Some(b'\\'),
    raw_single: false,
    triples: false,
    characters: false,
    quotes_start_values: false,
    directives: false,
    sections: false,
    key_separator: None,
    dashed_words: false,
    keywords: &[],
    any_case: false,
};

/// One list for the C family and the like.
const C_WORDS: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "const",
    "continue",
    "crate",
    "dyn",
    "else",
    "enum",
    "extern",
    "false",
    "fn",
    "for",
    "if",
    "impl",
    "in",
    "let",
    "loop",
    "match",
    "mod",
    "move",
    "mut",
    "pub",
    "ref",
    "return",
    "self",
    "Self",
    "static",
    "struct",
    "super",
    "trait",
    "true",
    "type",
    "unsafe",
    "use",
    "where",
    "while",
    "class",
    "def",
    "import",
    "from",
    "function",
    "func",
    "var",
    "val",
    "null",
    "int",
    "char",
    "void",
    "switch",
    "case",
    "default",
    "do",
    "new",
    "this",
    "try",
    "catch",
    "throw",
    "public",
    "private",
    "protected",
    "namespace",
    "using",
    "package",
    "interface",
];

const C_LIKE: Syntax = Syntax {
    line_comments: &["//"],
    block: Some(("/*", "*/")),
    characters: true,
    keywords: C_WORDS,
    ..NONE
};
const C: Syntax = Syntax {
    directives: true,
    ..C_LIKE
};
const NESTING: Syntax = Syntax {
    nests: true,
    ..C_LIKE
};
const RUST: Syntax = Syntax {
    multiline: b"\"",
    ..NESTING
};
const SCRIPT: Syntax = Syntax {
    quotes: b"\"'`",
    multiline: b"`",
    characters: false,
    ..C_LIKE
};
const PHP: Syntax = Syntax {
    line_comments: &["//", "#"],
    quotes: b"\"'",
    multiline: b"\"'",
    characters: false,
    ..C_LIKE
};
const JSON: Syntax = Syntax {
    characters: false,
    keywords: &["true", "false", "null"],
    ..C_LIKE
};

const PYTHON: Syntax = Syntax {
    line_comments: &["#"],
    quotes: b"\"'",
    triples: true,
    keywords: &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
        "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
        "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "self",
        "True", "try", "while", "with", "yield",
    ],
    ..NONE
};

const SHELL: Syntax = Syntax {
    line_comments: &["#"],
    comment_needs_blank: true,
    quotes: b"\"'",
    multiline: b"\"'",
    raw_single: true,
    keywords: &[
        "if", "then", "elif", "else", "fi", "for", "while", "until", "do", "done", "case", "esac",
        "in", "function", "return", "local", "export", "readonly", "set", "unset", "shift", "exit",
        "echo", "cd", "source",
    ],
    ..NONE
};

const POWERSHELL: Syntax = Syntax {
    line_comments: &["#"],
    comment_needs_blank: true,
    block: Some(("<#", "#>")),
    quotes: b"\"'",
    multiline: b"\"'",
    // A backslash is in every path: PowerShell escapes with a backtick.
    escape: Some(b'`'),
    raw_single: true,
    dashed_words: false,
    any_case: true,
    keywords: &[
        "begin", "break", "catch", "class", "continue", "do", "else", "elseif", "end", "enum",
        "exit", "filter", "finally", "for", "foreach", "function", "if", "in", "param", "process",
        "return", "switch", "throw", "trap", "try", "until", "using", "while", "true", "false",
        "null",
    ],
    ..NONE
};

const BATCH: Syntax = Syntax {
    line_comments: &["REM", "::"],
    comments_lead: true,
    escape: None,
    any_case: true,
    keywords: &[
        "call",
        "cd",
        "copy",
        "defined",
        "del",
        "do",
        "echo",
        "else",
        "endlocal",
        "errorlevel",
        "exist",
        "exit",
        "for",
        "goto",
        "if",
        "in",
        "mkdir",
        "move",
        "not",
        "pause",
        "popd",
        "pushd",
        "set",
        "setlocal",
        "shift",
        "start",
        "type",
    ],
    ..NONE
};

const SQL: Syntax = Syntax {
    line_comments: &["--"],
    block: Some(("/*", "*/")),
    quotes: b"'\"",
    multiline: b"'\"",
    escape: None,
    any_case: true,
    keywords: &[
        "add",
        "all",
        "alter",
        "and",
        "as",
        "asc",
        "begin",
        "between",
        "by",
        "case",
        "check",
        "column",
        "commit",
        "constraint",
        "create",
        "database",
        "default",
        "delete",
        "desc",
        "distinct",
        "drop",
        "else",
        "end",
        "exists",
        "foreign",
        "from",
        "full",
        "group",
        "having",
        "in",
        "index",
        "inner",
        "insert",
        "into",
        "is",
        "join",
        "key",
        "left",
        "like",
        "limit",
        "not",
        "null",
        "on",
        "or",
        "order",
        "outer",
        "primary",
        "procedure",
        "references",
        "right",
        "rollback",
        "select",
        "set",
        "table",
        "then",
        "top",
        "union",
        "unique",
        "update",
        "values",
        "view",
        "when",
        "where",
        "with",
        "int",
        "integer",
        "varchar",
        "text",
        "date",
    ],
    ..NONE
};

const CSS: Syntax = Syntax {
    shape: Shape::Css,
    block: Some(("/*", "*/")),
    quotes: b"\"'",
    dashed_words: true,
    ..NONE
};

const YAML: Syntax = Syntax {
    line_comments: &["#"],
    comment_needs_blank: true,
    quotes: b"\"'",
    quotes_start_values: true,
    key_separator: Some(b':'),
    dashed_words: true,
    keywords: &["true", "false", "null", "yes", "no", "on", "off"],
    any_case: true,
    ..NONE
};

const INI: Syntax = Syntax {
    line_comments: &[";", "#"],
    comments_lead: true,
    escape: None,
    sections: true,
    key_separator: Some(b'='),
    dashed_words: true,
    keywords: &["true", "false", "yes", "no", "on", "off"],
    any_case: true,
    ..NONE
};

const TOML: Syntax = Syntax {
    line_comments: &["#"],
    quotes: b"\"'",
    raw_single: true,
    triples: true,
    sections: true,
    key_separator: Some(b'='),
    dashed_words: true,
    keywords: &["true", "false"],
    ..NONE
};

const MARKUP: Syntax = Syntax {
    shape: Shape::Markup,
    block: Some(("<!--", "-->")),
    ..NONE
};

const MARKDOWN: Syntax = Syntax {
    shape: Shape::Markdown,
    block: Some(("<!--", "-->")),
    ..NONE
};

/// The extensions of each syntax.
const BY_EXTENSION: &[(&[&str], Syntax)] = &[
    (&["c", "h", "cc", "cpp", "hpp", "cs"], C),
    (&["rs"], RUST),
    (&["kt", "swift"], NESTING),
    (&["java", "go"], C_LIKE),
    (&["js", "mjs", "jsx", "ts", "tsx"], SCRIPT),
    (&["php"], PHP),
    (&["json"], JSON),
    (&["py"], PYTHON),
    (&["toml"], TOML),
    (
        &[
            "xml", "xaml", "svg", "csproj", "vcxproj", "props", "targets", "manifest", "config",
            "resx", "html", "htm",
        ],
        MARKUP,
    ),
    (&["css"], CSS),
    (&["md", "markdown"], MARKDOWN),
    (&["ps1", "psm1", "psd1"], POWERSHELL),
    (&["sh", "bash", "zsh"], SHELL),
    (&["bat", "cmd"], BATCH),
    (&["sql"], SQL),
    (&["yml", "yaml"], YAML),
    (&["ini", "cfg", "properties", "editorconfig"], INI),
];

/// The names a fence is given that are not extensions.
const NAMES: &[(&str, &str)] = &[
    ("rust", "rs"),
    ("python", "py"),
    ("javascript", "js"),
    ("typescript", "ts"),
    ("c++", "cpp"),
    ("csharp", "cs"),
    ("c#", "cs"),
    ("golang", "go"),
    ("kotlin", "kt"),
    ("jsonc", "json"),
    ("shell", "sh"),
    ("powershell", "ps1"),
    ("batch", "bat"),
];

/// Where the syntax of the fence called `name` is in the list; none for a
/// name not known, and for Markdown in Markdown.
pub(super) fn fenced(name: &str) -> Option<u8> {
    let extension = NAMES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .map_or(name, |&(_, extension)| extension);
    let at = BY_EXTENSION
        .iter()
        .position(|(all, _)| all.iter().any(|e| e.eq_ignore_ascii_case(extension)))?;
    (BY_EXTENSION[at].1.shape != Shape::Markdown).then_some(at as u8)
}

pub(super) fn at(language: u8) -> Option<&'static Syntax> {
    BY_EXTENSION
        .get(usize::from(language))
        .map(|(_, syntax)| syntax)
}

/// The syntax of the code a fence calls `name` (`rust`, `rs`, `c++`).
pub fn syntax_named(name: &str) -> Option<&'static Syntax> {
    fenced(name).and_then(at)
}

/// The syntax of the files with this extension; none for plain text, whose
/// words and quotes would be taken for keywords and strings.
pub fn syntax_of(extension: &str) -> Option<&'static Syntax> {
    BY_EXTENSION
        .iter()
        .find(|(all, _)| all.iter().any(|e| e.eq_ignore_ascii_case(extension)))
        .map(|(_, syntax)| syntax)
}

/// Whether text with this file extension is coloured at all.
pub fn handles(extension: &str) -> bool {
    syntax_of(extension).is_some()
}
