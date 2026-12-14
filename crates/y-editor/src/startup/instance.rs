//! One window for the program: a second start hands its file to the running
//! window and ends, unless `<window open-in="window"/>`. The window of the
//! first start is the one that keeps the session. With a folder the window is
//! for, all of it is per folder, and a second start only shows its window.

use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use y_core::single_instance::{self, SingleInstance};

use crate::identity::names;
use crate::startup::location;

/// `COPYDATASTRUCT::dwData` of a request ("YDOP").
pub(crate) const MAGIC: usize = 0x5944_4F50;
/// How long the running program is looked for and waited on: files opened
/// together start several at once, before the first has its window.
const TRIES: u32 = 30;
const WAIT: Duration = Duration::from_millis(100);
const SEND_TIMEOUT_MS: u32 = 5000;

/// One name for each program file: an installed program and a portable one stay
/// apart.
fn name(workspace: Option<&str>) -> String {
    let mut hasher = DefaultHasher::new();
    if let Ok(exe) = std::env::current_exe() {
        exe.display().to_string().to_lowercase().hash(&mut hasher);
    }
    let of_folder = workspace.map(|id| format!(".{id}")).unwrap_or_default();
    names::get().class(&format!("{:x}{of_folder}", hasher.finish()))
}

/// `"line,column<tab>path"`, each part possibly empty.
fn request(path: Option<&Path>, place: Option<(u64, usize)>) -> Vec<u8> {
    let place = place.map_or_else(String::new, |(line, column)| format!("{line},{column}"));
    let path = path.map_or_else(Default::default, |p| p.to_string_lossy());
    format!("{place}\t{path}").into_bytes()
}

/// A file to open, if one, and the line and column asked for.
pub(crate) type Request = (Option<PathBuf>, Option<(u64, usize)>);

/// What [`request`] wrote.
pub(crate) fn read_request(bytes: &[u8]) -> Request {
    let text = String::from_utf8_lossy(bytes);
    let (place, path) = text.split_once('\t').unwrap_or_default();
    let path = (!path.is_empty()).then(|| PathBuf::from(path));
    let place = place
        .split_once(',')
        .and_then(|(line, column)| Some((line.parse().ok()?, column.parse().ok()?)));
    (path, place)
}

/// What this start is to be.
pub(crate) enum Start {
    /// The one that keeps the session, as long as the guard lives.
    First(SingleInstance),
    /// Another window of its own.
    Other,
    /// Nothing: the running one has taken over.
    Done,
}

/// Claims the first place, or hands `argument` to the one that has it. The
/// place is the program's, or that of `workspace`.
pub(crate) fn start(
    class: &str,
    workspace: Option<&str>,
    argument: Option<&OsString>,
    own_window: bool,
) -> Start {
    if let Some(id) = workspace {
        return start_folder(class, id);
    }
    match SingleInstance::acquire(&name(None)) {
        Ok(Some(guard)) => return Start::First(guard),
        Ok(None) if !own_window => {}
        _ => return Start::Other,
    }
    let (path, place) = match argument {
        Some(argument) => {
            let is_file = |name: &str| Path::new(name).is_file();
            let (path, place) = location::read(argument.clone(), is_file);
            // The other process has its own current folder.
            let whole = std::path::absolute(&path).unwrap_or(path);
            (Some(whole), place)
        }
        None => (None, None),
    };
    let data = request(path.as_deref(), place);
    for _ in 0..TRIES {
        if let Some(window) = single_instance::window_of_this_program(class) {
            return match single_instance::send_data(window, MAGIC, &data, SEND_TIMEOUT_MS) {
                true => Start::Done,
                false => Start::Other,
            };
        }
        std::thread::sleep(WAIT);
    }
    Start::Other
}

/// One window for a folder: the one there is, is shown.
fn start_folder(class: &str, id: &str) -> Start {
    match SingleInstance::acquire(&name(Some(id))) {
        Ok(Some(guard)) => return Start::First(guard),
        Ok(None) => {}
        Err(_) => return Start::Other,
    }
    // It may still be making its window.
    for _ in 0..TRIES {
        if single_instance::show_marked_window(class, id) {
            return Start::Done;
        }
        std::thread::sleep(WAIT);
    }
    Start::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_survives_the_trip() {
        let path = Path::new(r"C:\a b\é.txt");
        for (path, place) in [
            (Some(path), Some((12, 3))),
            (Some(path), None),
            (None, None),
        ] {
            let read = read_request(&request(path, place));
            assert_eq!(read, (path.map(Path::to_path_buf), place));
        }
    }
}
