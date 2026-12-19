# Y-Pop menus: what is left

The native popup is built ([`../design/menu.md`](../design/menu.md)); these
parts of the original plan are not.

- **Asynchronous icons with live refresh.** The menu opens with placeholder
  icons and fills them in as they arrive; today icons load synchronously on
  the window's thread and an icon on a slow share can hold the menu up. Plan: a
  small worker-thread pool (not a thread per icon; no `TerminateThread`),
  `mpsc`, reference-counted by path, posting a private `WM_APP` message to the
  owner window naming the node whose icon is ready (the pattern of Y-Snap's
  `WM_MIN_HOVER`). The workers call the plain functions of `y_core::icon`
  (`load`, `link`, `locate`, and `guard::is_remote` to skip a share) from a
  thread with COM, not `IconCache`, which stays the synchronous map over them
  (see `crates/core/docs/design/icons.md`). Native refresh technique (from
  PortAL's `menu.cpp::RefreshTrayMenuItem`): a no-op
  `GetMenuItemInfo`/`SetMenuItemInfoW` re-commit on one item makes Windows
  re-issue `WM_MEASUREITEM`/`WM_DRAWITEM` for that item only, with no flicker,
  and it works while `TrackPopupMenu`'s nested loop dispatches the posted
  message. Needs a node id → `(HMENU, position)` table (`set_item_icon_by_position`
  is half of it). The search window can share the pool.
- **Prefix sharing for the interned strings** (layer 2 of the memory plan):
  same directory, different file name. Only if profiling a large real config
  shows exact-string interning (built) is not enough; use a crate (`radix_trie`
  or a `qp-trie`) rather than hand-rolling PortAL's `pathSlice` vector, whose
  own `remove`/`search` were never finished. The interner only matters for the
  resident tree, not launch-time allocations.
- **Watching `y-pop.xml`** for edits made by hand (reload on save from
  `y-pop-config` exists).
- **Tooltip details**: wrapping, a configurable delay, tooltips on browsed
  files.
- **A themed `add_check_item`** (unused by any caller, so left native-only).
- **A `MenuLayout` and the `Presenter` seam**, and the other presenters:
  [`boards.md`](boards.md).
