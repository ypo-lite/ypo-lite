//! Window classes, the window procedure, and the message loop.
//!
//! The tricky part of any Win32 application in Rust is routing the C callback
//! (`wndproc`) back to a Rust value. The pattern used here is the canonical
//! one:
//!
//! 1. the handler is boxed and passed through `CreateWindowExW`'s `lpParam`,
//! 2. `WM_NCCREATE` stores that pointer in the window's `GWLP_USERDATA` slot,
//! 3. every later message borrows the handler back from that slot,
//! 4. `WM_NCDESTROY` (the very last message a window receives) drops the box.
//!
//!
//! A handler must not run a modal loop (menu, drag, dialog) from inside its own
//! call: the messages the loop pumps re-enter the handler while the outer call
//! still holds `&mut self`. Use [`defer`] to run it after the call has
//! returned; [`nesting`] says how deep the thread is.
//!
//! Nothing in the applications needs `unsafe`, which is exactly the point.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;

use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{ClientToScreen, HBRUSH, InvalidateRect, ScreenToClient};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::UI::Controls::TOOLTIPS_CLASSW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    GWLP_USERDATA, GetClientRect, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, HICON, HMENU, IDC_ARROW, KillTimer, LoadCursorW, MSG,
    PostMessageW, PostQuitMessage, RegisterClassExW, SHOW_WINDOW_CMD, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_NCCREATE, WM_NCDESTROY, WNDCLASSEXW, WS_CHILD, WS_EX_TOPMOST,
    WS_OVERLAPPEDWINDOW, WS_POPUP,
};
use windows::core::{Error, HSTRING, PCWSTR, Result};

/// Implemented by whatever owns the state behind a window.
///
/// Return `Some(result)` for messages you handled, `None` to let
/// `DefWindowProcW` do its job.
pub trait WindowHandler {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT>;
}

/// Icons registered with the window class: shown in Alt+Tab (`large`) and in
/// the window caption or task switcher list (`small`). `None` falls back to
/// the system default.
#[derive(Clone, Copy, Default)]
pub struct WindowIcons {
    pub large: Option<HICON>,
    pub small: Option<HICON>,
}

/// Everything [`create`] needs to know. Build one with [`WindowSpec::hidden`]
/// or [`WindowSpec::new`] and adjust the fields that matter.
#[derive(Clone, Copy)]
pub struct WindowSpec<'a> {
    /// Window class name. Must be unique inside the process — prefix it with
    /// the application, e.g. `"YpoLite.YSnap.Main"`.
    pub class: &'a str,
    pub title: &'a str,
    pub style: WINDOW_STYLE,
    pub ex_style: WINDOW_EX_STYLE,
    /// Screen position and size, in physical pixels.
    pub position: (i32, i32),
    pub size: (i32, i32),
    pub icons: WindowIcons,
    /// A `WS_POPUP`'s owner — unrelated to child-window parenting, this
    /// only groups the window with another in Z-order (kept directly above
    /// its owner, moving with it). Two or more owned `WS_EX_TOPMOST` popups
    /// sharing an owner stay reliably stacked together; two independent,
    /// owner-less topmost popups from the same process have no such
    /// relationship for Windows to maintain, and rely on `SetWindowPos`
    /// call order alone — which is not reliable enough for two that must
    /// both stay visible at once (see [`y_core`](crate)'s overlay usage).
    pub owner: Option<HWND>,
}

impl<'a> WindowSpec<'a> {
    /// A plain top-level window, not shown until `ShowWindow`.
    pub const fn new(class: &'a str, title: &'a str) -> Self {
        Self {
            class,
            title,
            style: WS_OVERLAPPEDWINDOW,
            ex_style: WINDOW_EX_STYLE(0),
            position: (0, 0),
            size: (0, 0),
            icons: WindowIcons {
                large: None,
                small: None,
            },
            owner: None,
        }
    }

    /// The message window of a tray application: created, never shown.
    ///
    /// Note that this is a plain top-level window rather than a message-only
    /// window (`HWND_MESSAGE`). Message-only windows do not receive broadcast
    /// messages, and the `TaskbarCreated` broadcast is what tells us to
    /// restore the tray icon after Explorer restarts.
    pub const fn hidden(class: &'a str, title: &'a str) -> Self {
        Self::new(class, title)
    }

    pub const fn with_icons(mut self, icons: WindowIcons) -> Self {
        self.icons = icons;
        self
    }

    pub const fn with_style(mut self, style: WINDOW_STYLE, ex_style: WINDOW_EX_STYLE) -> Self {
        self.style = style;
        self.ex_style = ex_style;
        self
    }

    pub const fn with_bounds(mut self, position: (i32, i32), size: (i32, i32)) -> Self {
        self.position = position;
        self.size = size;
        self
    }

    pub const fn with_owner(mut self, owner: HWND) -> Self {
        self.owner = Some(owner);
        self
    }
}

/// Creates a window and hands ownership of `handler` to it; the handler is
/// dropped when the window is destroyed.
pub fn create(spec: &WindowSpec<'_>, handler: Box<dyn WindowHandler>) -> Result<HWND> {
    let instance = unsafe { GetModuleHandleW(None)? };
    let class = HSTRING::from(spec.class);

    let window_class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wndproc),
        hInstance: instance.into(),
        hIcon: spec.icons.large.unwrap_or_default(),
        hIconSm: spec.icons.small.unwrap_or_default(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        hbrBackground: HBRUSH::default(),
        lpszClassName: PCWSTR(class.as_ptr()),
        ..Default::default()
    };

    // A zero return means failure; ignore "already registered" so a class can
    // back more than one window.
    if unsafe { RegisterClassExW(&window_class) } == 0 {
        let error = Error::from_thread();
        if error.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
            return Err(error);
        }
    }

    // `Box<dyn Trait>` is a fat pointer, so box it once more to get something
    // that fits in the single pointer-sized `GWLP_USERDATA` slot.
    let handler = Box::into_raw(Box::new(handler));

    let hwnd = unsafe {
        CreateWindowExW(
            spec.ex_style,
            PCWSTR(class.as_ptr()),
            &HSTRING::from(spec.title),
            spec.style,
            spec.position.0,
            spec.position.1,
            spec.size.0,
            spec.size.1,
            spec.owner,
            None,
            Some(instance.into()),
            Some(handler as *const c_void),
        )
    };

    match hwnd {
        Ok(hwnd) => Ok(hwnd),
        Err(error) => {
            // The window never came to life, so `WM_NCDESTROY` will not run:
            // reclaim the handler here to avoid leaking it.
            drop(unsafe { Box::from_raw(handler) });
            Err(error)
        }
    }
}

/// A window of a system class (an edit box, a list view, a header, a tooltip)
/// made inside another window: what [`create`] is not for, since that one
/// registers a class of ours and hands the window a handler.
///
/// The window is made at (0, 0) with the given size (0 by default), for the
/// caller to place; it is shown only if [`Control::style`] gave it
/// `WS_VISIBLE`. The class must be registered already (the common controls
/// are, by the application's manifest).
///
/// ```text
/// let edit = Control::child(w!("EDIT"), parent)
///     .style(WINDOW_STYLE(ES_AUTOHSCROLL as u32))
///     .id(EDIT_ID)
///     .create()?;
/// ```
pub struct Control {
    class: PCWSTR,
    parent: HWND,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
    id: isize,
    size: (i32, i32),
}

impl Control {
    /// A child of `parent` (`WS_CHILD`) of the class `class`.
    pub fn child(class: PCWSTR, parent: HWND) -> Self {
        Self {
            class,
            parent,
            style: WS_CHILD,
            ex_style: WINDOW_EX_STYLE(0),
            id: 0,
            size: (0, 0),
        }
    }

    /// A tooltip window owned by `owner`: always on top, a popup, with the
    /// `TTS_*` bits `tooltip_style`.
    pub fn tooltip(owner: HWND, tooltip_style: u32) -> Self {
        Self {
            class: TOOLTIPS_CLASSW,
            parent: owner,
            style: WS_POPUP | WINDOW_STYLE(tooltip_style),
            ex_style: WS_EX_TOPMOST,
            id: 0,
            size: (0, 0),
        }
    }

    /// Adds `bits` to the window style (`ES_*`, `LVS_*`, `WS_VISIBLE`…).
    pub fn style(mut self, bits: WINDOW_STYLE) -> Self {
        self.style |= bits;
        self
    }

    /// Adds `bits` to the extended style (`WS_EX_*`).
    pub fn ex_style(mut self, bits: WINDOW_EX_STYLE) -> Self {
        self.ex_style |= bits;
        self
    }

    /// The control id the parent finds it by (`WM_COMMAND`, `GetDlgItem`).
    pub fn id(mut self, id: isize) -> Self {
        self.id = id;
        self
    }

    /// Its size at creation, in pixels.
    pub fn size(mut self, width: i32, height: i32) -> Self {
        self.size = (width, height);
        self
    }

    /// Makes the window. It belongs to its parent and is destroyed with it.
    ///
    /// # Errors
    ///
    /// The Windows error when the class is unknown or the parent is gone.
    pub fn create(self) -> Result<HWND> {
        let menu = (self.id != 0).then_some(HMENU(self.id as *mut c_void));
        // SAFETY: a system class, no creation parameter; `class` is a
        // NUL-terminated string of the caller that outlives the call.
        unsafe {
            CreateWindowExW(
                self.ex_style,
                self.class,
                PCWSTR::null(),
                self.style,
                0,
                0,
                self.size.0,
                self.size.1,
                Some(self.parent),
                menu,
                None,
                None,
            )
        }
    }
}

/// Asks Windows to send `WM_MOUSELEAVE` to `hwnd` once the pointer leaves it.
///
/// One-shot: Windows forgets the request once it has fired, so a window that
/// wants to know about every exit calls this again on a `WM_MOUSEMOVE`.
///
/// Returns whether Windows accepted the request. Without it no `WM_MOUSELEAVE`
/// arrives, and a hover state lasts until the next move: callers that only
/// hover may ignore the result.
pub fn track_mouse_leave(hwnd: HWND) -> bool {
    let mut event = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe { TrackMouseEvent(&mut event) }.is_ok()
}

/// The paint sequence of a `WM_PAINT`: `draw` gets the device context of the
/// area to paint (`BeginPaint`, closed again after it).
pub fn paint(hwnd: HWND, draw: impl FnOnce(windows::Win32::Graphics::Gdi::HDC)) {
    use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: paired with `EndPaint` below, on the same window.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    draw(hdc);
    // SAFETY: the pair of the call above.
    let _ = unsafe { EndPaint(hwnd, &ps) };
}

/// Standard message pump. Returns once a window calls [`quit`].
pub fn run_message_loop() -> Result<()> {
    let mut msg = MSG::default();
    loop {
        match unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 {
            0 => return Ok(()),                     // WM_QUIT
            -1 => return Err(Error::from_thread()), // invalid window / bad params
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
}

/// Convenience for handlers: end the message loop.
pub fn quit(exit_code: i32) {
    unsafe { PostQuitMessage(exit_code) };
}

thread_local! {
    /// How many window-procedure calls of this thread are running, counting
    /// the ones nested inside another (see [`nesting`]).
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    /// Work queued by [`defer`], run once the outermost call has returned.
    static DEFERRED: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
}

/// How deep inside window-procedure calls this thread is: 0 outside any, 1
/// in a handler, 2 or more in a handler reached while another was running.
///
/// That happens in two ways. A handler can send a message to its own window
/// (`SetFocus`, `SetWindowPos` and `ShowWindow` do, through `WM_SETFOCUS`,
/// `WM_SIZE`, …). And a handler can start a modal loop (a menu, a drag, a
/// message box): the loop pumps messages, and they arrive in the same handler
/// while the outer call is still on the stack, which holds the `&mut self`.
/// Rust does not allow two live `&mut` to one value, so a handler that
/// starts a modal loop must not do it from inside its own call: use
/// [`defer`].
pub fn nesting() -> u32 {
    DEPTH.with(Cell::get)
}

/// Runs `work` as soon as no window-procedure call of this thread is on the
/// stack: after the current message's handler (and its nested ones) have
/// returned, or immediately when called from outside a handler.
///
/// For what must not run inside the handler: a modal loop (`TrackPopupMenu`,
/// `DoDragDrop`, a dialog). The loop then runs with no `&mut` to the handler
/// outstanding, and the messages it pumps reach the handler as ordinary,
/// non-nested calls. The closure usually posts a private message back with
/// the outcome.
pub fn defer(work: impl FnOnce() + 'static) {
    if nesting() == 0 {
        work();
    } else {
        DEFERRED.with(|queue| queue.borrow_mut().push(Box::new(work)));
    }
}

/// Runs the queued work, in order. Work queued meanwhile runs too.
fn run_deferred() {
    loop {
        let batch = DEFERRED.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
        if batch.is_empty() {
            return;
        }
        for work in batch {
            work();
        }
    }
}

// --- Message parameters and small window helpers -----------------------------

/// The low 16 bits of a `WPARAM` or `LPARAM` value (`LOWORD`).
pub fn loword(value: usize) -> u16 {
    (value & 0xFFFF) as u16
}

/// Bits 16 to 31 of a `WPARAM` or `LPARAM` value (`HIWORD`). For a wheel
/// message's delta, take it `as i16`.
pub fn hiword(value: usize) -> u16 {
    ((value >> 16) & 0xFFFF) as u16
}

/// The point packed in a mouse message's `lParam` (`GET_X_LPARAM`,
/// `GET_Y_LPARAM`): each half is signed, as a point left of or above a
/// window's origin, or on a monitor left of the primary one, is negative.
pub fn lparam_point(lparam: LPARAM) -> (i32, i32) {
    let value = lparam.0 as usize;
    (loword(value) as i16 as i32, hiword(value) as i16 as i32)
}

/// The width and height of `hwnd`'s client area; `(0, 0)` if it cannot be
/// asked (the window is gone).
pub fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: a valid out pointer; a bad window only makes the call fail.
    let _ = unsafe { GetClientRect(hwnd, &mut rect) };
    (rect.right, rect.bottom)
}

// --- Plain window calls ------------------------------------------------------
//
// Calls that cannot break memory safety: a window or timer that is gone only
// makes Windows refuse, and the refusal changes nothing for the caller. Here
// once, so the applications write them without `unsafe`.

/// The text of `hwnd`: the content of an edit box, the title of a window.
///
/// Read from the system's own copy, so a window of another process that
/// does not answer cannot block the caller. Empty when there is none, or
/// when `hwnd` is gone.
pub fn text(hwnd: HWND) -> String {
    // SAFETY: reads the text of a window; the buffer has the length it announced.
    unsafe {
        let length = GetWindowTextLengthW(hwnd).max(0) as usize;
        if length == 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; length + 1];
        let copied = GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied])
    }
}

/// Marks `hwnd`, a window of this process, so that another process can find it
/// ([`crate::single_instance::show_marked_window`]). The mark goes with the
/// window.
pub fn mark(hwnd: HWND, name: &str) {
    let name = HSTRING::from(name);
    // SAFETY: our own window, a NUL-terminated name; the value is a plain
    // number, never read as a handle.
    let _ = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SetPropW(
            hwnd,
            PCWSTR(name.as_ptr()),
            Some(windows::Win32::Foundation::HANDLE(1 as _)),
        )
    };
}

/// Sets the text of `hwnd`, a window of this process (an edit box, a title).
/// Nothing to act on when it fails (the window is gone).
pub fn set_text(hwnd: HWND, text: &str) {
    let text = HSTRING::from(text);
    // SAFETY: `text` is NUL-terminated and outlives the call.
    let _ = unsafe { SetWindowTextW(hwnd, &text) };
}

/// The DPI of the monitor `hwnd` is on, at least 96 (`GetDpiForWindow` gives 0
/// for a window that is gone).
pub fn dpi(hwnd: HWND) -> u32 {
    // SAFETY: no pointer.
    unsafe { GetDpiForWindow(hwnd) }.max(96)
}

/// How much larger than at 96 DPI `hwnd` draws: `1.0`, `1.25`, `1.5`…
pub fn dpi_scale(hwnd: HWND) -> f32 {
    dpi(hwnd) as f32 / 96.0
}

/// Starts (or restarts) timer `id` of `hwnd`: `WM_TIMER` with `id` in
/// `wParam` every `ms` milliseconds until [`kill_timer`].
pub fn set_timer(hwnd: HWND, id: usize, ms: u32) {
    // SAFETY: no callback, no pointer.
    let _ = unsafe { SetTimer(Some(hwnd), id, ms, None) };
}

/// Stops timer `id` of `hwnd`; nothing if it is not running.
pub fn kill_timer(hwnd: HWND, id: usize) {
    // SAFETY: no pointer.
    let _ = unsafe { KillTimer(Some(hwnd), id) };
}

/// Asks for `area` of `hwnd`'s client area (all of it: `None`) to be
/// painted again, the background not erased.
pub fn invalidate(hwnd: HWND, area: Option<&RECT>) {
    // SAFETY: `area`, if any, is read during the call only.
    let _ = unsafe { InvalidateRect(Some(hwnd), area.map(|r| r as *const RECT), false) };
}

/// The longest time between two clicks of a double click, in milliseconds
/// (the user's setting).
pub fn double_click_ms() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    // SAFETY: a plain query.
    unsafe { GetDoubleClickTime() }
}

/// The mouse pointer in `hwnd`'s client coordinates.
pub fn cursor_in_client(hwnd: HWND) -> Option<POINT> {
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut point = POINT::default();
    // SAFETY: a valid out pointer.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some(to_client(hwnd, point))
}

/// The mouse pointer becomes the standard arrow.
pub fn set_arrow_cursor() {
    use windows::Win32::UI::WindowsAndMessaging::SetCursor;
    // SAFETY: a shared system cursor, never freed.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(cursor));
        }
    }
}

/// The mouse pointer becomes the text I-beam.
pub fn set_text_cursor() {
    use windows::Win32::UI::WindowsAndMessaging::{IDC_IBEAM, SetCursor};
    // SAFETY: a shared system cursor, never freed.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, IDC_IBEAM) {
            SetCursor(Some(cursor));
        }
    }
}

/// The mouse pointer becomes the two arrows that set a width.
pub fn set_width_cursor() {
    use windows::Win32::UI::WindowsAndMessaging::{IDC_SIZEWE, SetCursor};
    // SAFETY: a shared system cursor, never freed.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, IDC_SIZEWE) {
            SetCursor(Some(cursor));
        }
    }
}

/// The mouse pointer becomes the hand of a link.
pub fn set_hand_cursor() {
    use windows::Win32::UI::WindowsAndMessaging::{IDC_HAND, SetCursor};
    // SAFETY: a shared system cursor, never freed.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, IDC_HAND) {
            SetCursor(Some(cursor));
        }
    }
}

/// The system's caret blink time in milliseconds: how long the caret stays on, then
/// off (the delay between two flips), or `None` if blinking is turned off.
pub fn caret_blink_ms() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::GetCaretBlinkTime;
    // SAFETY: a plain query. 0 is an error, `u32::MAX` (INFINITE) is "never".
    match unsafe { GetCaretBlinkTime() } {
        0 | u32::MAX => None,
        ms => Some(ms),
    }
}

/// Tells the input method where the text caret is, in `hwnd`'s client
/// pixels (`x`, `y` its top, `height` its length): the emoji panel
/// (Win+.), the candidate lists and the composition appear next to it, and
/// not at a corner of the screen.
pub fn set_caret_position(hwnd: HWND, x: i32, y: i32, height: i32) {
    use windows::Win32::UI::Input::Ime::{
        CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, ImmGetContext,
        ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow,
    };
    // SAFETY: the context is released before returning; the forms are read
    // during the calls only.
    unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_invalid() {
            return;
        }
        let point = POINT { x, y };
        let _ = ImmSetCompositionWindow(
            context,
            &COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: point,
                rcArea: RECT::default(),
            },
        );
        let below = RECT {
            left: x,
            top: y,
            right: x + 1,
            bottom: y + height,
        };
        let _ = ImmSetCandidateWindow(
            context,
            &CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_EXCLUDE,
                ptCurrentPos: POINT { x, y: y + height },
                rcArea: below,
            },
        );
        let _ = ImmSetCandidateWindow(
            context,
            &CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_CANDIDATEPOS,
                ptCurrentPos: POINT { x, y: y + height },
                rcArea: RECT::default(),
            },
        );
        let _ = ImmReleaseContext(hwnd, context);
    }
    // The emoji panel and the screen readers look for the system caret too:
    // one that is never shown (no `ShowCaret`), only placed.
    // SAFETY: plain calls on the window of this thread.
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{CreateCaret, SetCaretPos};
        if CreateCaret(hwnd, None, 1, height.max(1)).is_ok() {
            let _ = SetCaretPos(x, y);
        }
    }
}

/// `point`, given on the screen, in `hwnd`'s client coordinates.
pub fn to_client(hwnd: HWND, point: POINT) -> POINT {
    let mut point = point;
    // SAFETY: a valid in-out pointer.
    let _ = unsafe { ScreenToClient(hwnd, &mut point) };
    point
}

/// `point`, given in `hwnd`'s client coordinates, on the screen.
pub fn to_screen(hwnd: HWND, point: POINT) -> POINT {
    let mut point = point;
    // SAFETY: a valid in-out pointer.
    let _ = unsafe { ClientToScreen(hwnd, &mut point) };
    point
}

/// Shows, hides, restores… `hwnd` (`SW_SHOWNA`, `SW_HIDE`, `SW_RESTORE`, …).
pub fn show(hwnd: HWND, how: SHOW_WINDOW_CMD) {
    // SAFETY: no pointer.
    let _ = unsafe { ShowWindow(hwnd, how) };
}

/// Gives the keyboard to `hwnd`, a window of this thread.
pub fn focus(hwnd: HWND) {
    // SAFETY: no pointer.
    let _ = unsafe { SetFocus(Some(hwnd)) };
}

/// Whether `hwnd` is the window the user is working in.
pub fn is_foreground(hwnd: HWND) -> bool {
    // SAFETY: no argument.
    let foreground = unsafe { GetForegroundWindow() };
    foreground == hwnd
}

/// Asks Windows to make `hwnd` the foreground window. Windows refuses unless
/// the process has the right to take it (it just received a hotkey or a click);
/// the caller finds out with [`is_foreground`].
pub fn set_foreground(hwnd: HWND) {
    // SAFETY: no pointer.
    let _ = unsafe { SetForegroundWindow(hwnd) };
}

/// Sends every mouse event, wherever the pointer is, to `hwnd` (a window of
/// this thread) until [`release_capture`].
pub fn capture_mouse(hwnd: HWND) {
    // SAFETY: no pointer; the previous owner it returns is of no use here.
    let _ = unsafe { SetCapture(hwnd) };
}

/// Ends [`capture_mouse`]; nothing if the mouse is not captured.
pub fn release_capture() {
    // SAFETY: no argument.
    let _ = unsafe { ReleaseCapture() };
}

/// Whether `hwnd` holds the mouse capture of [`capture_mouse`].
pub fn has_capture(hwnd: HWND) -> bool {
    // SAFETY: no argument.
    let holder = unsafe { GetCapture() };
    holder == hwnd
}

/// Posts `message` to `hwnd`'s queue and returns at once. Nothing to act on
/// when it fails (the window is gone, or the queue is full), so the failure is
/// dropped: a caller that must know uses [`post_box`].
pub fn post(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) {
    // SAFETY: the parameters are plain numbers, not read as pointers by us.
    let _ = unsafe { PostMessageW(Some(hwnd), message, wparam, lparam) };
}

/// Moved to [`crate::text`]; kept here for the applications that import it
/// from `window`.
pub use crate::text::wide;

/// Posts `message` to `hwnd` with `value` boxed in `lParam`: how a worker
/// hands a result to the UI thread. The window takes it back with
/// [`take_box`], exactly once. If the message cannot be posted (the window
/// is gone, the queue is full), `value` comes back in `Err` so the caller
/// can try another window or drop it; nothing leaks.
pub fn post_box<T: Send + 'static>(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    value: T,
) -> std::result::Result<(), T> {
    let boxed = Box::into_raw(Box::new(value));
    // SAFETY: posting is safe whatever the window; the pointer is handed
    // over only if the message is queued.
    let posted = unsafe { PostMessageW(Some(hwnd), message, wparam, LPARAM(boxed as isize)) };
    match posted {
        Ok(()) => Ok(()),
        // SAFETY: not queued, so still ours, and taken back once.
        Err(_) => Err(*unsafe { Box::from_raw(boxed) }),
    }
}

/// Takes back the value [`post_box`] put in `lParam`.
///
/// # Safety
///
/// `lparam` must be that of a message posted by [`post_box`] with a value of
/// type `T`, and each message's value must be taken exactly once (a message
/// that is never handled leaks its value).
pub unsafe fn take_box<T>(lparam: LPARAM) -> Box<T> {
    // SAFETY: the caller's promise: a `Box<T>` from `post_box`, taken once.
    unsafe { Box::from_raw(lparam.0 as *mut T) }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        // SAFETY: on WM_NCCREATE `lparam` points to the CREATESTRUCTW, whose
        // `lpCreateParams` is the boxed handler `create` passed. From then on
        // GWLP_USERDATA holds it until WM_NCDESTROY frees it, below.
        if msg == WM_NCCREATE {
            let create = lparam.0 as *const CREATESTRUCTW;
            let handler = (*create).lpCreateParams as isize;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, handler);
        }

        let handler = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Box<dyn WindowHandler>;

        // Messages sent before WM_NCCREATE (WM_GETMINMAXINFO) have no handler yet.
        let result = if handler.is_null() {
            None
        } else {
            DEPTH.with(|depth| depth.set(depth.get() + 1));
            let result = (*handler).handle_message(hwnd, msg, wparam, lparam);
            DEPTH.with(|depth| depth.set(depth.get() - 1));
            result
        };

        // Nothing of ours is running now: the work a handler asked to run
        // outside itself (see `defer`) can go, before the handler is dropped.
        if nesting() == 0 {
            run_deferred();
        }

        // WM_NCDESTROY is the last message the window ever sees.
        if msg == WM_NCDESTROY && !handler.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(handler));
        }

        result.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
    }
}

/// Tells Windows why `hwnd` refuses to shut down or log off, to be shown to
/// the user. Call [`allow_shutdown`] once it no longer does.
///
/// # Errors
///
/// Windows refuses the reason.
pub fn block_shutdown(hwnd: HWND, reason: &str) -> windows::core::Result<()> {
    let reason = HSTRING::from(reason);
    // SAFETY: a window of this process and a string that outlives the call.
    unsafe { ShutdownBlockReasonCreate(hwnd, &reason) }
}

/// Takes back what [`block_shutdown`] said.
pub fn allow_shutdown(hwnd: HWND) {
    // SAFETY: a window of this process; nothing to remove is not an error
    // worth telling.
    let _ = unsafe { ShutdownBlockReasonDestroy(hwnd) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, SendMessageW, WM_APP};

    thread_local! {
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn note(text: &str) {
        LOG.with(|log| log.borrow_mut().push(text.to_string()));
    }

    struct Probe;

    impl WindowHandler for Probe {
        fn handle_message(
            &mut self,
            hwnd: HWND,
            msg: u32,
            _: WPARAM,
            _: LPARAM,
        ) -> Option<LRESULT> {
            match msg {
                m if m == WM_APP + 1 => {
                    note(&format!("outer at {}", nesting()));
                    defer(|| note(&format!("deferred at {}", nesting())));
                    // A message to our own window: handled while this call
                    // is still running.
                    unsafe { SendMessageW(hwnd, WM_APP + 2, None, None) };
                    note("outer ends");
                    Some(LRESULT(0))
                }
                m if m == WM_APP + 2 => {
                    note(&format!("nested at {}", nesting()));
                    Some(LRESULT(0))
                }
                _ => None,
            }
        }
    }

    #[test]
    fn nested_calls_are_counted_and_deferred_work_runs_after_them() {
        let spec = WindowSpec::hidden("YpoLite.Core.WindowTest", "test");
        let hwnd = create(&spec, Box::new(Probe)).unwrap();
        unsafe { SendMessageW(hwnd, WM_APP + 1, None, None) };
        let log = LOG.with(|log| log.borrow().clone());
        assert_eq!(
            log,
            ["outer at 1", "nested at 2", "outer ends", "deferred at 0"]
        );
        // Outside any handler, `defer` runs at once.
        defer(|| note("immediate"));
        assert_eq!(
            LOG.with(|log| log.borrow().last().cloned()).as_deref(),
            Some("immediate")
        );
        unsafe { DestroyWindow(hwnd).unwrap() };
    }

    #[test]
    fn the_point_of_a_mouse_message_is_signed() {
        // x = -5, y = 300.
        let lparam = LPARAM(((300 << 16) | 0xFFFB) as isize);
        assert_eq!(lparam_point(lparam), (-5, 300));
        assert_eq!(hiword(0x0078_0000) as i16, 120);
        assert_eq!(hiword(0xFF88_0000) as i16, -120);
    }

    #[test]
    fn a_boxed_value_goes_through_the_queue_and_comes_back_if_it_cannot() {
        let spec = WindowSpec::hidden("YpoLite.Core.BoxTest", "test");
        let hwnd = create(&spec, Box::new(Probe)).unwrap();
        post_box(hwnd, WM_APP + 9, WPARAM(0), String::from("there")).unwrap();
        let mut msg = MSG::default();
        let _ = unsafe { GetMessageW(&mut msg, Some(hwnd), WM_APP + 9, WM_APP + 9) };
        assert_eq!(*unsafe { take_box::<String>(msg.lParam) }, "there");
        unsafe { DestroyWindow(hwnd).unwrap() };
        assert_eq!(
            post_box(hwnd, WM_APP + 9, WPARAM(0), String::from("back")),
            Err(String::from("back"))
        );
    }
}
