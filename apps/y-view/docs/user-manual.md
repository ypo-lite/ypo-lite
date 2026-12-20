# Y-View — user manual

Y-View is a light image viewer. This manual is about using it; the
[configuration reference](configuration.md) lists every setting.

- [Opening pictures](#opening-pictures)
- [The window](#the-window)
- [Looking at a picture](#looking-at-a-picture)
- [Moving through the folder](#moving-through-the-folder)
- [The grid](#the-grid)
- [Tabs and windows](#tabs-and-windows)
- [Doing something with a file](#doing-something-with-a-file)
- [Memory](#memory)
- [Settings](#settings)
- [Keys](#keys)
- [Mouse](#mouse)
- [Not there yet](#not-there-yet)
- [Troubleshooting](#troubleshooting)

---

## Opening pictures

- In Explorer, **Open with ▸ Y-View**. To make it the viewer for a type, choose
  *Choose another app*, pick Y-View and **Always**, or use Windows' Settings ▸
  Apps ▸ Default apps.
- **Drag and drop** files or a folder on the window. The first is shown, the
  others get a tab each.
- From a command line: `y-view.exe picture.jpg`, or a folder.
- Started on its own, Y-View shows the **start page**: your places, beside the
  sidebar. `Ctrl+O` comes back to it. There is no Open dialog.

A file that is opened is shown with the rest of its folder around it.

## The window

From top to bottom: the title bar with the tabs, the picture, the thumbnail
strip if you ask for it, and the status bar. **Right-click** for the menu: every
action is there, with its key.

The status bar gives the name, the size in pixels, the size of the file and the
position in the folder. The button at its right is the **zoom** over a picture
and **View** over the grid. `Ctrl+B` hides the bar.

## Looking at a picture

A picture opens fitted to the window, and is never enlarged by itself. A photo
is shown the way the camera was held.

| To | Do |
| --- | --- |
| Zoom at the pointer | turn the wheel |
| Zoom at the centre | `+` and `-` |
| Fit the window, even a small picture | `0` |
| Actual size (100 %) | `1` |
| Fit the width / fill the window | `2` / `3` |
| Move a zoomed picture | drag it, or the arrows |
| Turn right / left | `R` / `L` |
| Flip horizontally / vertically | `H` / `V` |
| Full screen | `F11` or double-click |

The **zoom button** of the status bar (`Alt+V`) opens a slider, the sizes *Fit*,
*Width*, *Fill* and *100 %*, and **Keep for the next picture**.

A turn or a flip is of the view: the file is not changed, and the next picture
starts straight.

**Smooth when enlarged** (menu **Zoom**) smooths an enlarged picture instead of
showing square pixels. A transparent picture is shown on a checkerboard, or on
the plain background if you prefer.

## Moving through the folder

| To | Do |
| --- | --- |
| Next picture | `Space`, `→`, `Page Down`, or `Ctrl` + wheel down |
| Previous picture | `Backspace`, `←`, `Page Up`, or `Ctrl` + wheel up |
| First / last | `Home` / `End` |

On a zoomed picture the arrows move it first.

Names are sorted as people read them (2 before 10). Menu **View ▸ Sort by**,
over the grid, sorts by name, date, size or type, either way. Files added,
removed or changed by another program are followed.

**Thumbnails** (`T`): a strip of the folder's pictures, at the bottom, the left
or the right (menu **View ▸ Thumbnail strip**). Click one to show it,
middle-click to open it in a tab behind, turn the wheel to scroll.

## The grid

`Tab` goes between the picture and a grid of thumbnails of its folder.

- **Toolbar:** show or hide the sidebar, back, forward, up, the folder's path,
  and the filter.
- **Sidebar** (`S`): your places, or the folder tree.
- **Choosing:** click or the arrows; typing the start of a name jumps to it.
- **Opening:** double-click or `Enter` shows the picture; middle-click or
  `Ctrl+Enter` opens it in a new tab. A folder is browsed; a file that is no
  picture opens with its own program.
- **Filter** (`Ctrl+F`): a part of a name, or a pattern with `*` and `?`.
  Previous and next then go through the matching pictures only. Changing folder
  drops it.
- **View button** (`Alt+V`): pictures only, pictures and folders, or all files;
  sort order; hidden files (`Ctrl+H`); names under the pictures.
- **Type a path:** `Ctrl+L`, `Alt+D`, `F4`, or a click to the right of the path.
  `Tab` completes, the arrows choose, `Enter` goes, `Esc` leaves.

`Alt+←`, `Alt+→` and `Alt+↑`, or the mouse's side buttons for back and forward,
move through the folders.

## Tabs and windows

| To | Do |
| --- | --- |
| New tab | `Ctrl+T`, or **+** |
| Close the tab | `Ctrl+W`, or middle-click on it |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` |

A tab's menu duplicates it, **pins** it (first, narrow, not closed until
unpinned), moves it to a new window or closes the others. Tabs can also be
dragged: to reorder them, onto another Y-View window, or out to a window of
their own.

Two settings, in the menu **Tabs**:

- **One browser tab:** one tab is the grid and the others each show a picture.
  `Tab` goes to the browser and back to the picture tab last shown. Off (the
  default), any tab shows the grid of its folder.
- **Explorer files open in a tab:** a picture opened from Explorer joins the
  window already open. Off (the default), it gets its own window.

`Esc` steps back: it leaves the grid, then the full screen, then closes the tab,
and the window with the last one.

## Doing something with a file

On the picture shown, or the one chosen on the grid:

| To | Key |
| --- | --- |
| Delete to the recycle bin (asks first) | `Del` |
| Delete permanently (always asks) | `Shift+Del` |
| Rename | `F2` |
| Copy the file, to paste in a folder | `Ctrl+C` |
| Copy the picture, at full size, as turned on screen | `Ctrl+Shift+C` |
| Copy the path | `Ctrl+Alt+C` |
| Open with another program | `Ctrl+Shift+O` |
| Show in Explorer | `Ctrl+E` |
| Show in Y-Plore | `Ctrl+Shift+E` |
| Properties | `Alt+Enter` |

The grid chooses one file at a time. **Show in Y-Plore** is offered when
`y-plore.exe` is beside Y-View or on the `PATH`.

## Memory

Y-View starts with the lightest choices. Menu **Settings ▸ Memory** trades
memory for comfort:

| Choice | Lightest | What the others give |
| --- | --- | --- |
| Read ahead | Nothing | the next picture, or the next and previous, are there at once; each is held in memory |
| Bits a pixel | 24 | 32 spares a conversion, for a third more memory |
| Dragging a zoomed picture | Blank edges | a soft or full copy of the picture is kept and shown where the reading lags |

One case costs more whatever you choose: a **progressive JPEG** cannot be read
in part, so zooming into one holds all of it, and it is given back when you zoom
out or move on.

## Settings

Choices made in the menus are remembered. The rest is under **Settings ▸ All
settings…**, which opens the [settings app](../../y-view-config/docs/user-manual.md),
or `y-view.xml` itself if the app is not there. See the
[configuration reference](configuration.md). A saved change applies to every
open window.

The file is `y-view.xml` next to `y-view.exe` if there is one (a portable
copy), else in `%APPDATA%\Ypo-Lite\`.

## Keys

The tables above give them; the menu shows the ones in use. They can all be
changed ([`<keys>`](configuration.md#keys)). On the grid, a letter or a digit
typed without `Ctrl` or `Alt` jumps to a name instead of running its command.

## Mouse

| Where | Action | Does |
| --- | --- | --- |
| Picture | wheel | zoom |
| | `Ctrl` + wheel | next or previous picture |
| | `Shift` + wheel | turn |
| | drag | move a zoomed picture |
| | double-click | full screen |
| Grid | double-click | show the picture |
| | middle-click | show it in a new tab |

The wheel and the grid's clicks are [settings](configuration.md#mouse).

## Not there yet

- Animated GIF, WebP and PNG show their first picture only.
- Multi-page TIFF and the other sizes of an icon file cannot be paged through.
- Embedded colour profiles are not converted.
- No EXIF panel, slideshow, printing, or setting as wallpaper.
- No editing: crop, resize, convert, or saving a rotation.
- One file at a time: no multiple selection, batch rename, or copy and move to a
  folder.
- No pasting a picture from the clipboard.

## Troubleshooting

- **"Cannot show this file. It may need … from the Microsoft Store."** Windows
  has no codec for this format. Install the extension named.
- **A warning about `y-view.xml`:** the line is given. A wrong value costs that
  setting only; a file that is not well formed is not read at all, and Y-View
  runs with its defaults.
- **Settings are not the ones you saved:** a `y-view.xml` beside `y-view.exe` is
  used instead of the one in `%APPDATA%`.
- **The settings app does not start:** it needs the Windows App Runtime 2.6.4 or
  later, and offers to open its download page.
