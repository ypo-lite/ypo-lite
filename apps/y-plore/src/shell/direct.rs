//! `<open-with launch="direct">`: the command line Windows has for a file,
//! looked up here so that the program can be started with `CreateProcess`.
//! Reading the association loads nothing the explorer does not already have.
//!
//! Only the plain cases are read. Anything else (a COM handler, DDE, a file
//! that runs as code, a command this does not understand) gives `None`, and
//! the launch goes to the helper (`openhost`).

use y_core::shell::{Association, association};

/// A program and its command line.
#[derive(Debug, PartialEq, Eq)]
pub struct Start {
    pub program: String,
    pub arguments: String,
}

/// Files the shell checks or interprets before they run: never direct.
const RUNS_AS_CODE: &[&str] = &[
    "appref-ms",
    "application",
    "bat",
    "cmd",
    "com",
    "cpl",
    "exe",
    "hta",
    "jar",
    "js",
    "jse",
    "lnk",
    "msc",
    "msi",
    "msp",
    "pif",
    "ps1",
    "reg",
    "scr",
    "url",
    "vbe",
    "vbs",
    "wsf",
    "wsh",
];

/// The start that opens `file` as Windows would, if it is a plain one.
pub fn system_start(file: &str) -> Option<Start> {
    let name = file.rsplit(['\\', '/']).next()?;
    let (_, extension) = name.rsplit_once('.')?;
    let extension = extension.to_lowercase();
    if RUNS_AS_CODE.contains(&extension.as_str()) {
        return None;
    }
    let handled = [Association::DelegateExecute, Association::Dde];
    if handled
        .into_iter()
        .any(|kind| association(&extension, kind).is_some())
    {
        return None;
    }
    parse(&association(&extension, Association::Command)?, file)
}

/// Whether `CreateProcess` can start `target` as it is: an `.exe`, or a bare
/// name it completes. A script's arguments would be read again by `cmd`.
pub fn is_plain_program(target: &str) -> bool {
    let name = target.rsplit(['\\', '/']).next().unwrap_or_default();
    match name.rsplit_once('.') {
        Some((_, extension)) => extension.eq_ignore_ascii_case("exe"),
        None => true,
    }
}

/// `command` (as the registry has it) split, with `file` put in it.
fn parse(command: &str, file: &str) -> Option<Start> {
    let command = command.trim();
    let (program, rest) = match command.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"')?,
        None => {
            // Without quotes the path may hold spaces: it ends at its `.exe`.
            let lower = command.to_ascii_lowercase();
            let end = lower
                .match_indices(".exe")
                .map(|(at, found)| at + found.len())
                .find(|&end| lower[end..].is_empty() || lower[end..].starts_with(' '))?;
            command.split_at(end)
        }
    };
    // `rundll32` reads the rest of its line raw.
    let name = program.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    if program.contains('%') || name.trim_end_matches(".exe") == "rundll32" {
        return None;
    }
    let mut arguments = String::new();
    let mut given = false;
    let mut chars = rest.trim().chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            arguments.push(c);
            continue;
        }
        match chars.next()? {
            '1' | 'l' | 'L' | 'v' | 'V' => {
                given = true;
                if arguments.ends_with('"') {
                    arguments.push_str(file);
                } else {
                    arguments.push_str(&format!("\"{file}\""));
                }
            }
            // Further parameters: there are none.
            '*' | '2'..='9' => {}
            _ => return None,
        }
    }
    given.then(|| Start {
        program: program.to_string(),
        arguments: arguments.trim_end().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Start, is_plain_program, parse, system_start};

    const FILE: &str = r"C:\films\a b.mkv";

    fn start(program: &str, arguments: &str) -> Option<Start> {
        Some(Start {
            program: program.to_string(),
            arguments: arguments.to_string(),
        })
    }

    #[test]
    fn a_quoted_command_takes_the_file() {
        assert_eq!(
            parse(r#""C:\VLC\vlc.exe" --started-from-file "%1""#, FILE),
            start(
                r"C:\VLC\vlc.exe",
                r#"--started-from-file "C:\films\a b.mkv""#
            ),
        );
    }

    #[test]
    fn an_unquoted_program_and_placeholder_get_what_they_lack() {
        assert_eq!(
            parse(r"C:\Program Files\x\x.exe %L %*", FILE),
            start(r"C:\Program Files\x\x.exe", r#""C:\films\a b.mkv""#),
        );
    }

    #[test]
    fn what_is_not_understood_is_left_to_windows() {
        for command in [
            r#"rundll32.exe "C:\v.dll", View %1"#,
            r#""C:\x.exe" /dde"#,
            r#""C:\x.exe" %I"#,
            r#""%1" %*"#,
            r"C:\x %1",
        ] {
            assert_eq!(parse(command, FILE), None, "{command}");
        }
    }

    #[test]
    fn what_runs_as_code_is_never_direct() {
        assert_eq!(system_start(r"C:\a\setup.EXE"), None);
        assert_eq!(system_start(r"C:\a\run.bat"), None);
        assert_eq!(system_start(r"C:\a\Makefile"), None);
    }

    #[test]
    fn only_an_exe_or_a_bare_name_is_a_plain_program() {
        assert!(is_plain_program(r"C:\VLC\vlc.EXE"));
        assert!(is_plain_program("y-dit"));
        assert!(!is_plain_program(r"C:\tools\open.cmd"));
    }
}
