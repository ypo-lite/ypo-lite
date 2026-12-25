# y-core: instructions for coding agents

**Look here before writing Win32 code in an application.** If `core` already
does it, use it. If it does not and a second application could use it, it
belongs in `core`.

The details of each module are at the top of its file in `crates/core/src/`.
When you add a module or give one a new job, update this table and the module
list in `crates/core/README.md`.

When two modules look alike, see [which-one.md](which-one.md).

## I need to…

### Start and run an application

| I need to… | Use |
| --- | --- |
| start: one instance, message window, message loop, error box | `app` |
| import what `main.rs` almost always needs | `prelude` |
| make a window or a child control, use timers, the cursor or the focus, run something after the current message | `window` |
| run one process per user, and talk to the running one | `single_instance` |
| pick message and command ids that do not clash with `core` | `ids` |
| run at logon | `startup` |
| use the icon and version embedded by `build.rs` | `resources` |
| trim the working set | `memory` |
| log to a file | `log` |

### Keyboard and mouse

| I need to… | Use |
| --- | --- |
| react to a system-wide hotkey | `hotkey` |
| handle a window's own shortcuts, and read them from a settings file | `keys` |
| install a low-level mouse or keyboard hook | `hook` |
| stop a lone Win or Alt tap from opening a menu, repair missed key state | `keyboard` |
| do the same for an Alt or Win mouse gesture | `modifier_guard` |

### Windows and screens

| I need to… | Use |
| --- | --- |
| find the window an action applies to (focused, or under the pointer) | `target` |
| know the process behind a window, and whether we may drive it | `process` |
| list the programs with a window open | `open_windows` |
| place something on a monitor, scale for its DPI | `monitor` |
| use virtual desktops | `virtual_desktop` |

### Show something

| I need to… | Use |
| --- | --- |
| put an icon in the notification area, show a notification | `tray` |
| show our popup menu (icon buttons, light and dark) | `popmenu` — [which menu?](popup-menus.md) |
| show a Windows popup menu, plain or skinned | `menu` — [which menu?](popup-menus.md) |
| draw our own title bar with tabs | `frame` |
| draw a part of a window (back buffer, rounded fills, text) | `paint` |
| draw an overlay: click-through, with transparency | `overlay` |
| draw my own scroll bar | `scrollbar` |
| create GDI objects that free themselves | `gdi` |
| create a font, measure text, list monospaced fonts | `font` |
| handle a colour | `color` (`paint` has its own `Rgba`) |
| know whether Windows is dark | `theme` |
| get the icon of a file, type, folder or app | `icon` |
| write or read a PNG | `png` |
| offer the symbols and colours a user picks by name | `symbols` |

### Files, the shell and Windows

| I need to… | Use |
| --- | --- |
| open a file, folder or program; start a program with arguments | `shell` |
| ask for a file (Open, Save As), ask a question | `dialog` |
| read or set the clipboard (text, file list, picture; `read_picture` for a low-memory read) | `clipboard` |
| find a known folder (Documents, Windows…) | `known_folders` |
| save a file so that a failure leaves the old one; name a file beside another | `file` (`replace`, `beside`) |
| keep a temporary file that never stays behind, and sweep what a crash left | `scratch` |
| find where an app keeps its own state files | `config::state_folder` |
| the local date and time | `time::local_now` |
| undo the alpha multiplication of a colour channel | `color::unpremultiply` |
| read where a `.lnk` points, or a program's description | `file_info` |
| list the Store apps | `apps_folder` |
| list recent files and launched programs | `recent` |
| open a registry key under `HKEY_CURRENT_USER` | `registry` |
| prepare COM on a thread | `com` |

### Text and settings

| I need to… | Use |
| --- | --- |
| pass text to Win32, join a path, expand `%variables%` | `text` |
| read or write `.ini` settings | `config` |
| read or write XML settings, keeping comments | `xml` |
| change one value in an XML file, the rest untouched | `xml::edit` |
| find a settings file (portable, else `%APPDATA%`) | `config::file_path` |
| replace a file without ever leaving half of it | `file::replace` |
| find the settings app beside the program | `shell::beside_us` |
| show a popup menu and get the id chosen | `popmenu::choose` |
| change the `<key>` entries of a settings file (its screen: `ypo_ui::keys_screen`) | `keys::KeyList` |
| the tooltip of a frame's tabs | `frame::tip::TabTip::relay_tabs`, `on_notify` |
| place a window for a tab dragged out | `frame::carry::dropped_at`, `move_window` |
| ask a running application to reload its settings | `single_instance::request_reload` |
| match a typed word, fuzzily | `matcher` |
