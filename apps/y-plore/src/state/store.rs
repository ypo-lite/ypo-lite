//! The state file on disk: where it is, reading it once at start (before
//! any window, as the settings are), and the thread that writes it.
//!
//! The UI thread never writes it: it hands the [`Writer`] the state, and the
//! writer's thread waits for the changes to stop for [`DEBOUNCE`] before
//! writing, so a crash or a log-off loses at most that. It writes a
//! temporary file then renames it over the old one, so a file cut halfway
//! is never left. A file that cannot be written is skipped (the next change
//! tries again): the state is a convenience, never a reason to fail.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use super::{FILE_NAME, State, decode, encode};

/// How long the state must stay unchanged before it is written.
pub const DEBOUNCE: Duration = Duration::from_millis(1500);

/// Where the state file is: next to the `y-plore.xml` in use (which may not
/// exist), so a portable copy keeps its state with it.
pub fn path() -> PathBuf {
    crate::settings::path().with_file_name(FILE_NAME)
}

/// The state from `path`, and what to tell the user. No file is the empty
/// state and nothing to say; a file that cannot be read or is damaged is
/// ignored (it is written over with the next change), with a notice.
pub fn load(path: &Path) -> (State, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match decode(&text) {
            Ok(state) => (state, None),
            Err(error) => (
                State::default(),
                Some(format!(
                    "{FILE_NAME} is ignored ({error}): the last session is not restored"
                )),
            ),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (State::default(), None),
        Err(error) => (
            State::default(),
            Some(format!(
                "Cannot read {}: {error}; the last session is not restored",
                path.display()
            )),
        ),
    }
}

/// The thread that writes the state file. Dropping it writes what is still
/// waiting and waits for that, so the last session is on disk when the
/// process ends.
pub struct Writer {
    sender: Option<Sender<Request>>,
    thread: Option<JoinHandle<()>>,
}

/// What the writer's thread is asked.
enum Request {
    /// Write this, once it stops changing.
    Save(State),
    /// Write what waits now, and say when it is done.
    Flush(Sender<()>),
}

/// How long [`Writer::flush`] waits for the file to be written.
const FLUSH_WAIT: Duration = Duration::from_secs(2);

impl Writer {
    /// Starts the thread, writing to `path`. `failed` is called, on that
    /// thread, with why the file could not be written: once, and again only
    /// after a write that worked.
    pub fn start(path: PathBuf, failed: impl Fn(String) + Send + 'static) -> Self {
        Self::with_delay(path, DEBOUNCE, failed)
    }

    /// Whether there is a thread to write: without one nothing is saved.
    pub fn running(&self) -> bool {
        self.thread.is_some()
    }

    fn with_delay(
        path: PathBuf,
        delay: Duration,
        failed: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (sender, receiver) = mpsc::channel::<Request>();
        let thread = std::thread::Builder::new()
            .name("state-writer".into())
            .spawn(move || {
                let mut waiting: Option<State> = None;
                let mut said = false;
                let mut write = |waiting: &mut Option<State>| {
                    let Some(state) = waiting.take() else { return };
                    match y_core::file::replace(&path, encode(&state)) {
                        Ok(()) => said = false,
                        Err(error) if !said => {
                            said = true;
                            failed(format!("The session could not be saved: {error}"));
                        }
                        Err(_) => {}
                    }
                };
                loop {
                    let next = match waiting {
                        None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
                        Some(_) => receiver.recv_timeout(delay),
                    };
                    match next {
                        Ok(Request::Save(state)) => waiting = Some(state),
                        Ok(Request::Flush(done)) => {
                            write(&mut waiting);
                            let _ = done.send(());
                        }
                        Err(end) => {
                            write(&mut waiting);
                            if end == RecvTimeoutError::Disconnected {
                                break;
                            }
                        }
                    }
                }
            })
            // Without it `running` says so.
            .ok();
        Self {
            sender: thread.is_some().then_some(sender),
            thread,
        }
    }

    /// The state to write, once it stops changing.
    pub fn save(&self, state: State) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(Request::Save(state));
        }
    }

    /// Writes what waits now, and returns when it is written (or after
    /// `FLUSH_WAIT`): Windows is ending the session, and the process may
    /// be ended as soon as the caller returns.
    pub fn flush(&self) {
        let Some(sender) = &self.sender else { return };
        let (done, written) = mpsc::channel();
        if sender.send(Request::Flush(done)).is_ok() {
            let _ = written.recv_timeout(FLUSH_WAIT);
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // The thread sees the channel closed, writes what waits, and ends.
        self.sender = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Tab;
    use crate::model::history::Entry;
    use crate::state::{Session, WindowState};

    fn scratch(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("y-plore-state-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        directory.join("sub").join(FILE_NAME)
    }

    fn state(path: &str) -> State {
        State {
            session: Session {
                windows: vec![WindowState {
                    place: None,
                    active: 0,
                    tabs: vec![Entry::new(Tab::new(path))],
                    pane: Default::default(),
                }],
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn the_last_state_given_is_written_when_the_writer_goes() {
        let path = scratch("last");
        let writer = Writer::with_delay(path.clone(), Duration::from_secs(60), |_| {});
        writer.save(state(r"C:\one"));
        writer.save(state(r"C:\two"));
        drop(writer);
        let (read, notice) = load(&path);
        assert_eq!(notice, None);
        assert_eq!(read, state(r"C:\two"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn a_write_that_fails_is_said_once() {
        let path = scratch("refused");
        let folder = path.parent().expect("folder").to_path_buf();
        // A file where the state file's folder is to be.
        std::fs::create_dir_all(folder.parent().expect("above")).expect("made");
        std::fs::write(&folder, "in the way").expect("written");
        let (said, heard) = mpsc::channel();
        let writer = Writer::with_delay(path, Duration::from_secs(60), move |why| {
            let _ = said.send(why);
        });
        for name in [r"C:\one", r"C:\two"] {
            writer.save(state(name));
            writer.flush();
        }
        drop(writer);
        let heard: Vec<String> = heard.iter().collect();
        assert_eq!(heard.len(), 1, "{heard:?}");
        let _ = std::fs::remove_dir_all(folder.parent().expect("above"));
    }

    #[test]
    fn a_flush_writes_at_once_and_the_writer_goes_on() {
        let path = scratch("flush");
        let writer = Writer::with_delay(path.clone(), Duration::from_secs(60), |_| {});
        writer.save(state(r"C:\one"));
        writer.flush();
        assert_eq!(
            load(&path).0,
            state(r"C:\one"),
            "written without waiting the delay"
        );
        writer.save(state(r"C:\two"));
        drop(writer);
        assert_eq!(load(&path).0, state(r"C:\two"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn no_file_is_an_empty_state_and_a_damaged_one_a_notice() {
        let path = scratch("damaged");
        assert_eq!(load(&path), (State::default(), None));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "rubbish").unwrap();
        let (read, notice) = load(&path);
        assert_eq!(read, State::default());
        assert!(notice.is_some_and(|n| n.contains("ignored")));
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }
}
