# y-pop-config: editing comments

Comments already load, save and show read-only (attached comments stay with their
item, file notes are one box on General). Making them editable (spec §2.8) is not built.

| # | Item | Notes |
|---|---|---|
| 1 | Show/hide switch | In the tree toolbar with the count (and on Variables). When off, comment rows are not built and the item each belongs to gets a marker button with a count that turns them back on; if the selection was a comment, move it to its item. A "Show comments" toggle already sits in the status bar on Variables and tray menus; whether Variables should keep one (General has none) is open. |
| 2 | Comment inspector | Multi-line `TextBox` (`accepts_return`, mounted empty and filled a render later) with the `--` warning, a "Keep with <item>" attach/detach switch, and the XML preview. Free comments get the move bar (up, down, into) but no "move to": they belong to a place, not a menu. **Decide first:** comments have no ids in the model, so the outline shows them and cannot select them; give `Comment` an id, or address them by `(owner, index)`. |
| 3 | Add comments | "Comment" in More (free, at the insertion point) and "Add comment above" on every item (attached). |
| 4 | Comment out / Restore | "Comment out" serializes the item (and everything inside it) with the writer into a disabled-item comment. "Restore as item" re-parses the comment's text with the real reader and puts the result back, refusing with the reader's warning if it no longer parses. The disabled row shows its item's name, not raw XML. (Rejected elements already become disabled-item comments on load.) |
| 5 | Skin and inner comments | Comments inside `<skin>` as notes on the Skin screen; comments inside an item's own element (among its `<hotkey>`s) as a "Notes" field in its inspector. |
