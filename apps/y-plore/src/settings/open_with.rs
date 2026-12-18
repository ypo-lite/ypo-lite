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
//! applications). `args` is the command line, `%1` standing for the file
//! (quoted); empty is `"%1"`. `confirm` (default `yes`) asks before opening a
//! file through `<no-extension>` or `<unknown>`; a file named in a `<program>`
//! opens without asking.
//!
//! **Which rule.** A `<program>` with the file's extension, the first one;
//! otherwise, for an extension Windows has no program for, `<unknown>`; a file
//! with no extension takes `<no-extension>`. Anything else opens as Windows
//! says. Only the first `<no-extension>` and the first `<unknown>` count.

use std::path::{Path, PathBuf};

use y_core::xml::{Element, kept};

use super::{Loaded, warn};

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
    Program {
        program: &'a Program,
        confirm: bool,
    },
}

/// The extension of `name`, lower case: after the last dot, none when the
/// name has no dot or ends with it.
pub fn extension_of(name: &str) -> Option<String> {
    let (_, extension) = name.rsplit_once('.')?;
    (!extension.is_empty()).then(|| extension.to_lowercase())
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
                matches!(&rule.target, Target::Extensions(list) if list.contains(&extension))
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

impl Program {
    /// What to run and with which command line to open `file`: `path` as
    /// written, or next to the running executable when it is a bare name
    /// that is there.
    pub fn command(&self, file: &Path) -> (String, String) {
        let quoted = format!("\"{}\"", file.display());
        let arguments = if self.args.trim().is_empty() {
            quoted
        } else {
            self.args.replace("%1", &quoted)
        };
        (self.resolved_path(), arguments)
    }

    fn resolved_path(&self) -> String {
        let bare = !self.path.contains(['\\', '/']);
        if bare && let Some(own) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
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

/// Reads `<open-with>` into `loaded`.
pub(super) fn read(section: Element<'_>, loaded: &mut Loaded) {
    for (name, _) in section.attributes() {
        warn(
            loaded,
            format!("unknown setting \"{name}\" in <open-with>"),
            section.line(),
        );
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
        let is_program = |way: Way<'_>, confirm| matches!(way, Way::Program { confirm: c, .. } if c == confirm);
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
}

#[cfg(test)]
mod round_trip {
    use crate::settings::{Settings, edit::Draft};

    #[test]
    fn a_save_keeps_the_rules_their_comments_and_unread_attributes() {
        let file = r#"<y-plore>
  <open-with>
    <!-- code -->
    <program extensions="rs md" path="y-dit" mine="1"/>
    <unknown path="y-dit" args="%1" confirm="no"/>
  </open-with>
</y-plore>"#;
        let loaded = Settings::parse(file);
        assert!(loaded.warnings.iter().all(|w| w.contains("mine")));
        let xml = Draft::from(loaded.clone()).to_xml();
        assert!(xml.contains("<!-- code -->") && xml.contains(r#"mine="1""#), "{xml}");
        let again = Settings::parse(&xml);
        assert_eq!(again.settings.open_with, loaded.settings.open_with);
    }
}
