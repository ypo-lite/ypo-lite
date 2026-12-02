# y-plore — phase 2: tabs

Design of the tab behaviour (Firefox/Opera/Chrome model, the drag rules tried
in spike S2): [`docs/design/file-explorer.md`](../../../docs/design/file-explorer.md),
section "Tab behaviour". What spike S2 found worth keeping is in
`samples/s2-tabs/` and `docs/spikes.md`.

## Decisions (user, 2026-11-25)

* **Ctrl+T** opens the **same folder** as the current tab by default, and this
  is configurable: `<tabs new-tab="same-folder|home|<path>"/>`.
* The **close button is on every tab** by default, also configurable:
  `<tabs close-button="all|active"/>` (`active`: the active tab and the one
  under the pointer).
* Closing the **last tab closes the window**.
* From spike S2 the user wants: the **highlight of identical tabs (same
  folder) when hovering one**, the **reordering rules**, the **drop-out** of a
  tab into a new window and the **merge** into another window.

## Rules

* A tab is a `Tab` (location, history, sort) plus a `ViewMemory` (selection
  by name, top row). `model/tabs.rs` (`TabSet`) is pure and tested: open
  after the active one, close (right neighbour, else left), reopen closed,
  step, Ctrl+1…9. (Changed 2026-12-02, user: a new tab, `Ctrl+T` or `+`,
  goes last, `open_last`; a folder opened in a new tab still goes after
  its tab.)
* **A background tab costs no listing**: the list is one control showing the
  active tab; switching reads the folder again and puts back the selection and
  the scroll position.
* The strip's layout and hit-testing are pure (`ui/frame/layout.rs`).

## Slices

1. **Several tabs in one window** — built; live check pending. The strip shows
   the tabs (icon, title, close button), `+`; click a tab to switch, click its
   close button or middle-click it to close; Ctrl+T, Ctrl+W,
   Ctrl+Shift+T (reopen), Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+PgDn / Ctrl+PgUp,
   Ctrl+1…8 and Ctrl+9 (the last). Hovering a tab highlights the others
   showing the same folder. Tabs share the room down to 48 DIP; with more
   than fit, the last ones are not drawn (they stay reachable by keys) until
   slice 2.
2. **A long strip** — built; live check pending. Tabs share the room between
   96 and 220 DIP; beyond that the row scrolls (mouse wheel over the strip; the
   active tab is brought into view; `+` stays at the right end). The **search
   button** from spike S2 sits left of minimize and lists every tab in a menu
   (title and path, the active one ticked) to pick one: the slot for the search
   menu or overlay to come (quick jump). After closing a tab by mouse the tabs
   keep their width until the pointer leaves the strip, so the next close
   button is under it. A tab's tooltip is its full path; two tabs with the
   same folder name show the parent too (`src · y-snap`, `src · y-pop`).
   Not done: scroll arrows at the ends of the row (the list button and the
   wheel cover it).
3. **Opening from the list, and the tab menu** — built; live check pending.
   *Middle-click* on a folder opens it in a background tab; *Ctrl+Enter*
   opens the selected folders each in a background tab, *Ctrl+Shift+Enter* in
   front; "Open in new tab" in a folder's context menu. (Ctrl+click is not
   used: in a list it is how the selection is extended, which copy and
   delete depend on; the design note said Ctrl+click, this replaces it.)
   *Right-click on a tab*: Close, Close other tabs, Close tabs to the right,
   Duplicate (history and selection too), Reopen closed tab; entries that
   would do nothing are greyed.
4. **Pinned tabs** — built; live check pending. "Pin tab" / "Unpin tab" in the
   tab menu. A pinned tab is small (icon only; its name and path in the
   tooltip), has no close button, and moves to the end of the pinned group,
   which is always at the left. It is not closed by Ctrl+W, middle-click, the
   menu ("Close tab" is greyed), "Close other tabs" or "Close tabs to the
   right"; unpin it to close it. A new tab never opens among the pinned ones;
   a duplicate of a pinned tab is not pinned. Pins are not kept between runs
   yet: that comes with session restore (phase 4), where pinned tabs are always
   restored.
5. **Reordering by dragging inside the strip** — built as in spike S2; live
   check pending. Press on a tab (it activates at once), move past 4 px and it
   follows the pointer, drawn on top, kept inside its group; it swaps places
   with a neighbour when its middle passes the neighbour's middle, the others
   slide aside (15 ms steps, 55 % decay); on release it slides from the pointer
   into its slot. Pinned and normal tabs never mix. *Ctrl* held when dropping
   leaves a copy of the tab where it was grabbed (Firefox); *Esc* (or someone
   else taking the mouse) ends the drag with the tab where it is, as in the
   spike. The pointer leaving the strip does nothing yet: the floating copy,
   drop-out into a new window and merge are slice 6.
6. **Several windows** — built as in spike S2; live check pending. **Ctrl+N**
   opens a window beside this one, on the folder a new tab would show
   (`<tabs new-tab>`). The process ends with its last window. A tab dragged
   more than 20 DIP out of the strip leaves it: it stays dimmed in its slot
   and a floating copy follows the pointer; back over the strip, it is a
   reorder again. **Released over another y-plore window's strip** (the first
   window under the pointer decides; that strip shows a bar where the tab
   will land, among the pinned tabs for a pinned one), the tab moves there
   with its history, sort, selection and scroll position, and that window
   comes to the front; the window it left closes if it was its only tab.
   **Released anywhere else**, the tab opens in a new window there (the
   restored size of this one); the only tab of a window moves its window
   there instead. **Ctrl** held on release copies instead of moving; **Esc**
   cancels. The tab menu has **Move to new window** (greyed for the only
   tab). One way for every target: the tab travels as `WM_COPYDATA`, text
   lines (`model::tabs::encode`), whether the other window is ours or another
   y-plore process's; a window of our own thread gets it as a direct call.
   Not done: a second instance handing its tabs to the first (that is
   single-instance, with session restore in phase 4).
7. **Files dragged onto the strip** — built; live check pending. The strip
   (the window outside the list) has a drop target of its own
   (`dragdrop::RoutedTarget`), which asks the window what lies under the
   pointer. **Over a tab**: the tab shows hovered, and the drop copies or
   moves into its folder by the list's rules (move on the same volume, copy
   across, Ctrl copies, Shift moves); held **500 ms** over a tab that is not
   the active one, it switches to it, so the drop can go into a subfolder in
   its list. **Over the empty strip or `+`**: the marker shows where tabs
   will open (link cursor); on the drop each folder opens in a tab there, and
   files open their folder in a tab with them selected and scrolled into
   view (one tab per folder), the first tab shown. A worker tells folders
   from files, so the UI thread does not touch the disk; what no longer
   exists is left out. Over the bar, the status line or the caption buttons
   nothing is accepted.
