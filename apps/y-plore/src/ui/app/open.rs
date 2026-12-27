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
use y_plore::settings::Program;
use y_plore::settings::open_with::{self, Way};
use y_plore::shell::openhost;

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
            y_core::shell::open(file);
            return;
        };
        let program = program.clone();
        if !confirm {
            run_program(hwnd, &program, file);
            return;
        }
        let (window, file) = (hwnd.0 as isize, file.to_path_buf());
        window::defer(move || {
            let hwnd = HWND(window as _);
            let path = file.to_string_lossy();
            let question = format!("Open {} with {}?", file_name(&path), program_name(&program));
            match dialog::ask_open_with(hwnd, &question, "Y-Plore", true) {
                OpenChoice::Open => run_program(hwnd, &program, &file),
                OpenChoice::Choose => y_core::shell::choose_program(&file),
                OpenChoice::Cancel => {}
            }
        });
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
                start_all(hwnd, starts);
                return;
            }
        };
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            if dialog::ask_open_with(hwnd, &question, "Y-Plore", false) == OpenChoice::Open {
                start_all(hwnd, starts);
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

fn start_all(hwnd: HWND, starts: Starts) {
    match starts {
        Starts::System(paths) => {
            let window = hwnd.0 as isize;
            let failed = move |why: String| {
                say_failed(
                    HWND(window as _),
                    format!("The files could not be opened: {why}"),
                );
            };
            if let Err(error) = openhost::open_apart(&paths, failed) {
                say_failed(hwnd, format!("The files could not be opened: {error}"));
            }
        }
        Starts::Program {
            program,
            target,
            paths,
            ranges,
        } => {
            // One failure is the program's: the others would say the same.
            let _ = ranges.into_iter().all(|range| {
                let files: Vec<&Path> = paths[range].iter().map(Path::new).collect();
                start(hwnd, &program, &target, &program.arguments(&files))
            });
        }
    }
}

/// Starts `program` on `file`.
fn run_program(hwnd: HWND, program: &Program, file: &Path) {
    let (target, arguments) = program.command(file);
    start(hwnd, program, &target, &arguments);
}

/// One start. A program that cannot be started is said in the status bar, not
/// replaced by Windows' own: the file does not open in a program the person
/// did not choose.
fn start(hwnd: HWND, program: &Program, target: &str, arguments: &str) -> bool {
    let started = y_core::shell::execute(
        hwnd,
        &y_core::shell::Execute {
            target,
            arguments: Some(arguments),
            directory: None,
            elevate: false,
            usage: y_core::shell::Usage::Logged,
        },
    );
    let Err(error) = started else {
        return true;
    };
    let why = error.message();
    let why = why.trim_end_matches(['.', ' ', '\r', '\n']);
    say_failed(
        hwnd,
        format!("{} could not be started: {why}", program.path),
    );
    false
}

/// Has the status bar of `hwnd` say `what`; from any thread.
fn say_failed(hwnd: HWND, what: String) {
    let _ = post_box(hwnd, WM_OPEN_FAILED, WPARAM(0), what);
}
