//! Spike S20: a **UI Automation client**, the way a screen reader reads a
//! window. It is given one list's window and reads **only that** (no desktop
//! root, no system-wide focus), and says in text what it got, so that two
//! lists can be put side by side.

use std::fmt::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationGridPattern,
    IUIAutomationSelectionItemPattern, IUIAutomationSelectionPattern,
    IUIAutomationTableItemPattern, IUIAutomationTablePattern, IUIAutomationTreeWalker,
    UIA_GridPatternId, UIA_ItemContainerPatternId, UIA_PATTERN_ID, UIA_PositionInSetPropertyId,
    UIA_ScrollItemPatternId, UIA_ScrollPatternId, UIA_SelectionItemPatternId,
    UIA_SelectionPatternId, UIA_SizeOfSetPropertyId, UIA_TableItemPatternId, UIA_TablePatternId,
    UIA_ValuePatternId, UIA_VirtualizedItemPatternId,
};
use windows::Win32::UI::Accessibility::{
    IUIAutomationEventHandler, IUIAutomationEventHandler_Impl, TreeScope_Subtree, UIA_EVENT_ID,
    UIA_Selection_InvalidatedEventId, UIA_SelectionItem_ElementSelectedEventId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_DOWN;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_KEYDOWN};
use windows::core::{Interface, Ref, Result};
use windows_core::implement;

/// The rows said in full.
const SHOWN: usize = 3;
/// A walk is given up after this.
const LONGEST_WALK: Duration = Duration::from_secs(180);

const PATTERNS: [(UIA_PATTERN_ID, &str); 10] = [
    (UIA_SelectionPatternId, "Selection"),
    (UIA_SelectionItemPatternId, "SelectionItem"),
    (UIA_ScrollPatternId, "Scroll"),
    (UIA_ScrollItemPatternId, "ScrollItem"),
    (UIA_GridPatternId, "Grid"),
    (
        windows::Win32::UI::Accessibility::UIA_GridItemPatternId,
        "GridItem",
    ),
    (UIA_TablePatternId, "Table"),
    (UIA_TableItemPatternId, "TableItem"),
    (UIA_ItemContainerPatternId, "ItemContainer"),
    (UIA_VirtualizedItemPatternId, "VirtualizedItem"),
];

struct Client {
    automation: IUIAutomation,
    walker: IUIAutomationTreeWalker,
}

fn pattern<T: Interface>(element: &IUIAutomationElement, id: UIA_PATTERN_ID) -> Option<T> {
    // SAFETY: an element we hold.
    unsafe { element.GetCurrentPatternAs::<T>(id) }.ok()
}

fn name_of(element: &IUIAutomationElement) -> String {
    // SAFETY: an element we hold.
    unsafe { element.CurrentName() }.map_or_else(|_| "?".to_string(), |name| name.to_string())
}

/// What is said of one element, on one line.
fn describe(element: &IUIAutomationElement) -> String {
    // SAFETY: an element we hold; plain property reads.
    unsafe {
        let kind = element
            .CurrentLocalizedControlType()
            .map_or_else(|_| "?".to_string(), |text| text.to_string());
        let id = element.CurrentControlType().map_or(0, |id| id.0);
        let mut text = format!("{kind} ({id}) “{}”", name_of(element));
        let patterns: Vec<&str> = PATTERNS
            .iter()
            .chain([(UIA_ValuePatternId, "Value")].iter())
            .filter(|(id, _)| {
                element
                    .GetCurrentPattern(*id)
                    .is_ok_and(|found| !found.as_raw().is_null())
            })
            .map(|(_, name)| *name)
            .collect();
        let _ = write!(text, " [{}]", patterns.join(" "));
        for (property, label) in [
            (UIA_PositionInSetPropertyId, "position"),
            (UIA_SizeOfSetPropertyId, "of"),
        ] {
            let value = element
                .GetCurrentPropertyValue(property)
                .ok()
                .and_then(|value| i32::try_from(&value).ok());
            if let Some(value) = value.filter(|&value| value > 0) {
                let _ = write!(text, " {label}={value}");
            }
        }
        if element
            .CurrentHasKeyboardFocus()
            .is_ok_and(|on| on.as_bool())
        {
            text.push_str(" focused");
        }
        if element
            .CurrentIsKeyboardFocusable()
            .is_ok_and(|on| on.as_bool())
        {
            text.push_str(" focusable");
        }
        if element.CurrentIsOffscreen().is_ok_and(|on| on.as_bool()) {
            text.push_str(" offscreen");
        }
        if let Some(item) =
            pattern::<IUIAutomationSelectionItemPattern>(element, UIA_SelectionItemPatternId)
            && item.CurrentIsSelected().is_ok_and(|on| on.as_bool())
        {
            text.push_str(" selected");
        }
        text
    }
}

impl Client {
    fn new() -> Result<Self> {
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

    /// The first `most` children.
    fn children(&self, of: &IUIAutomationElement, most: usize) -> Vec<IUIAutomationElement> {
        let mut found = Vec::new();
        // SAFETY: elements we hold.
        let mut next = unsafe { self.walker.GetFirstChildElement(of) }.ok();
        while let Some(element) = next {
            if found.len() == most {
                break;
            }
            // SAFETY: as above.
            next = unsafe { self.walker.GetNextSiblingElement(&element) }.ok();
            found.push(element);
        }
        found
    }

    /// What a screen reader meets first: the list, its columns, its first
    /// rows and their cells, the selection.
    fn read(&self, hwnd: HWND, out: &mut String) -> Result<()> {
        let list = self.list(hwnd)?;
        let _ = writeln!(out, "list: {}", describe(&list));
        // The header comes among the children, before or after the rows.
        for child in self.children(&list, SHOWN + 1) {
            let _ = writeln!(out, "  {}", describe(&child));
            for part in self.children(&child, 6) {
                let _ = writeln!(out, "    {}", describe(&part));
            }
        }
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
                        let _ = writeln!(out, "grid item (1, 2): {}", describe(&cell));
                        if let Some(item) =
                            pattern::<IUIAutomationTableItemPattern>(&cell, UIA_TableItemPatternId)
                            && let Ok(headers) = item.GetCurrentColumnHeaderItems()
                        {
                            for at in 0..headers.Length()? {
                                let _ =
                                    writeln!(out, "  under: {}", name_of(&headers.GetElement(at)?));
                            }
                        }
                    }
                    Err(error) => {
                        let _ = writeln!(out, "grid item (1, 2): {error}");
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
        self.selection(&list, out)
    }

    fn selection(&self, list: &IUIAutomationElement, out: &mut String) -> Result<()> {
        let Some(selection) =
            pattern::<IUIAutomationSelectionPattern>(list, UIA_SelectionPatternId)
        else {
            let _ = writeln!(out, "selection: the list does not say");
            return Ok(());
        };
        // SAFETY: a pattern we hold.
        unsafe {
            let selected = selection.GetCurrentSelection()?;
            let count = selected.Length()?;
            let mut names = Vec::new();
            for at in 0..count.min(SHOWN as i32) {
                names.push(name_of(&selected.GetElement(at)?));
            }
            let _ = writeln!(
                out,
                "selection: several allowed {}, {count} selected: {}",
                selection.CurrentCanSelectMultiple()?.as_bool(),
                names.join(", ")
            );
        }
        Ok(())
    }

    /// Every row, one after the other, with its name: what reading through a
    /// folder asks for at most.
    fn walk(&self, hwnd: HWND, out: &mut String) -> Result<()> {
        let list = self.list(hwnd)?;
        let started = Instant::now();
        let mut met = 0usize;
        let mut last = String::new();
        // SAFETY: elements we hold.
        let mut next = unsafe { self.walker.GetFirstChildElement(&list) }.ok();
        while let Some(element) = next {
            met += 1;
            last = name_of(&element);
            if started.elapsed() > LONGEST_WALK {
                let _ = writeln!(out, "walk: given up");
                break;
            }
            // SAFETY: as above.
            next = unsafe { self.walker.GetNextSiblingElement(&element) }.ok();
        }
        let _ = writeln!(
            out,
            "walk: {met} children, last “{last}”, {:.1} s",
            started.elapsed().as_secs_f64()
        );
        self.selection(&list, out)
    }
}

/// What was announced, in order.
type Heard = Arc<Mutex<Vec<String>>>;

#[implement(IUIAutomationEventHandler)]
struct Listener {
    heard: Heard,
}

impl IUIAutomationEventHandler_Impl for Listener_Impl {
    fn HandleAutomationEvent(
        &self,
        sender: Ref<IUIAutomationElement>,
        event: UIA_EVENT_ID,
    ) -> Result<()> {
        let name = sender.as_ref().map_or_else(String::new, name_of);
        let what = match event {
            id if id == UIA_SelectionItem_ElementSelectedEventId => "selected",
            id if id == UIA_Selection_InvalidatedEventId => "selection changed",
            _ => "another event",
        };
        if let Ok(mut heard) = self.heard.lock() {
            heard.push(format!("{what} “{name}”"));
        }
        Ok(())
    }
}

impl Client {
    /// Presses Down in the list and says what was announced **by the list**:
    /// the events asked for are those under it, never the whole system's (so
    /// not the focus's, which Narrator also follows: that is checked by hand).
    fn listen(&self, hwnd: HWND, out: &mut String) -> Result<()> {
        let list = self.list(hwnd)?;
        let heard = Heard::default();
        let handler: IUIAutomationEventHandler = Listener {
            heard: heard.clone(),
        }
        .into();
        for event in [
            UIA_SelectionItem_ElementSelectedEventId,
            UIA_Selection_InvalidatedEventId,
        ] {
            // SAFETY: an element and a handler that live until removed below.
            unsafe {
                self.automation.AddAutomationEventHandler(
                    event,
                    &list,
                    TreeScope_Subtree,
                    None,
                    &handler,
                )?;
            }
        }
        std::thread::sleep(Duration::from_millis(500));
        // SAFETY: a key message to the list's window, with no pointer.
        unsafe {
            PostMessageW(
                Some(hwnd),
                WM_KEYDOWN,
                WPARAM(usize::from(VK_DOWN.0)),
                LPARAM(0),
            )?;
        }
        std::thread::sleep(Duration::from_millis(1500));
        // SAFETY: the handlers added above.
        unsafe { self.automation.RemoveAllEventHandlers()? };
        let heard = heard.lock().map(|h| h.join(", ")).unwrap_or_default();
        let _ = writeln!(out, "after Down, announced: [{heard}]");
        self.selection(&list, out)
    }

    /// Does `task` on the list in `hwnd`, and says what came of it.
    fn perform(&self, hwnd: HWND, task: Task) -> String {
        let mut out = String::new();
        let result = match task {
            Task::Read => self
                .read(hwnd, &mut out)
                .and_then(|()| self.listen(hwnd, &mut out)),
            Task::Walk => self.walk(hwnd, &mut out),
        };
        if let Err(error) = result {
            let _ = writeln!(out, "failed: {error}");
        }
        out
    }
}

/// What to do with the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Task {
    Read,
    Walk,
}

impl Task {
    pub fn of_name(name: &str) -> Option<Self> {
        [Self::Read, Self::Walk]
            .into_iter()
            .find(|task| task.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Walk => "walk",
        }
    }
}

/// For a check: the client on a thread of the list's own process, with COM
/// initialised. **Not the list's thread**, which must be free to answer.
#[cfg(test)]
pub fn run(hwnd: HWND, task: Task) -> String {
    Client::new().map_or_else(
        |error| format!("failed: {error}"),
        |client| client.perform(hwnd, task),
    )
}

/// How long the client stays attached once it has said everything, so that
/// the list can be measured with it still there.
const STAY: Duration = Duration::from_secs(3);

/// The client **as a process of its own**, so that what it costs is not
/// counted with the list: does `task`, writes what came of it into `report`
/// (whole, at once), stays a moment, and ends.
pub fn run_process(hwnd: isize, task: Task, report: &Path) -> std::io::Result<()> {
    // SAFETY: once, on this thread, before any COM object.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let client = match Client::new() {
        Ok(client) => client,
        Err(error) => return std::fs::write(report, format!("failed: {error}\n")),
    };
    let said = client.perform(HWND(hwnd as _), task);
    let partial = report.with_extension("part");
    std::fs::write(&partial, said)?;
    std::fs::rename(&partial, report)?;
    // The client is still attached while the list is measured.
    std::thread::sleep(STAY);
    Ok(())
}
