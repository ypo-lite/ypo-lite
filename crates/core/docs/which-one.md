# Which module do I use?

Some modules of `y-core` look alike. This page says which to take.

## Popup menus: `popmenu` or `menu`

- `popmenu`: a right-click inside one of our windows. Icon buttons, light or
  dark.
- `menu`: a Windows menu, for a tray icon, image icons, a skin or keyboard
  letters.

More in [popup menus](popup-menus.md).

## Shortcuts: `keys` or `hotkey`

- `keys`: the shortcuts of a window, which work only while it has the keyboard.
  It also reads them from a settings file and holds the app's table of keys.
  The Windows key cannot be used.
- `hotkey`: shortcuts that work anywhere in Windows. The window receives
  `WM_HOTKEY`. Use it only for what must work while the app is in the
  background, because a combination it takes is taken from every other program.

## Settings files: `config` or `xml`

- `config`: a flat `.ini` file, for a few values in sections. Loading never
  fails: a line it cannot read is kept and written back.
- `xml`: nested settings, such as lists and trees. A malformed file gives an
  error with its line number. `Writer` writes a file back, comments included.

## Drawing: `paint` or `overlay`

- `paint`: draws part of an ordinary window, such as a title bar or a list,
  into a back buffer. Nothing transparent reaches the screen.
- `overlay`: a window of its own, on top of the others, which does not take the
  keyboard and can be transparent. You draw every pixel on its `Canvas`.

## Colours: `color::Color` or `paint::Rgba`

They hold the same four values but are two different types.

- `color::Color`: for overlays and `menu` skins. `Color::parse` reads `#RRGGBB`
  from a settings file.
- `paint::Rgba`: for drawing with `paint`. `Rgba::rgb(0x2C2C2C)` takes one
  number.

There is no ready conversion between them: copy the four values.
