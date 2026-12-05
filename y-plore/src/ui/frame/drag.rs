//! A tab held by the left button: reordered in the strip (its neighbours
//! slide, [`ANIM_TIMER`]), dragged out to another window's strip or to a
//! window of its own (`carry`), and a tab of another window held over ours.

use crate::ui::timers::ANIM_TIMER;

use super::*;

/// A tab held by the left button.
pub(super) struct Drag {
    /// Out of the strip (past a margin): the floating copy follows the
    /// pointer, and a release drops the tab elsewhere.
    pub(super) out: bool,
    pub(super) ghost: Option<Overlay>,
    /// The other y-plore window whose strip the pointer is over, while out.
    pub(super) target: Option<HWND>,
    /// Its current index (it changes as it is reordered).
    pub(super) index: usize,
    /// Its index when grabbed (where a Ctrl+drop leaves a copy).
    pub(super) origin: usize,
    /// Past the click threshold: a click on a tab is not a drag.
    pub(super) moved: bool,
    pub(super) start: (f32, f32),
    /// Where the tab was grabbed, from its left edge.
    pub(super) grab_dx: f32,
    /// The pointer's client x.
    pub(super) pointer_x: f32,
}

impl Drop for Drag {
    /// However the drag ends (a drop, Esc, the window closing), the strip it
    /// was over stops showing the marker; the floating copy goes with the
    /// overlay.
    fn drop(&mut self) {
        if let Some(target) = self.target.take() {
            carry::post_hover(target, 0, 0);
        }
    }
}

/// Whether a tab is being dragged: the message loop then takes Esc as the
/// cancelling of it (see `navbar::shortcut`).
static DRAGGING: AtomicBool = AtomicBool::new(false);

pub fn dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

const ANIM_MS: u32 = 15;

impl Frame {
    /// Starts holding tab `index`, grabbed at client `x`, `y`.
    pub(super) fn begin_drag(&mut self, hwnd: HWND, index: usize, x: i32, y: i32) {
        let grabbed = self.layout(hwnd).tabs[index].x;
        self.drag = Some(Drag {
            out: false,
            ghost: None,
            target: None,
            index,
            origin: index,
            moved: false,
            start: (x as f32, y as f32),
            grab_dx: x as f32 - grabbed,
            pointer_x: x as f32,
        });
        DRAGGING.store(true, Ordering::Relaxed);
        // The tab keeps following the pointer outside the window too.
        // SAFETY: our own window.
        let _ = unsafe { SetCapture(hwnd) };
    }

    /// The pointer moved with a tab held: once past the click threshold the
    /// tab follows it, and swaps places with a neighbour as its middle passes
    /// the neighbour's, never out of its group.
    pub(super) fn drag_move(&mut self, hwnd: HWND, x: i32, y: i32) {
        let Some(drag) = &mut self.drag else { return };
        if !drag.moved
            && ((x as f32 - drag.start.0).abs() > 4.0 || (y as f32 - drag.start.1).abs() > 4.0)
        {
            drag.moved = true;
        }
        if !drag.moved {
            return;
        }
        drag.pointer_x = x as f32;
        let (index, grab_dx) = (drag.index, drag.grab_dx);
        let layout = self.layout(hwnd);
        // Out of the strip, past a margin: the tab leaves it.
        let slack = 20.0 * self.scale();
        let (fx, fy) = (x as f32, y as f32);
        let width = client_size(hwnd).0 as f32;
        let inside =
            fy >= -slack && fy < layout.strip_h + slack && fx >= -slack && fx < width + slack;
        if !inside {
            self.drag_out(hwnd, layout.tabs[index].w);
            return;
        }
        if let Some(drag) = &mut self.drag
            && drag.out
        {
            // Back in: a reorder again, no floating copy.
            drag.out = false;
            drag.ghost = None;
            if let Some(target) = drag.target.take() {
                carry::post_hover(target, 0, 0);
            }
        }
        let pinned: Vec<bool> = self.labels.iter().map(|l| l.pinned).collect();
        let middle = x as f32 - grab_dx + layout.tabs[index].w / 2.0;
        let to = layout::reorder_target(&layout.tabs, &pinned, index, middle);
        if to != index {
            self.move_label(hwnd, index, to);
            if let Some(drag) = &mut self.drag {
                drag.index = to;
            }
            // The dragged tab is drawn at the pointer, not slid.
            if let Some(shift) = self.shifts.get_mut(to) {
                *shift = 0.0;
            }
            self.event = Some(StripEvent::Moved(index, to));
        }
        invalidate(hwnd);
    }

    /// The held tab is out of the strip: its floating copy follows the
    /// pointer, and the y-plore strip under the pointer (another window's)
    /// is told, so it shows where the tab would land.
    fn drag_out(&mut self, hwnd: HWND, tab_w: f32) {
        let scale = self.scale();
        let colors = self.palette();
        let Some(drag) = &mut self.drag else { return };
        if !drag.out {
            drag.out = true;
            if let Some(label) = self.labels.get(drag.index) {
                drag.ghost = carry::ghost(label, tab_w.max(140.0 * scale), scale, &colors);
            }
            invalidate(hwnd);
        }
        let point = cursor_position().unwrap_or_default();
        let (dx, dy) = carry::ghost_offset(drag.grab_dx, scale);
        if let Some(ghost) = &drag.ghost {
            let _ = ghost.show_at(POINT {
                x: point.x - dx,
                y: point.y - dy,
            });
        }
        let target = carry::strip_under(point).filter(|&t| t != hwnd);
        if target != drag.target {
            if let Some(old) = drag.target {
                carry::post_hover(old, 0, 0);
            }
            drag.target = target;
        }
        if let Some(target) = target {
            let pinned = self.labels.get(drag.index).is_some_and(|l| l.pinned);
            carry::post_hover(target, 1 + usize::from(pinned), point.x);
        }
    }

    /// A tab of another window is over our strip at screen `x` (`state` 1,
    /// or 2 for a pinned tab), or left it (0): the marker shows where it
    /// would land.
    pub fn set_incoming(&mut self, hwnd: HWND, state: usize, x: i32) {
        self.incoming = (state != 0).then(|| {
            let mut at = POINT { x, y: 0 };
            // SAFETY: converts for our own window.
            let _ = unsafe { ScreenToClient(hwnd, &mut at) };
            (at.x as f32, state == 2)
        });
        invalidate(hwnd);
    }

    /// Where a tab from another window dropped at screen `x` goes.
    pub fn drop_index(&self, hwnd: HWND, x: i32, pinned: bool) -> usize {
        let mut at = POINT { x, y: 0 };
        // SAFETY: converts for our own window.
        let _ = unsafe { ScreenToClient(hwnd, &mut at) };
        let flags: Vec<bool> = self.labels.iter().map(|l| l.pinned).collect();
        layout::insertion_index(&self.layout(hwnd).tabs, &flags, at.x as f32, pinned)
    }

    /// Moves a label from `from` to `to` here, the tabs in between sliding
    /// from where they were drawn.
    fn move_label(&mut self, hwnd: HWND, from: usize, to: usize) {
        let before = self.layout(hwnd);
        let label = self.labels.remove(from);
        self.labels.insert(to, label);
        if self.shifts.len() < self.labels.len() {
            self.shifts.resize(self.labels.len(), 0.0);
        }
        let after = self.layout(hwnd);
        let (low, high) = (from.min(to), from.max(to));
        for index in low..=high {
            // Where this tab was drawn before the move.
            let old = if index == to {
                from
            } else if from < to {
                index + 1
            } else {
                index - 1
            };
            self.shifts[index] += before.tabs[old].x - after.tabs[index].x;
        }
        if self.active_tab == from {
            self.active_tab = to;
        } else if from < self.active_tab && self.active_tab <= to {
            self.active_tab -= 1;
        } else if to <= self.active_tab && self.active_tab < from {
            self.active_tab += 1;
        }
        self.animate(hwnd);
    }

    fn animate(&mut self, hwnd: HWND) {
        if !self.animating {
            self.animating = true;
            // SAFETY: our own window.
            unsafe { SetTimer(Some(hwnd), ANIM_TIMER, ANIM_MS, None) };
        }
        invalidate(hwnd);
    }

    /// One step of the slide (`WM_TIMER` [`ANIM_TIMER`]): the shifts decay,
    /// and the timer ends with them.
    pub fn animation_step(&mut self, hwnd: HWND) {
        let mut moving = false;
        for shift in &mut self.shifts {
            *shift *= 0.55;
            if shift.abs() < 0.5 {
                *shift = 0.0;
            } else {
                moving = true;
            }
        }
        if !moving {
            self.animating = false;
            // SAFETY: our own window and timer.
            let _ = unsafe { KillTimer(Some(hwnd), ANIM_TIMER) };
        }
        invalidate(hwnd);
    }

    /// Ends a drag: `drop` false cancels it (Esc, the mouse taken by someone
    /// else). The tab stays where it was moved to, as in the spike; it slides
    /// from the pointer into its slot. With Ctrl held a dropped tab leaves a
    /// copy where it was grabbed (Firefox).
    pub(super) fn end_drag(&mut self, hwnd: HWND, drop: bool) {
        // Taken first: releasing the capture sends `WM_CAPTURECHANGED`, which
        // must find no drag left.
        let Some(drag) = self.drag.take() else { return };
        DRAGGING.store(false, Ordering::Relaxed);
        // SAFETY: we hold the capture (or just lost it, which is harmless).
        let _ = unsafe { ReleaseCapture() };
        // SAFETY: reads the keyboard state of this thread.
        let copy = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
        if drag.out {
            // Out of the strip: the app moves (or copies) the tab to the
            // window under the pointer, or to a new one. Dropping `drag`
            // takes the floating copy and the marker away.
            if drop {
                let at = cursor_position().unwrap_or_default();
                self.event = Some(StripEvent::DropOut {
                    index: drag.index,
                    target: drag.target,
                    at: (at.x, at.y),
                    grab_dx: drag.grab_dx as i32,
                    copy,
                });
            }
            invalidate(hwnd);
            return;
        }
        if drag.moved {
            let slot = self.layout(hwnd).tabs[drag.index].x;
            if self.shifts.len() < self.labels.len() {
                self.shifts.resize(self.labels.len(), 0.0);
            }
            self.shifts[drag.index] = drag.pointer_x - drag.grab_dx - slot;
            self.animate(hwnd);
            // SAFETY: reads the keyboard state of this thread.
            let copy = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
            if drop && copy {
                self.event = Some(StripEvent::CopyLeft(drag.index, drag.origin));
            }
        }
        invalidate(hwnd);
    }

    /// Esc while a tab is held: the drag ends where it is.
    pub fn cancel_drag(&mut self, hwnd: HWND) {
        self.end_drag(hwnd, false);
    }

    /// Someone else took the mouse (a menu, Alt+Tab): no drop.
    pub fn capture_lost(&mut self, hwnd: HWND, new_owner: isize) {
        if new_owner != hwnd.0 as isize {
            self.end_drag(hwnd, false);
        }
    }
}
