//! A **UI Automation client**, the way a screen reader reads a window (spike
//! S20's, trimmed). It is given one list's window and reads **only that**, and
//! says in text what it got, so that two lists can be put side by side.
//!
//! The client runs on a thread of its own (COM, multithreaded) while the
//! thread of the list pumps messages and answers: the list must be free to.

use std::fmt::Write;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationGridPattern,
    IUIAutomationSelectionItemPattern, IUIAutomationSelectionPattern, IUIAutomationTablePattern,
    IUIAutomationTreeWalker, UIA_GridPatternId, UIA_ListItemControlTypeId, UIA_PATTERN_ID,
    UIA_ScrollPatternId, UIA_SelectionItemPatternId, UIA_SelectionPatternId, UIA_TablePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    TranslateMessage,
};
use windows::core::{Interface, Result};

/// The items said by name.
const SHOWN: usize = 6;
/// What a client may take before the check says it hung.
const LONGEST: Duration = Duration::from_secs(60);

fn pattern<T: Interface>(element: &IUIAutomationElement, id: UIA_PATTERN_ID) -> Option<T> {
    // SAFETY: an element we hold.
    unsafe { element.GetCurrentPatternAs::<T>(id) }.ok()
}

fn name_of(element: &IUIAutomationElement) -> String {
    // SAFETY: an element we hold.
    unsafe { element.CurrentName() }
        .map_or_else(|_| "?".to_string(), |name| String::from_utf16_lossy(&name))
}

pub struct Client {
    automation: IUIAutomation,
    walker: IUIAutomationTreeWalker,
}

impl Client {
    pub fn new() -> Result<Self> {
        // SAFETY: COM is initialised on this thread by the caller.
        unsafe {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            let walker = automation.ControlViewWalker()?;
            Ok(Self { automation, walker })
        }
    }

    fn list(&self, hwnd: HWND) -> Result<IUIAutomationElement> {
        // SAFETY: a window handle; a stale one is an error.
        unsafe { self.automation.ElementFromHandle(hwnd) }
    }

    /// The names of the selected items, through the list's selection pattern:
    /// how many, and the first of them.
    fn selection(&self, list: &IUIAutomationElement) -> Result<(i32, Vec<String>)> {
        let Some(selection) =
            pattern::<IUIAutomationSelectionPattern>(list, UIA_SelectionPatternId)
        else {
            return Ok((-1, Vec::new()));
        };
        // SAFETY: a pattern we hold.
        unsafe {
            let selected = selection.GetCurrentSelection()?;
            let count = selected.Length()?;
            let mut names = Vec::new();
            for at in 0..count.min(SHOWN as i32) {
                names.push(name_of(&selected.GetElement(at)?));
            }
            Ok((count, names))
        }
    }

    /// What the list says of itself, one fact a line, **without what is
    /// meant to differ** between lists (names of the list itself, ids).
    /// Two lists that show the same rows give the same text.
    pub fn digest(&self, hwnd: HWND) -> Result<String> {
        let list = self.list(hwnd)?;
        let mut out = String::new();
        let has = |id| {
            // SAFETY: an element we hold.
            unsafe { list.GetCurrentPattern(id) }.is_ok_and(|found| !found.as_raw().is_null())
        };
        let _ = writeln!(
            out,
            "patterns: selection={} scroll={} grid={} table={}",
            has(UIA_SelectionPatternId),
            has(UIA_ScrollPatternId),
            has(UIA_GridPatternId),
            has(UIA_TablePatternId)
        );
        // The items among the children (the header may come among them).
        let mut items = Vec::new();
        let mut selected_items = Vec::new();
        // SAFETY: elements we hold.
        let mut next = unsafe { self.walker.GetFirstChildElement(&list) }.ok();
        while let Some(element) = next {
            // SAFETY: as above.
            let is_item = unsafe { element.CurrentControlType() }
                .is_ok_and(|kind| kind == UIA_ListItemControlTypeId);
            if is_item && items.len() < SHOWN {
                items.push(name_of(&element));
            }
            if is_item
                && let Some(item) = pattern::<IUIAutomationSelectionItemPattern>(
                    &element,
                    UIA_SelectionItemPatternId,
                )
                // SAFETY: a pattern we hold.
                && unsafe { item.CurrentIsSelected() }.is_ok_and(|on| on.as_bool())
                && selected_items.len() < SHOWN
            {
                selected_items.push(name_of(&element));
            }
            // SAFETY: as above.
            next = unsafe { self.walker.GetNextSiblingElement(&element) }.ok();
        }
        let _ = writeln!(out, "first items: {}", items.join(", "));
        let _ = writeln!(
            out,
            "items that say selected: {}",
            selected_items.join(", ")
        );
        if let Some(grid) = pattern::<IUIAutomationGridPattern>(&list, UIA_GridPatternId) {
            // SAFETY: a pattern we hold.
            unsafe {
                let _ = writeln!(
                    out,
                    "grid: {} rows, {} columns",
                    grid.CurrentRowCount()?,
                    grid.CurrentColumnCount()?
                );
                match grid.GetItem(1, 2) {
                    Ok(cell) => {
                        let _ = writeln!(out, "cell (1, 2): “{}”", name_of(&cell));
                    }
                    Err(error) => {
                        let _ = writeln!(out, "cell (1, 2): {error}");
                    }
                }
            }
        }
        if let Some(table) = pattern::<IUIAutomationTablePattern>(&list, UIA_TablePatternId) {
            // SAFETY: a pattern we hold.
            unsafe {
                if let Ok(headers) = table.GetCurrentColumnHeaders() {
                    let mut names = Vec::new();
                    for at in 0..headers.Length()? {
                        names.push(name_of(&headers.GetElement(at)?));
                    }
                    let _ = writeln!(out, "column headers: {}", names.join(", "));
                }
            }
        }
        let (count, names) = self.selection(&list)?;
        let _ = writeln!(out, "selection: {count}: {}", names.join(", "));
        Ok(out)
    }

    /// How many items the selection pattern says are selected, and the time
    /// it took to be told (everything selected is the dearest case).
    pub fn selected(&self, hwnd: HWND) -> Result<(i32, Duration)> {
        let list = self.list(hwnd)?;
        let started = Instant::now();
        let (count, _) = self.selection(&list)?;
        Ok((count, started.elapsed()))
    }
}

/// Runs `work` as a client on a thread of its own, while this thread pumps
/// its messages so that the list can answer. `None` if there is no UI
/// Automation to make a client of, or the client took too long.
pub fn ask<T: Send + 'static>(
    work: impl FnOnce(&Client) -> Result<T> + Send + 'static,
) -> Option<Result<T>> {
    let worker = std::thread::spawn(move || {
        // SAFETY: once, on this new thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let client = Client::new().ok()?;
        Some(work(&client))
    });
    let started = Instant::now();
    let mut message = MSG::default();
    while !worker.is_finished() {
        assert!(started.elapsed() < LONGEST, "the client hung");
        // SAFETY: this thread's own queue.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            // Wakes as soon as there is a message, so that calls do not wait.
            MsgWaitForMultipleObjects(None, false, 5, QS_ALLINPUT);
        }
    }
    worker.join().expect("the client's thread")
}
