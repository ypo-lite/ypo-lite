//! The mark on files cut or copied (own list plan, N1): what the clipboard
//! holds, kept **by path** for the whole process, so the mark survives a
//! refresh, a sort or a filter and shows in every window and tab showing the
//! folder. Our list draws it (a bar at the row's left edge, dashed for a cut);
//! a screen reader hears it as the row's status.
//!
//! The clipboard is read once per change (its sequence number), whoever put
//! the files there: y-plore, Explorer or another program. Every window
//! listens (`AddClipboardFormatListener`) and calls [`refresh`]; the first one
//! reads, the others find it read. Nothing here touches the disk.
//!
//! A lookup is made for each row painted: it does not allocate (one buffer,
//! reused, for the lowered names).
//!
//! How a mark looks is `<marks>` of the settings ([`MarkStyles`]), kept here
//! for the process too ([`style`], [`set_style`]).

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use y_plore::settings::MarkStyles;
use y_plore::shell::clipfiles::{self, Peek};

/// What a mark says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// To be moved by a paste.
    Cut,
    /// To be copied by a paste.
    Copied,
}

impl Kind {
    /// The word a screen reader says.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Cut => "Cut",
            Kind::Copied => "Copied",
        }
    }
}

/// The paths on the clipboard, by folder, lowered.
#[derive(Default)]
pub struct Marks {
    /// The clipboard's sequence number they were read at; `None`: not read.
    seq: Option<u32>,
    kind: Option<Kind>,
    /// Each folder (lowered, no `\` at the end) with the names in it (lowered).
    /// Few folders as a rule: one, the folder the files were taken from.
    folders: Vec<(String, HashSet<String>)>,
    /// The buffer a name looked for is lowered into.
    scratch: String,
}

/// `text`'s characters, lowered, into `into` (emptied first).
fn lower_into(into: &mut String, text: impl Iterator<Item = char>) {
    into.clear();
    into.extend(text.flat_map(char::to_lowercase));
}

fn folder_key(folder: &str) -> impl Iterator<Item = char> + '_ {
    folder.trim_end_matches('\\').chars()
}

impl Marks {
    /// The marks of `paths`, all cut or all copied.
    pub fn of_paths(paths: &[String], cut: bool) -> Self {
        let mut marks = Marks {
            kind: Some(if cut { Kind::Cut } else { Kind::Copied }),
            ..Marks::default()
        };
        let mut key = String::new();
        for path in paths {
            let Some((folder, name)) = path.trim_end_matches('\\').rsplit_once('\\') else {
                continue;
            };
            lower_into(&mut key, folder_key(folder));
            let at = match marks.folders.iter().position(|(f, _)| *f == key) {
                Some(at) => at,
                None => {
                    marks.folders.push((key.clone(), HashSet::new()));
                    marks.folders.len() - 1
                }
            };
            marks.folders[at].1.insert(name.to_lowercase());
        }
        marks
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }

    /// The mark of `name` (as the listing has it) in `dir`, if any.
    pub fn of(&mut self, dir: &str, name: &[u16]) -> Option<Kind> {
        if self.folders.is_empty() {
            return None;
        }
        lower_into(&mut self.scratch, folder_key(dir));
        let at = self.folders.iter().position(|(f, _)| *f == self.scratch)?;
        lower_into(
            &mut self.scratch,
            char::decode_utf16(name.iter().copied()).map(|c| c.unwrap_or('\u{FFFD}')),
        );
        self.folders[at]
            .1
            .contains(&self.scratch)
            .then_some(self.kind?)
    }
}

thread_local! {
    /// The process's marks: every window of y-plore runs on this thread.
    static MARKS: RefCell<Marks> = RefCell::new(Marks::default());
    /// How they look, as the settings say.
    static STYLE: RefCell<Rc<MarkStyles>> = RefCell::new(Rc::new(MarkStyles::default()));
}

/// How the marks look now (`<marks>`).
pub fn style() -> Rc<MarkStyles> {
    STYLE.with_borrow(Rc::clone)
}

/// The settings were read: `new` is their `<marks>`. Whether it changed, so
/// the lists must repaint.
pub fn set_style(new: &MarkStyles) -> bool {
    STYLE.with_borrow_mut(|style| {
        let changed = **style != *new;
        if changed {
            *style = Rc::new(new.clone());
        }
        changed
    })
}

/// What [`refresh`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Refresh {
    /// The marks are the clipboard's: repaint the list.
    Done,
    /// Another program had the clipboard open: ask again in a moment.
    Busy,
}

/// Reads the clipboard if it changed since it was last read.
pub fn refresh() -> Refresh {
    // SAFETY: a plain query.
    let seq = unsafe { GetClipboardSequenceNumber() };
    MARKS.with_borrow_mut(|marks| {
        if marks.seq == Some(seq) {
            return Refresh::Done;
        }
        *marks = match clipfiles::peek() {
            Peek::Busy => return Refresh::Busy,
            Peek::Nothing => Marks::default(),
            Peek::Files(paths, cut) => Marks::of_paths(&paths, cut),
        };
        marks.seq = Some(seq);
        Refresh::Done
    })
}

/// The mark of `name` in `dir`. Cheap when nothing is marked.
pub fn of(dir: &str, name: &[u16]) -> Option<Kind> {
    MARKS.with_borrow_mut(|marks| marks.of(dir, name))
}

/// `Esc` in the list: if the clipboard still holds the cut the marks show, it
/// is emptied (nothing will move) and the marks go. False if there was no cut.
pub fn cancel_cut(owner: HWND) -> bool {
    // SAFETY: a plain query.
    let seq = unsafe { GetClipboardSequenceNumber() };
    let cancel = MARKS.with_borrow(|marks| {
        marks.kind == Some(Kind::Cut) && !marks.is_empty() && marks.seq == Some(seq)
    });
    if cancel {
        clipfiles::clear(owner);
        MARKS.with_borrow_mut(|marks| *marks = Marks::default());
    }
    cancel
}

/// Marks as if the clipboard held `paths` (a test's thread has its own).
#[cfg(test)]
pub fn set_for_test(paths: &[String], cut: bool) {
    MARKS.with_borrow_mut(|marks| *marks = Marks::of_paths(paths, cut));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn paths(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_file_is_known_by_its_folder_and_name_case_ignored() {
        let mut marks = Marks::of_paths(&paths(&[r"C:\Work\Été.txt", r"C:\Work\Sub"]), true);
        assert_eq!(marks.of(r"c:\work", &units("été.TXT")), Some(Kind::Cut));
        assert_eq!(marks.of(r"C:\Work\", &units("sub")), Some(Kind::Cut));
        assert_eq!(marks.of(r"C:\Work", &units("other")), None);
        assert_eq!(
            marks.of(r"C:\Work\Sub", &units("Été.txt")),
            None,
            "another folder"
        );
    }

    #[test]
    fn a_copy_says_so_and_folders_apart_are_each_known() {
        let mut marks = Marks::of_paths(
            &paths(&[
                r"C:\a\one",
                r"D:\b\two",
                r"\\srv\share\x\three",
                r"C:\root.txt",
            ]),
            false,
        );
        assert_eq!(marks.of(r"C:\a", &units("one")), Some(Kind::Copied));
        assert_eq!(marks.of(r"D:\b", &units("two")), Some(Kind::Copied));
        assert_eq!(
            marks.of(r"\\SRV\share\x", &units("THREE")),
            Some(Kind::Copied)
        );
        // A drive's root is shown as `C:\`.
        assert_eq!(marks.of(r"C:\", &units("root.txt")), Some(Kind::Copied));
        assert_eq!(marks.of(r"C:\a", &units("two")), None);
    }

    #[test]
    fn nothing_on_the_clipboard_marks_nothing() {
        let mut marks = Marks::default();
        assert!(marks.is_empty());
        assert_eq!(marks.of(r"C:\a", &units("one")), None);
        assert!(Marks::of_paths(&[], true).is_empty());
    }
}
