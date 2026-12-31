//! Opening files: one or a selection, with the program `<open-with>` gives
//! them or as Windows says (`docs/design/open-with.md`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use y_core::dialog::{self, OpenChoice};
use y_core::window::{self, post_box, take_box};
use y_plore::msgs::WM_OPEN_FAILED;
use y_plore::settings::open_with::{self, Way};
use y_plore::settings::{LaunchMode, Program};
use y_plore::shell::direct;
use y_plore::shell::openhost::{self, Launch};

use super::{App, Side};

/// What a selection starts.
enum Starts {
    /// Windows' own programs, all the files handed over at once.
    System(Vec<String>),
    /// Our program, one start per range of `paths`.
    Program {
        program: Program,
        target: String,
        paths: Vec<String>,
        ranges: Vec<Range<usize>>,
    },
}

impl App {
    /// How the file at `path` opens under `<open-with>`.
    fn way_of(&self, path: &str) -> Way<'_> {
        open_with::resolve(
            &self.settings.open_with,
            file_name(path),
            y_core::shell::has_association,
        )
    }

    /// The one way all of `paths` (files) open, `None` if they differ.
    fn way_of_all(&self, paths: &[String]) -> Option<Way<'_>> {
        let names: Vec<&str> = paths.iter().map(|path| file_name(path)).collect();
        // Windows is asked once an extension, not once a file.
        let asked = RefCell::new(HashMap::new());
        open_with::resolve_all(&self.settings.open_with, &names, |extension| {
            if let Some(&known) = asked.borrow().get(extension) {
                return known;
            }
            let known = y_core::shell::has_association(extension);
            asked.borrow_mut().insert(extension.to_string(), known);
            known
        })
    }

    /// The name of the program of its own `<open-with>` opens `paths` with, if
    /// any (the menu then says it).
    pub(super) fn own_program_name(&self, paths: &[String]) -> Option<String> {
        match self.way_of_all(paths)? {
            Way::Program { program, .. } => Some(program_name(program)),
            Way::System => None,
        }
    }

    /// `WM_OPEN_FAILED` and `WM_STATE_FAILED`: files could not be opened, or
    /// the session saved; the status bar says so.
    pub(super) fn on_open_failed(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by `say_failed` for this message, taken once.
        let said = unsafe { take_box::<String>(lparam) };
        self.notice = Some(*said);
        self.update_status(hwnd);
    }

    /// Opens the file at `path`: with the program `<open-with>` gives it
    /// (after asking, if it says so), or as Windows says.
    pub(super) fn open_file(&mut self, hwnd: HWND, path: &str) {
        let file = Path::new(path);
        let Way::Program { program, confirm } = self.way_of(path) else {
            self.open_system(hwnd, path);
            return;
        };
        let program = program.clone();
        let mode = self.settings.open_launch;
        if !confirm {
            run_program(mode, hwnd, &program, file);
            return;
        }
        let (window, file) = (hwnd.0 as isize, file.to_path_buf());
        window::defer(move || {
            let hwnd = HWND(window as _);
            let path = file.to_string_lossy();
            let question = format!("Open {} with {}?", file_name(&path), program_name(&program));
            match dialog::ask_open_with(hwnd, &question, "Y-Plore", true) {
                OpenChoice::Open => run_program(mode, hwnd, &program, &file),
                OpenChoice::Choose => choose_program(mode, hwnd, &path),
                OpenChoice::Cancel => {}
            }
        });
    }

    /// Opens the file at `path` with what Windows has for it.
    pub(super) fn open_system(&self, hwnd: HWND, path: &str) {
        match self.settings.open_launch {
            LaunchMode::Inside => {
                y_core::shell::open(Path::new(path));
                return;
            }
            LaunchMode::Direct => {
                let started = direct::system_start(path).is_some_and(|start| {
                    y_core::shell::spawn(&start.program, Some(&start.arguments), None).is_ok()
                });
                if started {
                    return;
                }
            }
            LaunchMode::Helper => {}
        }
        let what = format!("{} could not be opened", file_name(path));
        launch(hwnd, &Launch::File(path), what);
    }

    /// Opens what is selected in pane `side`, more than one item: only if all
    /// are files that open the same way, and after asking above `open_ask_above` starts.
    pub(super) fn open_several(&mut self, hwnd: HWND, side: Side) {
        let Some(view) = self.view_of(side) else {
            return;
        };
        let paths = view.selected_paths();
        let way = if view.has_selected_folder() {
            None
        } else {
            self.way_of_all(&paths)
        };
        let count = paths.len();
        let mode = self.settings.open_launch;
        let (starts, confirm) = match way {
            Some(Way::System) => (Starts::System(paths), false),
            Some(Way::Program { program, confirm }) => {
                let program = program.clone();
                let target = program.target();
                let ranges = program.starts(&target, &paths);
                let starts = Starts::Program {
                    program,
                    target,
                    paths,
                    ranges,
                };
                (starts, confirm)
            }
            None => {
                self.notice = Some(
                    "Nothing opened: the selected items do not all open the same way".to_string(),
                );
                self.update_status(hwnd);
                return;
            }
        };
        let start_count = match &starts {
            Starts::System(paths) => paths.len(),
            Starts::Program { ranges, .. } => ranges.len(),
        };
        let too_many = start_count > usize::from(self.settings.open_ask_above);
        let each = if start_count == count {
            "each in its own window".to_string()
        } else {
            format!("in {start_count} windows")
        };
        let question = match &starts {
            Starts::Program { program, .. } if confirm => {
                let name = program_name(program);
                if too_many {
                    format!("Open {count} files with {name}, {each}?")
                } else {
                    format!("Open {count} files with {name}?")
                }
            }
            _ if too_many => format!("Open {count} files, {each}?"),
            _ => {
                start_all(mode, hwnd, starts);
                return;
            }
        };
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            if dialog::ask_open_with(hwnd, &question, "Y-Plore", false) == OpenChoice::Open {
                start_all(mode, hwnd, starts);
            }
        });
    }
}

/// The name of the file at `path`, without its folder.
fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// What to call `program` in a question: its file's name, without the folder
/// and the `.exe`.
fn program_name(program: &Program) -> String {
    let name = program.path.rsplit(['\\', '/']).next().unwrap_or_default();
    name.strip_suffix(".exe").unwrap_or(name).to_string()
}

/// Several of Windows' own programs go to the helper in every mode.
fn start_all(mode: LaunchMode, hwnd: HWND, starts: Starts) {
    match starts {
        Starts::System(paths) => {
            let what = "The files could not be opened".to_string();
            launch(hwnd, &Launch::Together(&paths), what);
        }
        Starts::Program {
            program,
            target,
            paths,
            ranges,
        } => {
            let starts: Vec<String> = ranges
                .into_iter()
                .map(|range| {
                    let files: Vec<&Path> = paths[range].iter().map(Path::new).collect();
                    program.arguments(&files)
                })
                .collect();
            start(mode, hwnd, &program, &target, &starts);
        }
    }
}

/// Windows' own chooser for the file at `path`.
fn choose_program(mode: LaunchMode, hwnd: HWND, path: &str) {
    if mode == LaunchMode::Inside {
        y_core::shell::choose_program(Path::new(path));
        return;
    }
    let what = format!("{} could not be opened", file_name(path));
    launch(hwnd, &Launch::Choose(path), what);
}

/// Starts `program` on `file`.
fn run_program(mode: LaunchMode, hwnd: HWND, program: &Program, file: &Path) {
    let (target, arguments) = program.command(file);
    start(mode, hwnd, program, &target, &[arguments]);
}

/// The starts of `program`. One that cannot be started is said in the status
/// bar, not replaced by Windows' own: the file does not open in a program the
/// person did not choose.
fn start(mode: LaunchMode, hwnd: HWND, program: &Program, target: &str, starts: &[String]) {
    let what = format!("{} could not be started", program.path);
    let mut left = starts;
    match mode {
        LaunchMode::Inside => {
            for arguments in starts {
                let request = y_core::shell::Execute {
                    target,
                    arguments: Some(arguments),
                    directory: None,
                    elevate: false,
                    usage: y_core::shell::Usage::Logged,
                };
                if let Err(error) = y_core::shell::execute(hwnd, &request) {
                    say_why(hwnd, &what, &error.message());
                    return;
                }
            }
            return;
        }
        // What `CreateProcess` refuses (a registered name, a program that
        // asks for elevation) is the helper's, from there on.
        LaunchMode::Direct if direct::is_plain_program(target) => {
            while let Some((arguments, rest)) = left.split_first() {
                if y_core::shell::spawn(target, Some(arguments), None).is_err() {
                    break;
                }
                left = rest;
            }
        }
        LaunchMode::Direct | LaunchMode::Helper => {}
    }
    if !left.is_empty() {
        let starts = left;
        launch(hwnd, &Launch::Program { target, starts }, what);
    }
}

/// Launches `what` out of this process (see `openhost`); if that fails, the
/// status bar says `failure` and why.
fn launch(hwnd: HWND, what: &Launch<'_>, failure: String) {
    let window = hwnd.0 as isize;
    let said = failure.clone();
    let failed = move |why: String| say_why(HWND(window as _), &said, &why);
    if let Err(error) = openhost::launch_apart(what, failed) {
        say_failed(hwnd, format!("{failure}: {error}"));
    }
}

/// Has the status bar say `failure` and why.
fn say_why(hwnd: HWND, failure: &str, why: &str) {
    let why = why.trim_end_matches(['.', ' ', '\r', '\n']);
    say_failed(hwnd, format!("{failure}: {why}"));
}

/// Has the status bar of `hwnd` say `what`; from any thread.
fn say_failed(hwnd: HWND, what: String) {
    let _ = post_box(hwnd, WM_OPEN_FAILED, WPARAM(0), what);
}
