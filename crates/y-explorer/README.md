# y-explorer

The file browser of [Y-Plore](../../apps/y-plore/README.md), as a library: the
file list, the sidebar, the breadcrumb and what they stand on.
[Y-View](../../apps/y-view/README.md) takes its sidebar, start page, path box
and popups from it.

## Scope

**In:**

* reading and watching a folder, and file operations (delete, rename, copy,
  move, the clipboard);
* the file list: its layouts, painting, mouse, keyboard, renaming and
  accessibility;
* the sidebar (places, drives, WSL, folder tree) and the start page;
* the breadcrumb, the "type a path" box and its completion;
* a tab's path and history;
* how a folder looks, the icons, and how git's states are shown.

**Out:**

* the application: its window, its commands, its settings file;
* git itself: that is [`y-git`](../y-git/README.md);
* what several applications share that is not about files: tray, menus, frame,
  configuration ([`core`](../core/README.md)).

## Where it sits

| Crate | Depends on | Used by |
| --- | --- | --- |
| `y-explorer` | `y-core`, `y-git`, `windows` | `y-plore`, `y-view` |

## Modules

| Module | Holds |
| --- | --- |
| `list` | the file list: a folder's reader and watcher, file operations, the controller, the control's window, cut and copy marks, the rename box |
| `sidebar` | the pane left of the list: places, or the folder tree |
| `startpage` | the page of places shown for no folder |
| `tab` | a tab, path helpers, the go-to box and its completion, history: no window, no disk |
| `look` | how a folder looks, and the catalogue of looks |
| `vcs` | git's states on screen: styles, marks, badges, the git column, the trust dialog |
| `icons` | the shell's icons, a file's own, image lists and their cache |
| `pathbar`, `pathbox`, `suggest`, `pathfit` | the breadcrumb and the "type a path" box with its suggestions |
| `viewpop`, `filterbox` | the View button's popup; a toolbar's filter box |
| `controls::edit` | the edit box of our own look that the filter box, the go-to box and a rename box are |
| `controls` | text as shown, dark mode of Win32 controls, the painter and popup menu of `core` |
| `win_msgs`, `process_window` | private window messages; the window that receives what a thread read for the process |
| `process_memory`, `threads` | memory figures, worker threads |

## Rules

1. **The UI never waits**: folders, drives and paths are read on threads that
   post their result back.
2. **One of each per process**: looks, icons and marks belong to the UI thread,
   which all of an application's windows run on.
3. Private window messages are all numbered in `win_msgs`, the application's
   included, so that two never collide.

## Tests

```sh
cargo test -p y-explorer
```

How each part works is written with Y-Plore:
[`apps/y-plore/docs/design/`](../../apps/y-plore/docs/design/).
