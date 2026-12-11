# Y-Snap

**Your windows, handled from wherever your pointer is.** Move and resize any
window from anywhere inside it, and minimize, roll up, fade, hide or pin it from
the keyboard or from one popup, with no need to aim for a title bar.

<!-- Add once recorded, see docs/todo/media-shots.md:
![Moving and resizing with Alt](docs/images/y-snap_drag_01.gif)
-->

PowerToys' "Grab and Move" does a part of this. y-snap is the rest: minimize,
maximize, close, roll up, fade, strip the frame, hide from the taskbar, hide
behind a tray icon, pin to every virtual desktop or send to another one, on
whichever window the pointer happens to be over.

## Why Y-Snap

- **Light.** One native executable of about 300 KB. No runtime, no background
  service, and nothing injected into your other programs.
- **Works on the window you point at.** No clicking it into focus first.
- **Ready at once.** The defaults are useful from the first start, and every one
  of them can be changed.
- **Portable.** Drop `y-snap.xml` next to `y-snap.exe` and take it with you.
- **Flexible.** You can configure every actions, shortcuts, hotkeys.

## Move and resize from anywhere

Hold `Alt` (configurable) and drag with the left button to move a window, with the right button
to resize it, from anywhere inside it. Resizing pulls the corner nearest to where
you pressed. The buttons and modifiers are yours to change. A maximized window
stays put, until you drag it onto another monitor: it goes there, still maximized.

## One popup, every action

`Ctrl+Space` (configurable) opens a grid of tiles over the window, which gets a coloured outline
so you can see which one it is. One key press or one click does the action.
Tiles show what is on: *Restore*, *Unpin*, *Remove top*.

<!-- Add once recorded:
![The action overlay](docs/images/y-snap_overlay_01.gif)
-->

| | |
| --- | --- |
| **Roll up** | shrink a window to its title bar, and back |
| **On top** | keep a window above the others |
| **Fade** | make a window see-through |
| **Borderless** | strip the title bar and frame |
| **Hide from the taskbar** | keep a window on screen, without its button |
| **Pin** | show a window on every virtual desktop |

Tiles, keys, labels, icons, colours and layout are all configurable, with light,
dark and automatic themes.

## The minimize button does more

Rest the pointer on any window's minimize button and a small popup of tiles
appears under it. Right-click the button and the window goes straight to y-snap's
tray menu. No hotkey to remember.

<!-- Add once recorded:
![The minimize button](docs/images/y-snap_minbutton_01.gif)
-->

## Put windows away

Clear the taskbar without closing anything. `iconize` turns a window into an icon
of its own in the notification area, `traynize` lists it in y-snap's tray menu.
It comes back exactly as it was, and quitting y-snap brings everything back.

## Virtual desktops, one key away

Switch desktops, create one, pin a window to all of them, or send a window
to another desktop with or without following it. The overlay shows one numbered
tile per desktop, so *`Ctrl+Space`, `3`* moves the window you are pointing at.

<!-- Add once recorded:
![Moving a window to another desktop](docs/images/y-snap_desktops_01.gif)
-->

## Several monitors

Send the window to the previous or next monitor, with the pointer following or
staying put. Snapped windows stay snapped, maximized ones stay maximized and restore
on the new monitor. On a hotkey, an overlay tile, or a mouse shortcut: `Win` and the
wheel tilt, or the side buttons, are a good fit.

## Your mouse, your shortcuts

A modifier plus a button, a side button or a wheel tilt can fire any action: tilt
the wheel to pin a window, or press `Win` and the middle button for the overlay.
None are set by default.

## Find a lost pointer

Several monitors make a pointer easy to lose. Tap `Ctrl` twice, shake the mouse, or
press a key of your choice, and a short animation shows where it is and on which
monitor: rings closing in, a dimmed screen with a spotlight, a flash of the monitor's
border with a map of the others. Each look is a *style*, with its own triggers, and
the colour follows the backdrop so it shows on anything. It stays quiet in games and
full-screen video, and nothing runs until you set it up.

## Set it up your way

Use **y-snap-config**, the settings app, and y-snap applies what you save at once.
Or edit `y-snap.xml`, where a key reads the way you press it:

```xml
<hotkey key="Win+Alt+T" action="always-on-top" target="pointed"/>
```

![y-snap-config](../y-snap-config/docs/images/y-snap-cfg_04_overlay_01.png)

An unknown action or a bad key combination costs you that one setting: y-snap warns
about it and loads the rest.

## Get it

y-snap runs on Windows 10 and 11 (x64). The
[main page](../../README.md#install) has the installer and the portable zip.

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | how to use y-snap: the defaults, common changes, troubleshooting |
| [Configuration reference](docs/configuration.md) | every setting of `y-snap.xml` |
| [Settings app](../y-snap-config/docs/user-manual.md) | using y-snap-config: every page, with screenshots |
| [Development](docs/development.md) | how the code is organised; [design notes](docs/design/) and [what is left to build](docs/todo/) |

y-snap is the Rust rewrite of [HulK](http://glatigny.github.io/guipro/), part of
[Ypo-Lite](../../README.md).
