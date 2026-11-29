//! The trial list: a child window that shows [`Lines`], painted and driven by
//! us.
//!
//! Calls into Windows that send messages (the scroll bar, the header, the
//! rename box, the focus) re-enter the window procedure. So the state sits in
//! [`LIST`], and **no borrow is held across such a call**.

pub mod header;
mod input;
mod names;
pub mod paint;
mod rename;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, GCL_STYLE, GetClassLongPtrW, PostMessageW, SB_HORZ, SB_VERT, SCROLLINFO, SIF_PAGE,
    SIF_POS, SIF_RANGE, SetClassLongPtrW, WINDOW_EX_STYLE, WM_APP, WS_CHILD, WS_CLIPCHILDREN,
    WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::dark::{AppMode, UxDark};
use y_plore::ui::scale;

use crate::groups::{self, Facts, Key};
use crate::images::Images;
use crate::lines::{Line, Lines};
use crate::look::{Fonts, Metrics, metrics};
use crate::order::{self, SortRow};
use crate::place::{Area, Flow, Plan, Spec};
use crate::rows::Row;
use crate::select::Selection;
use crate::settings::{Layout, Settings};
use crate::when;

/// To the parent: something shown in the status bar changed.
pub const WM_CHANGED: u32 = WM_APP + 10;
/// To the parent: a command key was pressed, `wParam` its virtual key.
pub const WM_COMMAND_KEY: u32 = WM_APP + 11;

/// The columns' widths at 100 %, and their titles.
pub const COLUMNS: [(&str, i32); 4] = [
    ("Name", 272),
    ("Date modified", 144),
    ("Type", 150),
    ("Size", 80),
];

#[derive(Default)]
pub struct PaintTimes {
    pub last: Duration,
    pub total: Duration,
    pub count: u32,
}

pub struct List {
    pub hwnd: HWND,
    pub parent: HWND,
    pub header: HWND,
    pub dpi: u32,
    pub settings: Settings,
    pub rows: Rc<Vec<Row>>,
    sort_rows: Rc<Vec<SortRow>>,
    pub lines: Lines,
    /// Where the lines are.
    pub plan: Plan,
    pub selection: Selection,
    /// Pixels scrolled, along the flow.
    pub scroll: i32,
    /// The grid's column the keyboard or the mouse was last in.
    pub column: usize,
    pub hover: Option<usize>,
    pub band: Option<input::Band>,
    /// What was typed to find a name, and when.
    pub typed: (String, Instant),
    /// The rename box.
    pub edit: HWND,
    /// What the rename box is on.
    pub edited: Option<Line>,
    pub fonts: Fonts,
    pub images: Option<Images>,
    pub widths: [i32; 4],
    pub paints: PaintTimes,
    /// How long the last sort and grouping took.
    pub arranged: Duration,
    ux: UxDark,
}

thread_local! {
    pub static LIST: RefCell<Option<List>> = const { RefCell::new(None) };
}

/// Runs `work` on the list's state; `None` if there is none or it is in use.
pub fn with<T>(work: impl FnOnce(&mut List) -> T) -> Option<T> {
    LIST.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(work))
}

fn sort_rows(rows: &[Row]) -> Vec<SortRow> {
    rows.iter()
        .map(|row| SortRow {
            name: row.text().to_lowercase(),
            extension: row.extension(),
            folder: row.folder,
            modified: row.modified,
            size: row.size,
        })
        .collect()
}

/// The rows sorted, then put in sections.
fn arrange(rows: &[Row], sort_rows: &[SortRow], settings: &Settings) -> Lines {
    let sorted = order::sorted(
        sort_rows,
        settings.sort,
        settings.descending,
        settings.folders,
    );
    let sections = if settings.grouping == Key::None {
        groups::Sections {
            order: sorted,
            list: Vec::new(),
        }
    } else {
        let names: Vec<String> = sorted.iter().map(|&row| rows[row].text()).collect();
        let facts: Vec<Facts> = sorted
            .iter()
            .zip(&names)
            .map(|(&row, name)| Facts {
                name,
                extension: sort_rows[row].extension.clone(),
                folder: rows[row].folder,
                size: rows[row].size,
                day: when::local_day(rows[row].modified),
            })
            .collect();
        let mut sections = groups::group(&facts, settings.grouping, when::today());
        // The order came back as places among the sorted rows.
        for at in &mut sections.order {
            *at = sorted[*at];
        }
        sections
    };
    Lines::new(Rc::new(sections))
}

impl List {
    /// Places the lines anew, for the layout and the window as they are.
    pub fn replan(&mut self) {
        let metrics = self.metrics();
        let width = self.client().0;
        let view = self.view_height();
        let (flow, per, cell, left) = match self.settings.layout {
            Layout::Details | Layout::Content => (Flow::Down, 1, (width, metrics.cell.1), 0),
            Layout::Grid => {
                let room = width - metrics.highlight - metrics.inset;
                let per = (room / metrics.cell.0).max(1) as usize;
                (Flow::Down, per, metrics.cell, metrics.highlight)
            }
            Layout::List => {
                let head = if self.lines.grouped() {
                    metrics.heading
                } else {
                    0
                };
                let per = ((view - head) / metrics.cell.1).max(1) as usize;
                (Flow::Across, per, metrics.cell, 0)
            }
        };
        let spec = Spec {
            flow,
            per,
            cell,
            heading: metrics.heading,
            left,
            width,
        };
        self.plan = Plan::new(&self.lines, spec);
    }

    pub fn across(&self) -> bool {
        self.plan.spec.flow == Flow::Across
    }

    /// Whether the layout has headings that fold.
    pub fn folds(&self) -> bool {
        self.settings.layout != Layout::List
    }

    /// How much of the content shows, along the flow.
    pub fn view_length(&self) -> i32 {
        if self.across() {
            self.client().0.max(1)
        } else {
            self.view_height()
        }
    }

    /// A point of the window, in the content.
    pub fn to_content(&self, x: i32, y: i32) -> (i32, i32) {
        if self.across() {
            (x + self.scroll, y - self.top_edge())
        } else {
            (x, y - self.top_edge() + self.scroll)
        }
    }

    pub fn to_window(&self, area: Area) -> RECT {
        let (dx, dy) = if self.across() {
            (-self.scroll, self.top_edge())
        } else {
            (0, self.top_edge() - self.scroll)
        };
        RECT {
            left: area.x + dx,
            top: area.y + dy,
            right: area.x + dx + area.width,
            bottom: area.y + dy + area.height,
        }
    }

    /// The part of a line's cell that is highlighted and takes clicks, in the
    /// content. A row's starts after the chevron's place, which a heading's
    /// holds.
    pub fn highlight_of(&self, line: Line, cell: Area) -> Area {
        let metrics = self.metrics();
        let px = |value| scale(value, self.dpi);
        let heading = matches!(line, Line::Heading(_));
        let from_to = |left: i32, right: i32| Area {
            x: left,
            width: (right - left).max(0),
            ..cell
        };
        match self.settings.layout {
            Layout::Details | Layout::Content => {
                let left = if heading {
                    metrics.chevron / 2
                } else {
                    metrics.highlight
                };
                from_to(left, self.highlight_right())
            }
            Layout::Grid if heading => {
                from_to(metrics.chevron / 2, self.client().0 - metrics.inset)
            }
            Layout::Grid => Area {
                x: cell.x + px(1),
                y: cell.y + px(1),
                width: cell.width - px(2),
                height: cell.height - px(2),
            },
            Layout::List => {
                let left = if heading { px(2) } else { metrics.highlight };
                from_to(cell.x + left, cell.x + cell.width - px(4))
            }
        }
    }

    /// The first line on screen: what stays in place through a change.
    fn first_shown(&self) -> Option<Line> {
        let (shown, _) = self.plan.visible(self.scroll, self.view_length());
        self.lines.get(shown.start)
    }

    fn put_first(&mut self, what: Line) {
        let area = self
            .lines
            .line_of(what)
            .and_then(|line| self.plan.area(line));
        if let Some(area) = area {
            self.scroll = if self.across() { area.x } else { area.y };
        }
    }

    pub fn metrics(&self) -> Metrics {
        metrics(&self.settings, self.dpi, self.lines.grouped())
    }

    pub fn client(&self) -> (i32, i32) {
        window::client_size(self.hwnd)
    }

    /// The header's height: only details has one.
    pub fn top_edge(&self) -> i32 {
        match self.settings.layout {
            Layout::Details => scale(26, self.dpi),
            _ => 0,
        }
    }

    /// The height the lines are seen in.
    pub fn view_height(&self) -> i32 {
        (self.client().1 - self.top_edge()).max(1)
    }

    pub fn focus_line(&self) -> Option<usize> {
        self.selection
            .focus
            .and_then(|what| self.lines.line_of(what))
    }

    /// Where a line's cell is in the window.
    pub fn line_rect(&self, line: usize) -> RECT {
        self.to_window(self.plan.area(line).unwrap_or_default())
    }

    /// Rows: how far right an item's highlight goes.
    pub fn highlight_right(&self) -> i32 {
        let width = self.client().0;
        match self.settings.layout {
            Layout::Details => self.widths.iter().sum::<i32>().min(width),
            _ => width - self.metrics().inset,
        }
    }

    /// What the status bar says.
    pub fn describe(&self) -> String {
        let focus = match self.selection.focus {
            Some(Line::Heading(section)) => format!(
                " | on the heading “{}”",
                self.lines.sections().list[section].title
            ),
            _ => String::new(),
        };
        format!(
            "{} items | {} selected{focus} | {} {} {} | {}",
            self.rows.len(),
            self.selection.count(),
            self.settings.layout.name(),
            self.settings.size(),
            if self.settings.compact {
                "compact"
            } else {
                "normal"
            },
            self.settings.folders.name(),
        )
    }
}

/// Tells the parent to read the status again.
fn changed(parent: HWND) {
    // SAFETY: a message with no pointer.
    let _ = unsafe { PostMessageW(Some(parent), WM_CHANGED, WPARAM(0), LPARAM(0)) };
}

/// Repaints, and tells the parent.
pub fn refresh() {
    if let Some((hwnd, parent)) = with(|l| (l.hwnd, l.parent)) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
        changed(parent);
    }
}

fn scroll_info(max: i32, page: i32, at: i32) -> SCROLLINFO {
    SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: max.max(0),
        nPage: page.max(1) as u32,
        nPos: at,
        ..Default::default()
    }
}

/// Places the lines, keeps the scroll position inside them, and shows the
/// scroll bar of the direction they flow in.
pub fn update_scroll() {
    let Some((hwnd, across, info)) = with(|l| {
        l.replan();
        let view = l.view_length();
        l.scroll = l.plan.clamp(l.scroll, view);
        let info = scroll_info(l.plan.length() - 1, view, l.scroll);
        (l.hwnd, l.across(), info)
    }) else {
        return;
    };
    let (used, other) = if across {
        (SB_HORZ, SB_VERT)
    } else {
        (SB_VERT, SB_HORZ)
    };
    // The one in use goes last: showing or hiding a bar sends WM_SIZE, which
    // comes back here, and nothing stale must follow it.
    // SAFETY: our own window's scroll bars; nothing is borrowed.
    unsafe {
        SetScrollInfo(hwnd, other, &scroll_info(0, 1, 0), true);
        SetScrollInfo(hwnd, used, &info, true);
    }
}

/// The window's size changed: with other cells in a lane, the first line
/// shown stays first.
pub fn resized() {
    let before = with(|l| (l.plan.spec.per, l.first_shown()));
    with(|l| {
        l.replan();
        if let Some((per, Some(first))) = before
            && per != l.plan.spec.per
        {
            l.put_first(first);
        }
    });
    update_scroll();
}

/// Scrolls so that `line` shows.
pub fn show_line(line: usize) {
    with(|l| {
        let view = l.view_length();
        l.scroll = l.plan.showing(line, l.scroll, view);
    });
    update_scroll();
}

impl List {
    /// The list layout shows every group. Leaving it, those that were folded
    /// are folded again, and their items unselected.
    fn sync_folds(&mut self) {
        let all_open = !self.folds();
        let leaving = !all_open && {
            // Only a change back needs the selection looked at.
            let before = self.lines.len();
            self.lines.set_all_open(false);
            self.lines.len() != before
        };
        self.lines.set_all_open(all_open);
        if leaving {
            for section in 0..self.lines.sections().list.len() {
                if self.lines.is_folded(section) {
                    self.selection.folded(&self.lines, section);
                }
            }
        }
    }
}

/// After a change of layout, size or density: new images, header and scroll,
/// with the first line shown staying first.
pub fn apply(change: impl FnOnce(&mut Settings)) {
    rename::end();
    let first = with(|l| {
        let first = l.first_shown();
        change(&mut l.settings);
        l.sync_folds();
        l.hover = None;
        l.band = None;
        let picture = l.metrics().picture;
        l.images = Some(Images::new(picture, picture, picture));
        first
    })
    .flatten();
    header::apply();
    apply_theme();
    update_scroll();
    with(|l| {
        if let Some(first) = first {
            l.put_first(first);
        }
    });
    // A layout that flows the other way starts where its focus is.
    match with(|l| l.focus_line()).flatten() {
        Some(line) => show_line(line),
        None => update_scroll(),
    }
    refresh();
}

/// After a change of the sort or the grouping: the same selection and focus,
/// all sections open.
pub fn rearrange(change: impl FnOnce(&mut Settings)) {
    rename::end();
    with(|l| {
        let started = Instant::now();
        change(&mut l.settings);
        l.lines = arrange(&l.rows, &l.sort_rows, &l.settings);
        let all_open = !l.folds();
        l.lines.set_all_open(all_open);
        l.selection.regrouped();
        l.hover = None;
        l.arranged = started.elapsed();
    });
    header::apply();
    update_scroll();
    match with(|l| l.focus_line()).flatten() {
        Some(line) => show_line(line),
        None => {
            with(|l| l.scroll = 0);
            update_scroll();
        }
    }
    refresh();
}

/// Folds or unfolds a section, and keeps the focus in sight.
pub fn fold(section: usize, folded: bool) {
    rename::end();
    let done = with(|l| {
        if !l.folds() || !l.lines.set_folded(section, folded) {
            return false;
        }
        if folded {
            l.selection.folded(&l.lines, section);
        } else {
            l.selection.unfolded(&l.lines, section);
        }
        l.hover = None;
        true
    });
    if done == Some(true) {
        update_scroll();
        refresh();
    }
}

pub fn fold_all(folded: bool) {
    let count = with(|l| l.lines.sections().list.len()).unwrap_or(0);
    for section in 0..count {
        fold(section, folded);
    }
}

pub fn select_all() {
    with(|l| l.selection.select_all(&l.lines));
    refresh();
}

fn apply_theme() {
    let Some((hwnd, header, dark)) = with(|l| {
        l.ux.set_app_mode(if l.settings.dark {
            AppMode::ForceDark
        } else {
            AppMode::ForceLight
        });
        l.ux.allow_for_window(l.hwnd, l.settings.dark);
        l.ux.allow_for_window(l.header, l.settings.dark);
        (l.hwnd, l.header, l.settings.dark)
    }) else {
        return;
    };
    input::theme(
        hwnd,
        if dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        },
    );
    input::theme(
        header,
        if dark {
            "DarkMode_ItemsView"
        } else {
            "ItemsView"
        },
    );
}

/// All the state is in [`LIST`].
struct Handler;

impl WindowHandler for Handler {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        input::handle(hwnd, msg, wparam, lparam)
    }
}

/// Makes the list as a child of `parent`. One per thread, in this trial.
pub fn create(parent: HWND, rows: Vec<Row>, settings: Settings) -> windows::core::Result<HWND> {
    let spec = WindowSpec::new("YpoLite.YPlore.S18.List", "")
        .with_style(
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | WS_CLIPCHILDREN,
            WINDOW_EX_STYLE(0),
        )
        .with_owner(parent);
    let hwnd = window::create(&spec, Box::new(Handler))?;
    // The shared window class does not ask for double clicks.
    // SAFETY: the style of our own window's class, one bit added.
    unsafe {
        let style = GetClassLongPtrW(hwnd, GCL_STYLE) as isize;
        SetClassLongPtrW(hwnd, GCL_STYLE, style | CS_DBLCLKS.0 as isize);
    }
    let header = header::create(hwnd)?;
    // SAFETY: our own window.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let rows = Rc::new(rows);
    let sort_rows = Rc::new(sort_rows(&rows));
    let started = Instant::now();
    let lines = arrange(&rows, &sort_rows, &settings);
    let state = List {
        hwnd,
        parent,
        header,
        dpi,
        settings,
        selection: Selection::new(rows.len()),
        rows,
        sort_rows,
        plan: Plan::new(
            &lines,
            Spec {
                flow: Flow::Down,
                per: 1,
                cell: (1, 1),
                heading: 1,
                left: 0,
                width: 1,
            },
        ),
        lines,
        scroll: 0,
        column: 0,
        hover: None,
        band: None,
        typed: (String::new(), Instant::now()),
        edit: HWND::default(),
        edited: None,
        fonts: Fonts::new(dpi),
        images: None,
        widths: COLUMNS.map(|(_, width)| scale(width, dpi)),
        paints: PaintTimes::default(),
        arranged: started.elapsed(),
        ux: UxDark::load(),
    };
    LIST.set(Some(state));
    header::fill(header);
    apply(|_| {});
    Ok(hwnd)
}

/// The rename box on the focused item.
pub fn start_rename() {
    rename::start();
}
