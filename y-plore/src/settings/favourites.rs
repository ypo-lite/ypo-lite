//! Favourites (phase 4, D3): `<favourites>` in `y-plore.xml`, read with the
//! other settings, and the two edits the app makes to the file itself, as
//! text: one `<folder …/>` line added, or one removed. Everything else in
//! the file (comments, order, layout) is left as it was.
//!
//! ```xml
//! <favourites>
//!   <folder path="C:\Dev" name="Dev" key="Alt+1" icon="code" color="blue"/>
//!   <folder path="D:\Photos"/>
//! </favourites>
//! ```
//!
//! `name` defaults to the folder's name; `key` is optional: the first nine
//! favourites without one get `Alt+1`…`Alt+9`, in order (see [`keys`]).
//! `icon` and `color` give the folder a look (see [`crate::look`]): a names of
//! the catalog of icons and colours (`catalog.rs`).

use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
use y_core::hotkey::Hotkey;
use y_core::xml::{Document, Element};

use super::{FILE_NAME, Loaded};
use crate::look::Look;

/// A key combination for a favourite (as the window's shortcuts see one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The virtual-key code.
    pub key: u16,
}

impl Keys {
    /// `Alt+n`, for n in 1…9.
    pub fn alt_digit(n: usize) -> Keys {
        Keys {
            ctrl: false,
            alt: true,
            shift: false,
            key: u16::from(b'0') + n as u16,
        }
    }

    /// As written: "Ctrl+Alt+F", "Alt+1".
    pub fn label(&self) -> String {
        let mut text = String::new();
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
        ] {
            if on {
                text.push_str(name);
            }
        }
        match self.key {
            k @ (0x30..=0x39 | 0x41..=0x5A) => text.push(char::from(k as u8)),
            k @ 0x70..=0x87 => text.push_str(&format!("F{}", k - 0x6F)),
            k => text.push_str(&format!("#{k}")),
        }
        text
    }
}

/// One favourite folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Favourite {
    pub path: String,
    pub name: String,
    /// Its own key, if the file gives one.
    pub key: Option<Keys>,
    /// Its look (`icon`, `color`), the folder's own if the file gives none.
    pub look: Look,
}

/// The same folder, as favourites compare them: ignoring ASCII case and a
/// trailing separator.
pub fn same_folder(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

/// A folder's name for a new favourite: its last part, or the drive (`C:`).
pub fn default_name(path: &str) -> String {
    let trimmed = path.trim_end_matches('\\');
    match trimmed.rsplit_once('\\') {
        Some((_, last)) if !last.is_empty() => last.to_string(),
        _ => trimmed.to_string(),
    }
}

/// Reads `<favourites>` into `loaded`.
pub(super) fn read(favourites: Element<'_>, loaded: &mut Loaded) {
    for (name, _) in favourites.attributes() {
        loaded.warnings.push(format!(
            "{FILE_NAME}: unknown setting \"{name}\" in <favourites> (line {})",
            favourites.line()
        ));
    }
    for folder in favourites.children() {
        let line = folder.line();
        if folder.name() != "folder" {
            loaded.warnings.push(format!(
                "{FILE_NAME}: <{}> is not a favourite, <folder> is (line {line})",
                folder.name()
            ));
            continue;
        }
        let mut favourite = Favourite {
            path: String::new(),
            name: String::new(),
            key: None,
            look: Look::default(),
        };
        let (mut icon, mut color) = (None, None);
        for (name, value) in folder.attributes() {
            match name {
                "icon" => icon = Some(value),
                "color" => color = Some(value),
                "path" => favourite.path = value.trim().to_string(),
                "name" => favourite.name = value.trim().to_string(),
                "key" => match parse_keys(value) {
                    Some(keys) => favourite.key = Some(keys),
                    None => loaded.warnings.push(format!(
                        "{FILE_NAME}: \"{value}\" is not a key for a favourite, as \"Alt+1\" or \"Ctrl+Alt+D\" (line {line})"
                    )),
                },
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: unknown setting \"{name}\" in <folder> (line {line})"
                )),
            }
        }
        favourite.look = Look::parse(icon, color);
        if favourite.path.is_empty() {
            loaded.warnings.push(format!(
                "{FILE_NAME}: a favourite <folder> needs a path (line {line})"
            ));
            continue;
        }
        if loaded
            .settings
            .favourites
            .iter()
            .any(|f| same_folder(&f.path, &favourite.path))
        {
            loaded.warnings.push(format!(
                "{FILE_NAME}: \"{}\" is a favourite twice; the first one is kept (line {line})",
                favourite.path
            ));
            continue;
        }
        if favourite.name.is_empty() {
            favourite.name = default_name(&favourite.path);
        }
        loaded.settings.favourites.push(favourite);
    }
}

/// A key as written; the Windows key is not one a window can have.
fn parse_keys(text: &str) -> Option<Keys> {
    let hotkey = Hotkey::parse(text)?;
    let modifiers = hotkey.modifiers.0;
    if modifiers & MOD_WIN.0 != 0 {
        return None;
    }
    Some(Keys {
        ctrl: modifiers & MOD_CONTROL.0 != 0,
        alt: modifiers & MOD_ALT.0 != 0,
        shift: modifiers & MOD_SHIFT.0 != 0,
        key: hotkey.key.0,
    })
}

/// Each favourite's key: its own, else `Alt+1`…`Alt+9` for the first nine
/// without one (a digit some favourite took for itself is skipped).
/// In the order of `favourites`; `None` past the ninth.
pub fn keys(favourites: &[Favourite]) -> Vec<Option<Keys>> {
    let taken: Vec<Keys> = favourites.iter().filter_map(|f| f.key).collect();
    let mut digits = (1..=9).map(Keys::alt_digit).filter(|k| !taken.contains(k));
    favourites
        .iter()
        .map(|f| f.key.or_else(|| digits.next()))
        .collect()
}

// --- Editing the file as text ------------------------------------------------

/// Adds `folder` to the favourites of the file at `file` (made if there is
/// none), or removes it: read, changed as text, written atomically. Disk
/// work: on a worker. The error says why nothing changed.
pub fn edit_file(file: &std::path::Path, folder: &str, add_it: bool) -> Result<(), String> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if add_it && error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("Cannot read {}: {error}", file.display())),
    };
    let changed = if add_it {
        add(&text, folder, &default_name(folder))?
    } else {
        remove(&text, folder)?
    };
    crate::state::store::write_atomically(file, &changed)
        .map_err(|error| format!("Cannot write {}: {error}", file.display()))
}

pub(super) fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn folder_line(indent: &str, path: &str, name: &str) -> String {
    let mut line = format!("{indent}<folder path=\"{}\"", escape(path));
    if name != default_name(path) {
        line.push_str(&format!(" name=\"{}\"", escape(name)));
    }
    line.push_str("/>");
    line
}

pub(super) fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// The file's text as lines, and its line ending.
pub(super) fn lines(text: &str) -> (Vec<&str>, &'static str) {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    (text.lines().collect(), newline)
}

pub(super) fn join(lines: &[String], newline: &str) -> String {
    let mut text = lines.join(newline);
    text.push_str(newline);
    text
}

pub(super) fn parsed(text: &str) -> Result<Document, String> {
    Document::parse(text).map_err(|e| {
        format!(
            "{FILE_NAME} is not valid (line {}): {}; it is not changed",
            e.line, e.message
        )
    })
}

/// `text` (the whole file, empty if there is none) with `path` added as the
/// last favourite. An error says why the file is left alone.
pub fn add(text: &str, path: &str, name: &str) -> Result<String, String> {
    if text.trim().is_empty() {
        let line = folder_line("    ", path, name);
        return Ok(format!(
            "<y-plore>\n  <favourites>\n{line}\n  </favourites>\n</y-plore>\n"
        ));
    }
    let document = parsed(text)?;
    let root = document.root();
    let (lines, newline) = lines(text);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let Some(favourites) = root.child("favourites") else {
        // A new block, before the root closes (on a line of its own).
        if let Some(only) = lines.iter().position(|l| l.trim() == "<y-plore/>") {
            out.splice(
                only..=only,
                [
                    "<y-plore>".to_string(),
                    "  <favourites>".to_string(),
                    folder_line("    ", path, name),
                    "  </favourites>".to_string(),
                    "</y-plore>".to_string(),
                ],
            );
            return Ok(join(&out, newline));
        }
        let close = lines.iter().rposition(|l| l.contains("</y-plore>"));
        let Some(close) = close.filter(|&i| lines[i].trim() == "</y-plore>") else {
            return Err(format!(
                "{FILE_NAME}: </y-plore> shares its line; add the favourite in the file"
            ));
        };
        let block = format!("{}  ", indent_of(lines[close]));
        out.splice(
            close..close,
            [
                format!("{block}<favourites>"),
                folder_line(&format!("{block}  "), path, name),
                format!("{block}</favourites>"),
            ],
        );
        return Ok(join(&out, newline));
    };
    if favourites
        .children()
        .any(|f| f.attr("path").is_some_and(|p| same_folder(p, path)))
    {
        return Err(format!("{path} is already a favourite"));
    }
    let open = favourites.line() as usize - 1;
    let open_line = lines.get(open).copied().unwrap_or("");
    if open_line.trim() == "<favourites/>" {
        let indent = indent_of(open_line).to_string();
        out.splice(
            open..=open,
            [
                format!("{indent}<favourites>"),
                folder_line(&format!("{indent}  "), path, name),
                format!("{indent}</favourites>"),
            ],
        );
        return Ok(join(&out, newline));
    }
    let Some(close) = (open..lines.len()).find(|&i| lines[i].contains("</favourites>")) else {
        return Err(format!(
            "{FILE_NAME}: <favourites> is written in a way the app does not change; add the favourite in the file"
        ));
    };
    if lines[close].trim() != "</favourites>" {
        return Err(format!(
            "{FILE_NAME}: </favourites> shares its line (line {}); add the favourite in the file",
            close + 1
        ));
    }
    // Indented as the last favourite, or one step in from the block.
    let indent = favourites
        .children()
        .last()
        .and_then(|f| lines.get(f.line() as usize - 1))
        .map(|l| indent_of(l).to_string())
        .unwrap_or_else(|| format!("{}  ", indent_of(lines[close])));
    out.insert(close, folder_line(&indent, path, name));
    Ok(join(&out, newline))
}

/// `text` without the favourite `path`: its one line taken out. A favourite
/// written over several lines, or sharing its line, is not changed.
pub fn remove(text: &str, path: &str) -> Result<String, String> {
    let document = parsed(text)?;
    let favourite = document.root().child("favourites").and_then(|f| {
        f.children()
            .find(|f| f.attr("path").is_some_and(|p| same_folder(p, path)))
    });
    let Some(favourite) = favourite else {
        return Err(format!("{path} is not a favourite in {FILE_NAME}"));
    };
    let (lines, newline) = lines(text);
    let at = favourite.line() as usize - 1;
    let line = lines.get(at).copied().unwrap_or("").trim();
    if !(line.starts_with("<folder") && line.ends_with("/>") && line.matches('<').count() == 1) {
        return Err(format!(
            "{FILE_NAME}: the favourite {path} is not alone on its line (line {}); remove it in the file",
            at + 1
        ));
    }
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out.remove(at);
    Ok(join(&out, newline))
}

/// Gives the favourite `folder` of the file at `file` the look `look` (its
/// `icon` and `color` attributes written, or taken out for what the look has
/// not): read, changed as text, written atomically. Disk work: on a worker.
pub fn edit_look(file: &std::path::Path, folder: &str, look: &Look) -> Result<(), String> {
    // One edit at a time: the picker may make several in a few seconds.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let text = std::fs::read_to_string(file)
        .map_err(|error| format!("Cannot read {}: {error}", file.display()))?;
    let changed = set_look(&text, folder, look)?;
    crate::state::store::write_atomically(file, &changed)
        .map_err(|error| format!("Cannot write {}: {error}", file.display()))
}

/// `line` without its attribute `name` (in either quotes), if it has it.
pub(super) fn without_attribute(line: &str, name: &str) -> String {
    for quote in ['"', '\''] {
        let needle = format!(" {name}={quote}");
        if let Some(start) = line.find(&needle) {
            let from = start + needle.len();
            if let Some(length) = line[from..].find(quote) {
                return format!("{}{}", &line[..start], &line[from + length + 1..]);
            }
        }
    }
    line.to_string()
}

/// Sets `<recent keep="…">` in the file at `file` (made if there is none):
/// "stop remembering folders" writes 0. Disk work: on a worker. The error
/// says why nothing changed.
pub fn edit_recent_keep(file: &std::path::Path, keep: usize) -> Result<(), String> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("Cannot read {}: {error}", file.display())),
    };
    let changed = with_recent_keep(&text, keep)?;
    crate::state::store::write_atomically(file, &changed)
        .map_err(|error| format!("Cannot write {}: {error}", file.display()))
}

/// `text` (the whole file, empty if there is none) with `<recent keep>` set
/// to `keep`: its line rewritten, the rest untouched; added before the end
/// if there is no `<recent>`. One not alone on its line is not changed.
pub fn with_recent_keep(text: &str, keep: usize) -> Result<String, String> {
    let wanted = format!("<recent keep=\"{keep}\"/>");
    if text.trim().is_empty() {
        return Ok(format!("<y-plore>\n  {wanted}\n</y-plore>\n"));
    }
    let document = parsed(text)?;
    let (lines, newline) = lines(text);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match document.root().child("recent") {
        Some(recent) => {
            let at = recent.line() as usize - 1;
            let line = lines.get(at).copied().unwrap_or("");
            let alone = line.trim();
            if !(alone.starts_with("<recent")
                && alone.ends_with("/>")
                && alone.matches('<').count() == 1)
            {
                return Err(format!(
                    "{FILE_NAME}: <recent> is not alone on its line (line {}); set keep=\"{keep}\" in the file",
                    at + 1
                ));
            }
            let body = without_attribute(line, "keep");
            let body = body.trim_end().trim_end_matches("/>").trim_end();
            out[at] = format!("{body} keep=\"{keep}\"/>");
        }
        None => {
            // Before the closing tag, indented as the first child is.
            let Some(end) = out
                .iter()
                .rposition(|l| l.trim_start().starts_with("</y-plore"))
            else {
                return Err(format!("{FILE_NAME} has no </y-plore>; it is not changed"));
            };
            let indent = out
                .iter()
                .skip(1)
                .find(|l| l.trim_start().starts_with('<'))
                .map_or("  ", |l| indent_of(l))
                .to_string();
            out.insert(end, format!("{indent}{wanted}"));
        }
    }
    Ok(join(&out, newline))
}

/// `text` with the favourite `path` given `look`: its one line rewritten,
/// the rest of the file untouched. A favourite that is not alone on its
/// line is not changed.
pub fn set_look(text: &str, path: &str, look: &Look) -> Result<String, String> {
    let document = parsed(text)?;
    let favourite = document.root().child("favourites").and_then(|f| {
        f.children()
            .find(|f| f.attr("path").is_some_and(|p| same_folder(p, path)))
    });
    let Some(favourite) = favourite else {
        return Err(format!("{path} is not a favourite in {FILE_NAME}"));
    };
    let (lines, newline) = lines(text);
    let at = favourite.line() as usize - 1;
    let line = lines.get(at).copied().unwrap_or("");
    let alone = line.trim();
    if !(alone.starts_with("<folder") && alone.ends_with("/>") && alone.matches('<').count() == 1) {
        return Err(format!(
            "{FILE_NAME}: the favourite {path} is not alone on its line (line {}); give it a look in the file",
            at + 1
        ));
    }
    let mut line = without_attribute(&without_attribute(line, "icon"), "color");
    let body = line
        .trim_end()
        .trim_end_matches("/>")
        .trim_end()
        .to_string();
    line = body;
    for (name, value) in [("icon", look.icon_text()), ("color", look.color_text())] {
        if let Some(value) = value {
            line.push_str(&format!(" {name}=\"{}\"", escape(value)));
        }
    }
    line.push_str("/>");
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out[at] = line;
    Ok(join(&out, newline))
}

#[cfg(test)]
mod tests {

    #[test]
    fn recent_keep_is_set_on_its_line_or_added() {
        let text = "<y-plore>\n  <tabs new-tab=\"home\"/>\n  <recent keep=\"50\"/>\n</y-plore>\n";
        assert_eq!(
            with_recent_keep(text, 0).unwrap(),
            "<y-plore>\n  <tabs new-tab=\"home\"/>\n  <recent keep=\"0\"/>\n</y-plore>\n"
        );
        let without = "<y-plore>\r\n    <tabs new-tab=\"home\"/>\r\n</y-plore>\r\n";
        assert_eq!(
            with_recent_keep(without, 0).unwrap(),
            "<y-plore>\r\n    <tabs new-tab=\"home\"/>\r\n    <recent keep=\"0\"/>\r\n</y-plore>\r\n"
        );
        assert_eq!(
            with_recent_keep("", 0).unwrap(),
            "<y-plore>\n  <recent keep=\"0\"/>\n</y-plore>\n"
        );
        let shared = "<y-plore><recent keep=\"5\"/><tabs/></y-plore>\n";
        assert!(
            with_recent_keep(shared, 0).is_err(),
            "not alone on its line"
        );
        assert!(with_recent_keep("<y-plore>", 0).is_err(), "not valid");
        let loaded = crate::settings::Settings::parse(&with_recent_keep(text, 0).unwrap());
        assert_eq!(loaded.settings.recent_keep, 0);
    }

    use super::*;
    use crate::settings::Settings;

    #[test]
    fn a_favourites_look_is_read_and_unknown_names_are_kept() {
        let loaded = Settings::parse(
            r#"<y-plore><favourites>
                 <folder path="C:\Dev" icon="code" color="blue"/>
                 <folder path="D:\" icon="rust"/>
                 <folder path="E:\" icon="star" color="mauve"/>
               </favourites></y-plore>"#,
        );
        let favourites = &loaded.settings.favourites;
        assert_eq!(favourites[0].look, Look::parse(Some("code"), Some("blue")));
        assert_eq!(favourites[1].look.icon_text(), Some("rust"));
        assert_eq!(favourites[2].look, Look::parse(Some("star"), Some("mauve")));
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
        assert!(
            loaded.warnings[1].contains("mauve"),
            "{:?}",
            loaded.warnings
        );
    }

    #[test]
    fn a_look_is_written_on_the_favourites_one_line_and_taken_out_again() {
        let text = "<y-plore>\r\n  <!-- mine -->\r\n  <favourites>\r\n    <folder path=\"C:\\Dev\" key=\"Alt+1\"/>\r\n    \
                    <folder path=\"D:\\\" icon='old' color=\"red\" name=\"Disk\"/>\r\n  </favourites>\r\n</y-plore>\r\n";
        let look = Look::parse(Some("code"), Some("blue"));
        let set = set_look(text, r"c:\dev", &look).unwrap();
        assert_eq!(
            set,
            "<y-plore>\r\n  <!-- mine -->\r\n  <favourites>\r\n    <folder path=\"C:\\Dev\" key=\"Alt+1\" icon=\"code\" color=\"blue\"/>\r\n    \
             <folder path=\"D:\\\" icon='old' color=\"red\" name=\"Disk\"/>\r\n  </favourites>\r\n</y-plore>\r\n"
        );
        let favourites = Settings::parse(&set).settings.favourites;
        assert_eq!(favourites[0].look, look);
        // Replaced: the old attributes (either quotes) go, the others stay.
        let again = set_look(text, r"D:\", &Look::parse(Some("star"), None)).unwrap();
        assert!(
            again.contains("<folder path=\"D:\\\" name=\"Disk\" icon=\"star\"/>"),
            "{again}"
        );
        // Taken out: the default look.
        let plain = set_look(&set, r"C:\Dev", &Look::default()).unwrap();
        assert_eq!(plain, text, "back to the line as it was");
        // A name with an ampersand is written escaped.
        let named = Look::parse(Some("a & b"), None);
        let written = set_look(text, r"C:\Dev", &named).unwrap();
        assert!(written.contains(r#"icon="a &amp; b""#), "{written}");
        assert_eq!(Settings::parse(&written).settings.favourites[0].look, named);
    }

    #[test]
    fn a_look_is_not_written_where_the_line_is_not_the_favourites_alone() {
        let shared = "<y-plore><favourites><folder path=\"C:\\Dev\"/></favourites></y-plore>\n";
        assert!(set_look(shared, r"C:\Dev", &Look::default()).is_err());
        let text = "<y-plore>\n  <favourites>\n    <folder path=\"C:\\Dev\"/>\n  </favourites>\n</y-plore>\n";
        assert!(
            set_look(text, r"E:\", &Look::default()).is_err(),
            "not a favourite"
        );
        assert!(
            set_look("<y-plore><favourites>", r"C:\", &Look::default()).is_err(),
            "not valid"
        );
    }

    #[test]
    fn favourites_are_read_with_their_names_and_keys() {
        let loaded = Settings::parse(
            r#"<y-plore><favourites>
                 <folder path="C:\Dev\" name="Code" key="Ctrl+Alt+D"/>
                 <folder path="D:\Photos"/>
                 <folder name="no path"/>
                 <folder path="c:\dev"/>
                 <folder path="E:\" key="Win+E"/>
               </favourites></y-plore>"#,
        );
        let favourites = &loaded.settings.favourites;
        assert_eq!(favourites.len(), 3);
        assert_eq!(favourites[0].name, "Code");
        assert_eq!(
            favourites[0].key,
            Some(Keys {
                ctrl: true,
                alt: true,
                shift: false,
                key: u16::from(b'D')
            })
        );
        assert_eq!(favourites[1].name, "Photos", "the folder's name by default");
        assert_eq!(favourites[2].name, "E:");
        assert_eq!(
            loaded.warnings.len(),
            3,
            "no path, twice, a Win key: {:?}",
            loaded.warnings
        );
    }

    #[test]
    fn the_first_nine_without_a_key_get_alt_digits() {
        let favourite = |key: Option<Keys>| Favourite {
            path: String::new(),
            name: String::new(),
            key,
            look: Look::default(),
        };
        let own = Keys::alt_digit(2);
        let list: Vec<Favourite> = [None, Some(own), None]
            .into_iter()
            .chain(std::iter::repeat_n(None, 9))
            .map(favourite)
            .collect();
        let keys = keys(&list);
        assert_eq!(keys[0], Some(Keys::alt_digit(1)));
        assert_eq!(keys[1], Some(own));
        assert_eq!(keys[2], Some(Keys::alt_digit(3)), "Alt+2 is taken");
        assert_eq!(keys[8], Some(Keys::alt_digit(9)));
        assert_eq!(keys[9], None, "the digits are used up");
        assert_eq!(Keys::alt_digit(4).label(), "Alt+4");
    }

    #[test]
    fn adding_inserts_one_line_and_leaves_the_rest() {
        let text = "<y-plore>\r\n  <!-- mine -->\r\n  <favourites>\r\n      <folder path=\"C:\\Dev\"/>\r\n  </favourites>\r\n</y-plore>\r\n";
        let added = add(text, r"D:\A & B", "Fun").unwrap();
        assert_eq!(
            added,
            "<y-plore>\r\n  <!-- mine -->\r\n  <favourites>\r\n      <folder path=\"C:\\Dev\"/>\r\n      \
             <folder path=\"D:\\A &amp; B\" name=\"Fun\"/>\r\n  </favourites>\r\n</y-plore>\r\n"
        );
        let names: Vec<String> = Settings::parse(&added)
            .settings
            .favourites
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(names, ["Dev", "Fun"]);
        assert!(add(text, r"c:\dev\", "Dev").is_err(), "already there");
        assert!(
            add("<y-plore><favourites>", r"C:\", "C:").is_err(),
            "not valid: not touched"
        );
    }

    #[test]
    fn adding_makes_the_block_or_the_file_when_missing() {
        let made = add(
            "<y-plore>\n  <tabs new-tab=\"home\"/>\n</y-plore>\n",
            r"C:\Dev",
            "Dev",
        )
        .unwrap();
        assert_eq!(
            made,
            "<y-plore>\n  <tabs new-tab=\"home\"/>\n  <favourites>\n    <folder path=\"C:\\Dev\"/>\n  </favourites>\n</y-plore>\n"
        );
        let empty = add("<y-plore>\n  <favourites/>\n</y-plore>\n", r"C:\Dev", "Dev").unwrap();
        assert_eq!(empty, made.replace("  <tabs new-tab=\"home\"/>\n", ""));
        let new = add("", r"C:\Dev", "Dev").unwrap();
        assert_eq!(Settings::parse(&new).settings.favourites.len(), 1);
    }

    #[test]
    fn removing_takes_its_line_out_only_when_it_is_alone() {
        let text = "<y-plore>\n  <favourites>\n    <folder path=\"C:\\Dev\"/>\n    <folder path=\"D:\\\"/>\n  </favourites>\n</y-plore>\n";
        assert_eq!(
            remove(text, r"c:\dev\").unwrap(),
            "<y-plore>\n  <favourites>\n    <folder path=\"D:\\\"/>\n  </favourites>\n</y-plore>\n"
        );
        assert!(remove(text, r"E:\").is_err());
        let shared = "<y-plore><favourites><folder path=\"C:\\Dev\"/></favourites></y-plore>\n";
        assert!(remove(shared, r"C:\Dev").is_err(), "shares its line");
    }
}
