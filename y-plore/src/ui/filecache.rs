//! The files' own icons in the file list (`docs/design/icons.md`, §3): the
//! cache ([`ImageCache`]), **one per process** like the images it fills
//! ([`listimages`]), and its worker.
//!
//! A folder is cached **per size of image** (its key ends with the size): a
//! list showing it at 16 and another at 32 have each their own, in the image
//! list of their size, and one size's go when its image list does
//! ([`drop_size`]).
//!
//! A row asks when it is painted. What is not there yet is queued; a thread
//! reads the **newest request first** and posts each icon back, and the rows
//! that wait are redrawn. At each arrival the requests whose rows left the
//! screen are dropped. The thread ends when the queue is empty.
//!
//! A folder no list shows is dropped after [`DELAY`], sooner if those hold
//! more than [`BUDGET`] images. One timer, set only while something waits.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SendMessageW, SetTimer};
use y_core::icon::Icon;
use y_core::window::post_box;
use y_plore::imagecache::{ImageCache, Load, Stamp, folder_key};
use y_plore::listing::fileicons;
use y_plore::msgs::{WM_LIST_ROW_REDRAW, WM_LIST_ROW_SHOWN};

use crate::ui::listimages;
use crate::ui::settings_watch;

pub use y_plore::msgs::WM_FILE_ICON;

/// How long a folder no list shows keeps its images.
const DELAY: Duration = Duration::from_secs(60);
/// The most images those folders hold together (about 1 KB each at 16 px,
/// 4 KB at 32).
const BUDGET: usize = 1024;

/// A file's icon in the list.
#[derive(Clone, Copy)]
pub struct Picture {
    pub slot: i32,
    /// The side of the image, in pixels: the image list it is in.
    pub pixels: i32,
    /// The Windows icon of a shortcut's target's type, not an icon of the
    /// file's own (see [`fileicons::FileIcon`]).
    pub of_type: bool,
}

/// A file of a folder, as one content of it.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Wanted {
    /// The folder's key in the cache, with the size.
    folder: String,
    name: String,
    modified: i64,
    size: u64,
    /// The side of the image, in pixels.
    pixels: i32,
}

impl Wanted {
    fn stamp(&self) -> Stamp {
        Stamp {
            modified: self.modified,
            size: self.size,
        }
    }
}

struct Job {
    wanted: Wanted,
    path: String,
}

#[derive(Default)]
struct Queue {
    /// The newest last.
    jobs: Vec<Job>,
    /// A worker takes them.
    working: bool,
}

/// What the worker posts in [`WM_FILE_ICON`].
pub struct Arrived {
    wanted: Wanted,
    /// An [`Icon::into_raw`] and [`Picture::of_type`].
    icon: Option<(isize, bool)>,
}

impl Arrived {
    fn take_icon(&mut self) -> Option<(Icon, bool)> {
        self.icon
            .take()
            // SAFETY: made by `into_raw` in `work`, and taken out here, once.
            .map(|(raw, of_type)| (unsafe { Icon::from_raw(raw) }, of_type))
    }
}

/// A row to redraw when an icon arrives: the list's window and the row.
type Row = (isize, usize);

#[derive(Default)]
struct State {
    cache: ImageCache<Picture>,
    /// The folder each list shows (its key in the cache), and the size of its
    /// images, by its window.
    shown: HashMap<isize, (String, i32)>,
    /// The rows that wait for each request queued or being read.
    waiting: HashMap<Wanted, Vec<Row>>,
    queue: Arc<Mutex<Queue>>,
    /// The thread timer set, 0 for none.
    timer: usize,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn locked(queue: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    queue
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A folder's key in the cache, at a size of image.
fn sized_key(folder: &str, pixels: i32) -> String {
    format!("{}|{pixels}", folder_key(folder))
}

/// `list` shows `folder` from now on, its images `pixels` wide (`None`:
/// nothing whose files' icons are read). The same again changes nothing.
pub fn show(list: HWND, folder: Option<&str>, pixels: i32) {
    let list = list.0 as isize;
    let new = folder.map(|folder| (sized_key(folder, pixels), pixels));
    STATE.with_borrow_mut(|s| {
        if s.shown.get(&list) == new.as_ref() {
            return;
        }
        s.drop_requests(|(window, _)| window == list);
        // The new one first: it may be what another list leaves.
        if let Some((new, _)) = &new {
            s.cache.enter(new);
        }
        let old = match new {
            Some(new) => s.shown.insert(list, new),
            None => s.shown.remove(&list),
        };
        if let Some((old, _)) = old {
            s.cache.leave(&old, Instant::now());
        }
        s.sweep();
    });
}

/// The icon of the file `name` of the folder `list` shows, if it is there;
/// else it is asked for, and `row` redrawn when it arrives. `path` gives the
/// file's full path.
pub fn ask(
    list: HWND,
    row: usize,
    name: &str,
    stamp: Stamp,
    path: impl FnOnce() -> String,
) -> Option<Picture> {
    STATE.with_borrow_mut(|s| {
        let window = list.0 as isize;
        let (folder, pixels) = s.shown.get(&window)?.clone();
        let (picture, load) = s.cache.ask(&folder, name, stamp);
        if load == Load::No {
            return picture;
        }
        let wanted = Wanted {
            folder,
            name: name.to_string(),
            modified: stamp.modified,
            size: stamp.size,
            pixels,
        };
        let rows = s.waiting.entry(wanted.clone()).or_default();
        rows.retain(|&(w, _)| w != window);
        rows.push((window, row));
        let mut queue = locked(&s.queue);
        if load == Load::Start {
            queue.jobs.push(Job {
                wanted,
                path: path(),
            });
            if !queue.working {
                queue.working = true;
                let shared = s.queue.clone();
                std::thread::spawn(move || work(&shared));
            }
        } else if let Some(at) = queue.jobs.iter().position(|j| j.wanted == wanted) {
            // Painted again: the newest.
            let job = queue.jobs.remove(at);
            queue.jobs.push(job);
        }
        picture
    })
}

/// The worker: reads what is queued, then ends.
fn work(queue: &Mutex<Queue>) {
    // SAFETY: this thread's own apartment, left at its end.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    loop {
        let job = {
            let mut queue = locked(queue);
            let job = queue.jobs.pop();
            queue.working = job.is_some();
            job
        };
        let Some(job) = job else { break };
        let icon = fileicons::load(&job.path, job.wanted.pixels)
            .map(|found| (found.icon.into_raw(), found.of_type));
        post(Arrived {
            wanted: job.wanted,
            icon,
        });
    }
    if com {
        // SAFETY: balances the call above.
        unsafe { CoUninitialize() };
    }
}

/// To the window that gets what is for the process; one closing just now is
/// replaced in a moment.
fn post(mut arrived: Arrived) {
    for _ in 0..10 {
        let window = settings_watch::receiver();
        if !window.is_invalid() {
            match post_box(window, WM_FILE_ICON, WPARAM(0), arrived) {
                Ok(()) => return,
                Err(back) => arrived = back,
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    drop(arrived.take_icon());
}

/// An icon arrived: it goes in the list's images, and the rows that wait are
/// redrawn.
pub fn received(mut arrived: Arrived) {
    let icon = arrived.take_icon();
    let wanted = arrived.wanted.clone();
    let pixels = wanted.pixels;
    // A size no list shows any more: its image list is gone, and so is the
    // folder in the cache.
    let picture = icon
        .filter(|_| listimages::is_held(pixels))
        .and_then(|(icon, of_type)| {
            listimages::add(pixels, &icon).map(|slot| Picture {
                slot,
                pixels,
                of_type,
            })
        });
    let rows = STATE.with_borrow_mut(|s| {
        let freed = s
            .cache
            .loaded(&wanted.folder, &wanted.name, wanted.stamp(), picture);
        release(freed);
        // It may be for a folder left, over the budget now.
        s.sweep();
        s.waiting.remove(&wanted).unwrap_or_default()
    });
    prune();
    for (window, row) in rows {
        send(window, WM_LIST_ROW_REDRAW, row);
    }
}

/// Sends a file list one of the messages every list answers.
fn send(window: isize, message: u32, wparam: usize) -> isize {
    // SAFETY: a list of ours, on this thread; a window gone answers 0.
    unsafe {
        SendMessageW(
            HWND(window as _),
            message,
            Some(WPARAM(wparam)),
            Some(LPARAM(0)),
        )
    }
    .0
}

/// Whether `row` of the list is on the screen.
fn on_screen((window, row): Row) -> bool {
    send(window, WM_LIST_ROW_SHOWN, row) == 1
}

/// Drops the queued requests whose rows are not on the screen: a fast scroll
/// through a big folder reads little.
fn prune() {
    let rows: Vec<Row> = STATE.with_borrow(|s| s.waiting.values().flatten().copied().collect());
    if rows.is_empty() {
        return;
    }
    // Asked outside the borrow: these are messages to our windows.
    let gone: Vec<Row> = rows.into_iter().filter(|&row| !on_screen(row)).collect();
    if !gone.is_empty() {
        STATE.with_borrow_mut(|s| s.drop_requests(|row| gone.contains(&row)));
    }
}

fn release(pictures: impl IntoIterator<Item = Picture>) {
    for picture in pictures {
        listimages::release(picture.pixels, picture.slot);
    }
}

impl State {
    /// Forgets the rows `gone` says, and the queued requests no row waits
    /// for any more. One being read goes on.
    fn drop_requests(&mut self, gone: impl Fn(Row) -> bool) {
        for rows in self.waiting.values_mut() {
            rows.retain(|&row| !gone(row));
        }
        let mut queue = locked(&self.queue);
        let (waiting, cache) = (&mut self.waiting, &mut self.cache);
        queue.jobs.retain(|job| {
            let wanted = &job.wanted;
            let kept = waiting.get(wanted).is_none_or(|rows| !rows.is_empty());
            if !kept {
                cache.abandon(&wanted.folder, &wanted.name, wanted.stamp());
                waiting.remove(wanted);
            }
            kept
        });
    }

    /// Drops what is due, and sets the timer for what is not yet.
    fn sweep(&mut self) {
        let now = Instant::now();
        release(self.cache.sweep(now, DELAY, BUDGET));
        let wait = self
            .cache
            .next_due(DELAY)
            .map(|due| due.saturating_duration_since(now));
        // SAFETY: a timer of this thread, ours.
        unsafe {
            if self.timer != 0 {
                let _ = KillTimer(None, self.timer);
                self.timer = 0;
            }
            if let Some(wait) = wait {
                // A little after: due for sure when it ticks.
                let milliseconds = wait.as_millis() as u32 + 100;
                self.timer = SetTimer(None, 0, milliseconds, Some(tick));
            }
        }
    }
}

/// The timer of [`State::sweep`] (a thread timer: no window of its own).
unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
    STATE.with_borrow_mut(State::sweep);
}

/// F5: the files of the folder `list` shows are read again.
pub fn reload(list: HWND) {
    STATE.with_borrow_mut(|s| {
        if let Some((folder, _)) = s.shown.get(&(list.0 as isize)) {
            s.cache.forget(folder);
        }
    });
}

/// No list shows images of `pixels` any more: the folders cached at that
/// size go, before their image list does.
pub fn drop_size(pixels: i32) {
    let end = format!("|{pixels}");
    STATE.with_borrow_mut(|s| {
        release(s.cache.drop_folders(|key| key.ends_with(&end)));
        s.sweep();
    });
}

/// F9: what no list shows goes now.
pub fn trim() {
    STATE.with_borrow_mut(|s| {
        release(s.cache.trim());
        s.sweep();
    });
}

/// Every image goes (program icons were turned off).
pub fn clear() {
    STATE.with_borrow_mut(|s| {
        release(s.cache.clear());
        s.drop_requests(|_| true);
        s.sweep();
    });
}

/// What the cache holds, for the `--stats` log.
pub fn stats_text() -> String {
    let stats = STATE.with_borrow(|s| s.cache.stats());
    format!(
        "file icons: folders={} in_use={} files={} images={} list_images={}",
        stats.folders,
        stats.in_use,
        stats.files,
        stats.images,
        listimages::count()
    )
}
