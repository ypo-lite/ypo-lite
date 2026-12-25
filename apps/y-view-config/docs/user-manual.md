# Y-View-config — user manual

Y-View-config is the settings app of Y-View. It edits `y-view.xml` for you. The
comments of that file describe every setting; this manual is about the app.

- [Opening it](#opening-it)
- [The window](#the-window)
- [General](#general)
- [Browser](#browser)
- [Picture](#picture)
- [Memory](#memory)
- [Mouse](#mouse)
- [Keys](#keys)
- [Saving, and what is kept](#saving-and-what-is-kept)
- [Troubleshooting](#troubleshooting)

---

## Opening it

Right-click in Y-View and choose **Settings ▸ All settings…**. The app is
`y-view-config.exe`, in the same folder as `y-view.exe`; it also starts on its
own. Without it next to Y-View, **All settings…** opens the XML file instead.

Only one window is ever open: starting it again brings the open one forward. The
app reopens on the screen you left it on (remembered in `y-view-config.ini`, next
to the XML, never inside it).

The file edited is the `y-view.xml` beside the programs if there is one, else the
one in `%APPDATA%\Ypo-Lite`.

## The window

- **The list on the left** has the six screens. On a narrow window it shrinks to
  icons; hover one for its name. Below the list, *Loaded from* shows the file
  being edited.
- **The bar at the bottom** says whether the file is saved.
  - After a change that loses something (a key, your zoom sizes) it offers
    **Undo**. Undo goes back one step.
  - **Reload from disk** reads the file again. With unsaved changes it asks
    *Discard unsaved changes?* first.
  - **Save**, available once something has changed, or when there is no file yet.
- **Warnings.** If the file has something Y-View would report, a banner above
  every screen lists it. Close it and it stays closed until the next Reload.

## General

- **Window**: the background around the picture (System follows Windows) and the
  status bar.
- **Opening**: whether a file opened from Explorer goes to a new window or a new
  tab, and whether every tab can browse or one tab is the browser. Both apply to
  what is opened next.
- **Next start**: whether the tabs come back, unsaved pasted pictures with them,
  and what comes back when Y-View is started with a file.
- **Files**: whether a delete to the recycle bin asks first (a permanent delete
  always asks), and whether losing a pasted picture does.
- **Settings**: **Open folder** and **Edit XML…**. After editing the file by hand,
  press **Reload from disk** before changing anything here.

## Browser

- **Sidebar**: shown or not, the places or the folder tree, and its width.
- **The grid**: what is listed (previous and next go by pictures only either
  way), hidden files, names under the pictures, and the sort key and order.
- **Opening from the grid**: whether a double-click and a middle-click on a
  picture use the same tab or a new one.

## Picture

- **Display**: what is behind a transparent picture, and square or smooth pixels
  when enlarged.
- **Zoom**: whether the zoom is kept for the next picture, and the sizes a wheel
  notch or a key goes through, in percent, separated by spaces. A list that does
  not read is said under the box, and the last valid one is kept. **Default**
  puts the shipped sizes back.
- **Thumbnails**: the strip beside the picture, and its side.

## Memory

Each choice trades memory for speed or comfort.

| Setting | Lightest | What the others cost |
| --- | --- | --- |
| Read ahead | Nothing | each picture read ahead is held in memory |
| Bits held for each pixel | 24 | 32 takes a third more, and spares a conversion |
| Edges while dragging a zoomed picture | Blank | a copy of the picture while zoomed; the soft one takes a quarter of the full one's |

## Mouse

What the wheel does over a picture, alone, with Ctrl and with Shift: zoom at the
pointer, turn, go to the next or previous picture, or nothing. Over the
thumbnails the wheel scrolls them.

## Keys

The list shows the actions that have a key. **Or show** lists every action, or
one group; **Search** goes through all of them, by name or by key (`ctrl+c`).

- Click a key to change it, **Add a key…** for one more, **✕** to remove it.
- **↺** puts the action's own keys back.
- In the picker, a key that another action has is told before you press OK; that
  action then loses it.

On the grid, a letter or a digit typed goes to the file whose name starts with
it. A shortcut made of a plain letter or digit therefore works over a picture
only; with Ctrl or Alt it works everywhere.

## Saving, and what is kept

Save writes only the values you changed here. The rest of the file, comments and
layout included, stays as it is, and a choice made in Y-View's menu while this
window was open is kept, unless you changed the same one here.

One exception: changing a key rewrites the `<keys>` element, and **comments inside
it are lost**.

The first save of a run keeps the old file as `y-view.xml.bak`. Every open Y-View
then reads the file again; if none is open, the settings apply when it starts.

## Troubleshooting

- **"Couldn't load y-view.xml"**: the file is not well formed. The line is given;
  fix it by hand, then press **Reload from disk**. The app never writes a file it
  cannot read.
- **A save did not change an open Y-View**: check that both programs come from
  the same folder. A portable `y-view.xml` beside them is used instead of the one
  in `%APPDATA%`.
- **The app does not start**: it needs the Windows App Runtime 2.6.4 or later, and
  offers to open its download page.
