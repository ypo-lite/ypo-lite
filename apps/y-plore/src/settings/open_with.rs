//! `<open-with>` of `y-plore.xml`: the programs that open files in place of
//! the ones Windows has registered (`docs/design/open-with.md`).
//!
//! ```xml
//! <open-with>
//!   <program extensions="rs toml md" path="y-dit" args="%1"/>
//!   <no-extension path="y-dit" confirm="no"/>
//!   <unknown path="y-dit" confirm="yes"/>
//! </open-with>
//! ```
//!
//! `path` is a program's path, or a bare name: `y-dit` is looked for next to
//! `y-plore.exe` first, then where Windows looks (the `PATH`, the registered
//! applications). `args` is the command line, empty meaning `"%1"`; in it
//! `%1` (and `%*`, the files opened together) is the file, `%d` its folder,
//! `%n` its name, all quoted, and `%%` a percent sign. `confirm` (default `yes`) asks before opening a
//! file through `<no-extension>` or `<unknown>`; a file named in a `<program>`
//! opens without asking.
//!
//! **Which rule.** A `<program>` with the file's extension, the first one;
//! otherwise, for an extension Windows has no program for, `<unknown>`; a file
//! with no extension takes `<no-extension>`. Anything else opens as Windows
//! says. Only the first `<no-extension>` and the first `<unknown>` count.

use std::borrow::Cow;
use std::ops::Range;
use std::path::{Path, PathBuf};

use y_core::xml::{Element, kept};

use super::{Loaded, OPEN_ASK_ABOVE, warn};

/// The attributes of an entry, in the order they are written.
pub(super) const PROGRAM_ATTRS: &[&str] = &["extensions", "path", "args", "confirm"];
const OTHER_ATTRS: &[&str] = &["path", "args", "confirm"];

/// What the entry's attributes are, by element: `program` reads
/// `extensions`, the others do not.
pub(super) fn attrs(target: &Target) -> &'static [&'static str] {
    match target {
        Target::Extensions(_) => PROGRAM_ATTRS,
        _ => OTHER_ATTRS,
    }
}

/// Which files a rule is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// These extensions, lower case, without the dot.
    Extensions(Vec<String>),
    /// A name with no extension.
    NoExtension,
    /// An extension Windows has no program for.
    Unknown,
}

impl Target {
    /// The element's name in the file.
    pub fn element(&self) -> &'static str {
        match self {
            Target::Extensions(_) => "program",
            Target::NoExtension => "no-extension",
            Target::Unknown => "unknown",
        }
    }
}

/// A program and its command line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Program {
    pub path: String,
    /// `%1` is the file; empty: just the file.
    pub args: String,
}

/// One entry of `<open-with>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRule {
    pub target: Target,
    pub program: Program,
    /// Ask before opening (`<no-extension>` and `<unknown>`).
    pub confirm: bool,
}

/// How a file opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way<'a> {
    /// As Windows says.
    System,
    /// With this program; `confirm`: after asking.
    Program { program: &'a Program, confirm: bool },
}

/// What a selection of several files does (`docs/design/open-with.md`): the
/// one way they all open, or `None` when they do not: the same `<program>`
/// line, or one extension (or none) for `<unknown>`, `<no-extension>` and
/// Windows' own. No folder is in `names`: the caller refuses those.
pub fn resolve_all<'a>(
    rules: &'a [OpenRule],
    names: &[&str],
    has_association: impl Fn(&str) -> bool,
) -> Option<Way<'a>> {
    let (first, rest) = names.split_first()?;
    let way = resolve(rules, first, &has_association);
    // Is it a `<program>` line, whose extensions may differ?
    let line = matches!(way, Way::Program { program, .. } if rules.iter().any(|rule| {
        matches!(rule.target, Target::Extensions(_)) && std::ptr::eq(&rule.program, program)
    }));
    let extension = extension_of(first);
    let same = |name: &&str| {
        if !line && extension_of(name) != extension {
            return false;
        }
        match (way, resolve(rules, name, &has_association)) {
            (Way::System, Way::System) => true,
            (Way::Program { program: a, .. }, Way::Program { program: b, .. }) => {
                std::ptr::eq(a, b)
            }
            _ => false,
        }
    };
    rest.iter().all(same).then_some(way)
}

/// The extension of `name`, lower case: after the last dot, none when the
/// name has no dot or ends with it. Copied only if it had to be lowered: this
/// runs for every file of a selection.
pub fn extension_of(name: &str) -> Option<Cow<'_, str>> {
    let (_, extension) = name.rsplit_once('.')?;
    let lower = if extension.chars().any(char::is_uppercase) {
        Cow::Owned(extension.to_lowercase())
    } else {
        Cow::Borrowed(extension)
    };
    (!extension.is_empty()).then_some(lower)
}

/// How the file called `name` opens under `rules`; `has_association` tells
/// whether Windows has a program for an extension.
pub fn resolve<'a>(
    rules: &'a [OpenRule],
    name: &str,
    has_association: impl Fn(&str) -> bool,
) -> Way<'a> {
    let first = |wanted: &Target| rules.iter().find(|rule| &rule.target == wanted);
    let way = |rule: &'a OpenRule, confirm| Way::Program {
        program: &rule.program,
        confirm,
    };
    match extension_of(name) {
        Some(extension) => {
            let named = rules.iter().find(|rule| {
                matches!(&rule.target, Target::Extensions(list) if list.iter().any(|e| *e == *extension))
            });
            if let Some(rule) = named {
                return way(rule, false);
            }
            match first(&Target::Unknown) {
                Some(rule) if !has_association(&extension) => way(rule, rule.confirm),
                _ => Way::System,
            }
        }
        None => first(&Target::NoExtension).map_or(Way::System, |rule| way(rule, rule.confirm)),
    }
}

/// The most characters given as arguments: a command line holds 32,767,
/// the program's path included.
const ARGUMENTS_MAX: usize = 30_000;

/// The same for a `.bat` or `.cmd`, which `cmd.exe` runs: its line holds
/// 8,191 characters, the script's path included.
const BATCH_ARGUMENTS_MAX: usize = 7_500;

/// The most characters of arguments `target` can be given.
fn arguments_max(target: &str) -> usize {
    let batch = Path::new(target).extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("bat") || extension.eq_ignore_ascii_case("cmd")
    });
    if batch {
        BATCH_ARGUMENTS_MAX
    } else {
        ARGUMENTS_MAX
    }
}

impl Program {
    /// What to run and with which command line to open `file`: `path` as
    /// written, or next to the running executable when it is a bare name
    /// that is there.
    pub fn command(&self, file: &Path) -> (String, String) {
        (self.target(), self.arguments(&[file]))
    }

    /// How `files` are shared out among the starts that open them with
    /// `target`: one each, unless `args` has `%*`: then as few as the command
    /// line's length allows. Ranges, so that no command line is built before
    /// its start (see [`arguments`](Self::arguments)).
    pub fn starts(&self, target: &str, files: &[String]) -> Vec<Range<usize>> {
        let repeats = many_count(&self.args);
        if repeats == 0 {
            return (0..files.len()).map(|at| at..at + 1).collect();
        }
        let max = arguments_max(target);
        let mut starts = Vec::new();
        let mut from = 0;
        while from < files.len() {
            let mut to = from + 1;
            let mut length = self.arguments(&[Path::new(&files[from])]).len();
            while to < files.len() {
                // What one more file adds to each `%*`.
                let more = (quote(&files[to]).len() + 1) * repeats;
                if length + more > max {
                    break;
                }
                length += more;
                to += 1;
            }
            starts.push(from..to);
            from = to;
        }
        starts
    }

    /// The command line of one start on `files`.
    pub fn arguments(&self, files: &[&Path]) -> String {
        if self.args.trim().is_empty() {
            files
                .first()
                .map(|f| quote(&f.display().to_string()))
                .unwrap_or_default()
        } else {
            expand(&self.args, files)
        }
    }

    /// What to run: `path`, or the program of that name next to the running
    /// executable.
    pub fn target(&self) -> String {
        let bare = !self.path.contains(['\\', '/']);
        if bare
            && let Some(own) = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(Path::to_path_buf))
        {
            let with_exe = |name: &str| -> PathBuf {
                if name.to_lowercase().ends_with(".exe") {
                    own.join(name)
                } else {
                    own.join(format!("{name}.exe"))
                }
            };
            let beside = with_exe(&self.path);
            if beside.is_file() {
                return beside.display().to_string();
            }
        }
        self.path.clone()
    }
}

/// `text` as one argument: in quotes, a trailing backslash doubled so that it
/// does not escape the closing quote (`"C:\"` would).
fn quote(text: &str) -> String {
    let slashes = text.len() - text.trim_end_matches('\\').len();
    format!("\"{text}{}\"", "\\".repeat(slashes))
}

/// How many `%*` `args` has (`%%*` is a percent and a star).
fn many_count(args: &str) -> usize {
    args.split("%%")
        .map(|part| part.matches("%*").count())
        .sum()
}

/// `args` with its placeholders replaced, in one pass (what a name contains
/// is never read as a placeholder): `%1` the first file, `%*` all the files,
/// `%d` the first one's folder, `%n` its name, `%%` a percent sign. All but
/// `%%` are quoted. Any other `%` stays.
fn expand(args: &str, files: &[&Path]) -> String {
    let Some(first) = files.first() else {
        return String::new();
    };
    let whole = |f: &&Path| quote(&f.display().to_string());
    let folder = first
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let name = first
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = String::new();
    let mut chars = args.chars().peekable();
    while let Some(c) = chars.next() {
        let value = match (c, chars.peek()) {
            ('%', Some('1')) => whole(first),
            ('%', Some('*')) => files.iter().map(whole).collect::<Vec<_>>().join(" "),
            ('%', Some('d')) => quote(&folder),
            ('%', Some('n')) => quote(&name),
            ('%', Some('%')) => "%".to_string(),
            _ => {
                out.push(c);
                continue;
            }
        };
        chars.next();
        out.push_str(&value);
    }
    out
}

/// `<open-with launch>`: which process makes a launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LaunchMode {
    /// A helper process (`y-plore --open`) asks the shell.
    #[default]
    Helper,
    /// y-plore starts the program itself (`shell::direct`), the helper doing
    /// what it cannot.
    Direct,
    /// y-plore asks the shell itself: what that loads stays in it.
    Inside,
}

impl LaunchMode {
    const ALL: [Self; 3] = [Self::Helper, Self::Direct, Self::Inside];

    /// The value in the file.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Helper => "helper",
            Self::Direct => "direct",
            Self::Inside => "inside",
        }
    }
}

/// Reads `<open-with>` into `loaded`.
pub(super) fn read(section: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in section.attributes() {
        let what = match name {
            "launch" => match LaunchMode::ALL
                .into_iter()
                .find(|m| m.name() == value.trim())
            {
                Some(mode) => {
                    loaded.settings.open_launch = mode;
                    continue;
                }
                None => format!("launch is \"helper\", \"direct\" or \"inside\", not \"{value}\""),
            },
            "ask-above" => match value.trim().parse::<u8>() {
                Ok(many) if OPEN_ASK_ABOVE.contains(&many) => {
                    loaded.settings.open_ask_above = many;
                    continue;
                }
                _ => format!(
                    "ask-above is a number from {} to {}, not \"{value}\"",
                    OPEN_ASK_ABOVE.start(),
                    OPEN_ASK_ABOVE.end()
                ),
            },
            _ => format!("unknown setting \"{name}\" in <open-with>"),
        };
        warn(loaded, what, section.line());
    }
    let mut rules: Vec<OpenRule> = Vec::new();
    let (items, tail) = kept::walk(section, |element| {
        let line = element.line();
        let name = element.name();
        let mut target = match name {
            "program" => Target::Extensions(Vec::new()),
            "no-extension" => Target::NoExtension,
            "unknown" => Target::Unknown,
            _ => {
                let what = format!(
                    "<{name}> is not expected in <open-with>, <program>, <no-extension> or <unknown> is"
                );
                warn(loaded, what, line);
                return None;
            }
        };
        let (mut path, mut args, mut confirm) = (None, String::new(), true);
        for (attribute, value) in element.attributes() {
            match attribute {
                "extensions" if name == "program" => {
                    let list: Vec<String> = value
                        .split_whitespace()
                        .map(|e| e.trim_start_matches('.').to_lowercase())
                        .filter(|e| !e.is_empty())
                        .collect();
                    target = Target::Extensions(list);
                }
                "path" => path = Some(value.trim().to_string()),
                "args" => args = value.to_string(),
                "confirm" => match element.attr_bool(attribute) {
                    Some(on) => confirm = on,
                    None => warn(
                        loaded,
                        format!("confirm is \"yes\" or \"no\", not \"{value}\""),
                        line,
                    ),
                },
                _ => warn(
                    loaded,
                    format!("unknown setting \"{attribute}\" in <{name}>"),
                    line,
                ),
            }
        }
        if matches!(&target, Target::Extensions(list) if list.is_empty()) {
            warn(
                loaded,
                "a <program> needs extensions: it is ignored".to_string(),
                line,
            );
            return None;
        }
        let Some(path) = path.filter(|p| !p.is_empty()) else {
            warn(
                loaded,
                format!("a <{name}> needs a path: it is ignored"),
                line,
            );
            return None;
        };
        let twice = matches!(target, Target::NoExtension | Target::Unknown)
            && rules.iter().any(|rule| rule.target == target);
        if twice {
            warn(
                loaded,
                format!("a second <{name}>: the first one is used"),
                line,
            );
            return None;
        }
        let attrs = attrs(&target);
        rules.push(OpenRule {
            target,
            program: Program { path, args },
            confirm,
        });
        Some(((), attrs))
    });
    loaded.kept.open_with = items.into_iter().map(|(_, part)| part).collect();
    loaded.kept.section_mut("open-with").tail = tail;
    loaded.settings.open_with = rules;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn rules() -> Vec<OpenRule> {
        Settings::parse(
            r#"<y-plore><open-with>
                <program extensions="RS .toml" path="y-dit"/>
                <no-extension path="y-dit" confirm="no"/>
                <unknown path="y-dit" args="--new %1"/>
            </open-with></y-plore>"#,
        )
        .settings
        .open_with
    }

    #[test]
    fn the_file_reads_its_three_kinds_of_entry() {
        let rules = rules();
        assert_eq!(rules.len(), 3);
        assert_eq!(
            rules[0].target,
            Target::Extensions(vec!["rs".into(), "toml".into()])
        );
        assert!(!rules[1].confirm && rules[2].confirm);
        assert_eq!(rules[2].program.args, "--new %1");
    }

    #[test]
    fn what_is_wrong_is_said_and_left_out() {
        let loaded = Settings::parse(
            r#"<y-plore><open-with x="1">
                <program path="a"/>
                <program extensions="rs"/>
                <unknown path="a" confirm="maybe"/>
                <unknown path="b"/>
                <other/>
            </open-with></y-plore>"#,
        );
        assert_eq!(loaded.settings.open_with.len(), 1);
        assert_eq!(loaded.warnings.len(), 6, "{:#?}", loaded.warnings);
    }

    #[test]
    fn the_rule_follows_the_extension() {
        let rules = rules();
        let none = |_: &str| false;
        let all = |_: &str| true;
        let is_program =
            |way: Way<'_>, confirm| matches!(way, Way::Program { confirm: c, .. } if c == confirm);
        // Named: opens without asking, whatever Windows has.
        assert!(is_program(resolve(&rules, "main.RS", all), false));
        // No extension.
        assert!(is_program(resolve(&rules, "Makefile", all), false));
        assert!(is_program(resolve(&rules, "end.", all), false));
        // Unknown to Windows: asks. Known: Windows'.
        assert!(is_program(resolve(&rules, "a.xyz", none), true));
        assert_eq!(resolve(&rules, "a.pdf", all), Way::System);
        // No rules, no change.
        assert_eq!(resolve(&[], "a.xyz", none), Way::System);
    }

    #[test]
    fn the_command_line_names_the_file() {
        let program = Program {
            path: r"C:\Tools\ed.exe".into(),
            args: "--new %1".into(),
        };
        let (run, arguments) = program.command(Path::new(r"C:\a b\f.txt"));
        assert_eq!(run, r"C:\Tools\ed.exe");
        assert_eq!(arguments, r#"--new "C:\a b\f.txt""#);
        let plain = Program {
            path: "x".into(),
            args: String::new(),
        };
        assert_eq!(plain.command(Path::new("f")).1, "\"f\"");
    }

    #[test]
    fn a_selection_opens_only_one_way() {
        let rules = Settings::parse(
            r#"<y-plore><open-with>
                <program extensions="rs toml" path="ed"/>
                <program extensions="md" path="ed"/>
                <no-extension path="ed"/>
                <unknown path="ed"/>
            </open-with></y-plore>"#,
        )
        .settings
        .open_with;
        let has = |e: &str| e == "txt" || e == "pdf";
        let way = |names: &[&str]| resolve_all(&rules, names, has);
        assert!(matches!(
            way(&["a.rs", "b.toml"]),
            Some(Way::Program { .. })
        ));
        assert_eq!(way(&["a.rs", "b.md"]), None, "two lines");
        assert!(way(&["a.xyz", "b.XYZ"]).is_some());
        assert_eq!(way(&["a.xyz", "b.lock"]), None);
        assert!(way(&["Makefile", "LICENSE"]).is_some());
        assert_eq!(way(&["Makefile", "a.lock"]), None);
        assert_eq!(way(&["a.txt", "b.txt"]), Some(Way::System));
        assert_eq!(way(&["a.txt", "b.pdf"]), None);
        assert_eq!(way(&["a.txt", "b.rs"]), None);
    }

    #[test]
    fn several_files_start_once_each_unless_the_line_takes_them() {
        let lines_of = |path: &str, args: &str, files: &[String]| -> Vec<String> {
            let program = Program {
                path: path.into(),
                args: args.into(),
            };
            let paths: Vec<&Path> = files.iter().map(Path::new).collect();
            program
                .starts(path, files)
                .into_iter()
                .map(|range| program.arguments(&paths[range]))
                .collect()
        };
        let lines = |args: &str, files: &[String]| lines_of("x\\y", args, files);
        let two = ["a".to_string(), "b".to_string()];
        assert_eq!(lines("", &two), ["\"a\"", "\"b\""]);
        assert_eq!(lines("-n %1", &two), ["-n \"a\"", "-n \"b\""]);
        assert_eq!(lines("-n %*", &two), ["-n \"a\" \"b\""]);
        assert_eq!(lines("%%*", &two).len(), 2);
        let long = vec!["a".repeat(10_000); 7];
        let split = lines("%*", &long);
        assert_eq!(split.len(), 4);
        assert!(split.iter().all(|line| line.len() <= ARGUMENTS_MAX));
        // A batch file takes far less.
        let medium = vec!["a".repeat(1_000); 20];
        assert_eq!(lines("%*", &medium).len(), 1);
        let split = lines_of("x\\y.CMD", "%*", &medium);
        assert_eq!(split.len(), 3);
        assert!(split.iter().all(|line| line.len() <= BATCH_ARGUMENTS_MAX));
    }

    #[test]
    fn the_placeholders_are_replaced_in_one_pass() {
        let args = |text: &str, file: &str| {
            Program {
                path: "x".into(),
                args: text.into(),
            }
            .command(Path::new(file))
            .1
        };
        let file = r"C:\a b\f.txt";
        assert_eq!(args("%*", file), r#""C:\a b\f.txt""#);
        assert_eq!(
            args("--cwd %d --title %n", file),
            r#"--cwd "C:\a b" --title "f.txt""#
        );
        assert_eq!(
            args("--width 100%% %1", file),
            r#"--width 100% "C:\a b\f.txt""#
        );
        // What a name holds is not read again, and an unknown % stays.
        assert_eq!(args("%n %z", r"C:\x\%d.txt"), r#""%d.txt" %z"#);
        // A folder ending in a backslash does not swallow the quote.
        assert_eq!(args("%d", r"C:\f.txt"), r#""C:\\""#);
    }
}

#[cfg(test)]
mod round_trip {
    use crate::settings::{LaunchMode, Settings, edit::Draft};

    #[test]
    fn a_save_keeps_the_rules_their_comments_and_unread_attributes() {
        let file = r#"<y-plore>
  <open-with ask-above="3" launch="direct">
    <!-- code -->
    <program extensions="rs md" path="y-dit" mine="1"/>
    <unknown path="y-dit" args="%1" confirm="no"/>
  </open-with>
</y-plore>"#;
        let loaded = Settings::parse(file);
        assert!(loaded.warnings.iter().all(|w| w.contains("mine")));
        let xml = Draft::from(loaded.clone()).to_xml();
        assert!(
            xml.contains("<!-- code -->") && xml.contains(r#"mine="1""#),
            "{xml}"
        );
        let again = Settings::parse(&xml);
        assert_eq!(again.settings.open_with, loaded.settings.open_with);
        assert_eq!(again.settings.open_ask_above, 3);
        assert_eq!(again.settings.open_launch, LaunchMode::Direct);
    }
}
