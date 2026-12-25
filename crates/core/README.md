# Y-Core

What every Ypo-Lite application would otherwise write again. The `unsafe` and
the Win32 plumbing live here; the applications stay plain Rust with a `match` on messages.

```rust
use y_core::prelude::*;

const APP: AppInfo = AppInfo::new("Y-Snap", "YpoLite.YSnap").single_instance();

fn main() -> ! {
    y_core::app::start(&APP, || YSnap::new().into_handler(&APP))
}
```

`app::start` owns the boring half: the single-instance mutex, the hidden
message window, the start-up error box, the working-set trim, the message
loop. Everything else is picked à la carte.

## Modules

Each module documents its own details at the top of its file in `src/`.

### Application

| Module | What it does |
| --- | --- |
| `app` | Starts an application: single instance, message window, message loop and error box. |
| `prelude` | The imports that almost every `main.rs` needs. |
| `window` | Windows and child controls, the message loop, timers, cursors and focus. |
| `single_instance` | Keeps one process per user, and lets a second launch talk to the first. |
| `ids` | The message and command ids `core` reserves, and those left to applications. |
| `startup` | Runs the application at logon. |
| `resources` | The icons and version that `build.rs` embeds. |
| `memory` | Trims the working set. |
| `log` | A small file logger, for programs that have no console. |

### Keyboard and mouse

| Module | What it does |
| --- | --- |
| `hotkey` | System-wide hotkeys, with a low-level hook for the combinations Windows keeps. |
| `keys` | A window's own shortcuts, and how settings files write them. |
| `hook` | Installs low-level mouse and keyboard hooks. |
| `keyboard` | Stops a lone Win or Alt tap from opening a menu, and repairs missed key states. |
| `modifier_guard` | The same protection after an Alt or Win mouse gesture. |

### Windows and screens

| Module | What it does |
| --- | --- |
| `target` | Chooses the window an action applies to: focused, or under the pointer. |
| `process` | Tells which process owns a window, and whether we are allowed to control it. |
| `open_windows` | Lists the programs that have a window open, as the taskbar does. |
| `monitor` | Monitor positions, work areas and DPI scaling. |
| `virtual_desktop` | Switches virtual desktops, and moves or pins windows. |

### Interface

| Module | What it does |
| --- | --- |
| `tray` | The notification area icon and its notifications. |
| `popmenu` | Our own popup menu, with icon buttons and a light or dark look. See [popup menus](docs/popup-menus.md). |
| `menu` | Windows popup menus, plain or skinned. See [popup menus](docs/popup-menus.md). |
| `frame` | A title bar we draw ourselves, with tabs. |
| `paint` | Draws the parts of a window: rounded shapes, text and icons. |
| `overlay` | Transparent, click-through windows drawn from a pixel buffer. |
| `scrollbar` | The calculations behind a scroll bar we draw ourselves. |
| `gdi` | GDI objects that free themselves. |
| `font` | Fonts, text measurement and the list of monospaced fonts. |
| `color` | The colour type for overlays and menus. |
| `theme` | Tells whether Windows is in dark mode. |
| `icon` | The icon of a file, a file type, a folder or an application. |
| `png` | A small PNG reader and writer. |
| `symbols` | The symbols and colours a user can pick by name. |

### Files and system

| Module | What it does |
| --- | --- |
| `shell` | Opens files, folders and programs. |
| `dialog` | The Open and Save As dialogs, and confirmation questions. |
| `clipboard` | Reads and writes text, file lists and pictures; a picture is read in rows, keeping as little of it as Windows allows. |
| `file` | Replaces a file without ever leaving half of it: written beside, then renamed over. |
| `time` | The local time of day. |
| `scratch` | Temporary files that never stay behind, and the removal of what a crash left. |
| `known_folders` | The paths of Documents, Windows and other known folders. |
| `file_info` | Where a shortcut points, and a program's description. |
| `apps_folder` | The installed Store applications. |
| `recent` | Recently opened files and launched programs. |
| `registry` | Opens keys under `HKEY_CURRENT_USER`. |
| `com` | Prepares COM on a thread. |

### Text and settings

| Module | What it does |
| --- | --- |
| `text` | Converts text for Windows, joins paths and expands `%variables%`. |
| `config` | Reads and writes `.ini` settings; says where an application keeps its settings and state files. |
| `xml` | Reads and writes XML settings, keeping the comments. |
| `matcher` | Fuzzy search: matches a typed word against a text. |

## Examples

Small applications to start from, in `examples/`. Run one with
`cargo run -p y-core --example tray_app`.

| Example | Shows |
| --- | --- |
| [`tray_app`](examples/tray_app.rs) | an icon near the clock, its menu and a notification |
| [`popup_menu`](examples/popup_menu.rs) | a window with a right-click menu and icon buttons |
| [`tabbed_window`](examples/tabbed_window.rs) | a window with our title bar and tabs |
| [`overlay`](examples/overlay.rs) | a translucent message on screen for three seconds |

## Documentation

| Page | About |
| --- | --- |
| [Which module do I use?](docs/which-one.md) | the modules that look alike |
| [Popup menus](docs/popup-menus.md) | `popmenu` and `menu`: which to use, and how |
| [Icons](docs/icons.md) | the icon of a file, a type, a folder or an application, and what it costs |
| [Notifications](docs/notifications.md) | notifications from the tray icon, and their clicks |

Design notes and history, not usage pages:
[icons](docs/design/icons.md), [notifications](docs/design/notifications.md).
What is left to do is in [docs/todo/](docs/todo/later.md).

The Win32 rationale behind each of these — why a hidden top-level window and
not `HWND_MESSAGE`, why notification icon version 4, why the tray menu needs
`SetForegroundWindow`, what the keyboard hook has to get right, why trimming
the working set is cosmetic — is in [`docs/design/skeleton.md`](docs/design/skeleton.md) and in
the module docs, which are worth reading before changing anything.

## Overlays

`y-snap`, `y-pop` and `y-coustic` have no window to speak of: they show a
guide, a launcher or a volume bar and get out of the way. That is `overlay`:
a borderless, topmost, non-activating `WS_EX_LAYERED` window, pushed to the
screen with `UpdateLayeredWindow` from a buffer the application draws into.
Real per-pixel alpha, no `WM_PAINT`, no flicker — at the price of drawing
every pixel, which `Canvas` (fills, rounded corners, GDI text) makes bearable.

Draw in this order: fill the panel, draw the text, round the corners. GDI
writes zero alpha wherever it touches, so `Canvas::draw_text` repairs the
alpha of its rectangle afterwards — which only works if that rectangle was
opaque to begin with, and only if the corners are cut after the text.

## Features

* `color-text` — colour emoji in overlays, through DirectWrite.
(The `build.rs` helper is its own crate, `crates/y-build`.)

## Resources

A new application starts from [`docs/app-template/`](docs/app-template), which
has an icon, a manifest, version information and the `build.rs` that embeds
them with `y_build::embed_resources`.
Until then `resources::app_icon_or_stock` falls back to the generic system
icon: an icon is cosmetic, and failing to start over one would be absurd.
