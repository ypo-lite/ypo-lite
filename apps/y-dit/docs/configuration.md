# Y-Dit — configuration reference

`y-dit.xml` is read from next to `y-dit.exe` if it is there, else from
`%APPDATA%\Ypo-Lite\y-dit.xml`. The command `settings-file` (*Edit settings
file*, in the command palette) opens it, writing the commented defaults first
if there is none; `Ctrl+,` starts `y-dit-config.exe` from next to `y-dit.exe`,
and opens the file if it is not there. **Saving it in Y-Dit applies it.** The
[settings app](../../y-dit-config/docs/user-manual.md) edits the same file on
screens.

A file that is not XML is refused with its line number, and the settings in use
stay. An unknown element or a wrong value is a warning; the rest is read. Every
section is optional.

```xml
<?xml version="1.0" encoding="utf-8"?>
<y-dit>
  <editor font="Consolas" font-size="14"/>
  <files read-only-above="50MB"/>
</y-dit>
```

## `<editor>`

| Attribute | Default | Values |
| --- | --- | --- |
| `font` | `Consolas` | a monospaced face |
| `font-size` | `14` | 6 to 72 |
| `font-weight` | the font's | 100 to 900 |
| `line-height` | the font's | 1 to 3 times the size |
| `letter-spacing` | `0` | -2 to 10 pixels |
| `tab-width` | `4` | 1 to 16 |
| `indent` | `tabs` | `tabs`, `spaces` |
| `colours` | `true` | colour the code |
| `wrap` | `false` | long lines go on the next rows |
| `wrap-indent` | `auto` | `indent` (under the line's indent), `left`, `auto` (left for Markdown, plain text and a document with no file) |
| `auto-indent` | `true` | `Enter` keeps the indentation and `Shift+Enter` does not; `false` swaps them |
| `auto-close` | `false` | brackets and quotes bring their closing ones |
| `detect-indent` | `true` | a code file is indented as its own lines are |
| `theme` | none | a theme's name, for light and dark windows |
| `theme-light`, `theme-dark` | none | a theme for each side |

## `<language name="...">`

The face of one language's documents: `font`, `font-size`, `font-weight`,
`line-height`, `letter-spacing`. One element per language.

```xml
<language name="Markdown" font="Cascadia Code" font-size="15" line-height="1.6"/>
```

## Themes and `<colors>`

Shipped themes: `monokai`, `solarized-dark`, `solarized-light`,
`high-contrast`. Your own is `themes\name.xml` beside `y-dit.xml`, holding
`<colors>` elements under `<theme base="dark">` or `<theme base="light">`. A
theme file you edit is read again with the settings. The window itself (tabs,
status bar) keeps Windows' colours.

`<colors>` goes over the theme. `theme="dark"` or `"light"` keeps it to one side,
`language="Rust"` to one language. There may be several.

```xml
<colors keyword="bold" comment="italic" link="underline"/>
<colors theme="dark" background="#1E1E1E" keyword="#569CD6"/>
<colors language="PowerShell" keyword="#C586C0"/>
```

| Takes a colour, a style or both | Takes a colour only |
| --- | --- |
| `keyword`, `string`, `comment`, `number`, `heading`, `link`, `code`, `strong`, `emphasis` | `background`, `text`, `caret`, `line-numbers`, `whitespace`, `selection`, `found`, `current-line`, `bracket`, `scrollbar`, `scrollbar-thumb`, `bookmark`, `unsaved` |

A colour is `#RRGGBB`, or `#RRGGBBAA` where the page shows through. A style is
`bold`, `italic`, `underline`, or `normal` for none.

## `<show>`

| Attribute | Default | Shows |
| --- | --- | --- |
| `line-numbers` | `true` | the line numbers |
| `changed-lines` | `true` | a bar in the margin of the lines that are not saved |
| `whitespace` | `false` | spaces and tabs |
| `eol` | `false` | line breaks |
| `control` | `false` | control and invisible characters |
| `current-line` | `true` | a mark on the caret's line |

## `<files>`

| Attribute | Default | Values |
| --- | --- | --- |
| `new-encoding` | `utf-8` | `utf-8`, `utf-8-bom`, `utf-16le`, `utf-16be`, `ansi` |
| `new-line-ending` | `crlf` | `crlf`, `lf`, `cr` |
| `read-only-above` | `10MB` | a size (`512KB`, `1GB`); `0`: no file opens read-only |

## `<tabs>`

| Attribute | Default | Values |
| --- | --- | --- |
| `pinned` | `name` | `name` (icon and name, narrower), `icon` |
| `pinned-width` | `70%` | `30%` to `100%` of another tab, or `44` to `220` pixels |
| `pinned-mark` | `line` | `line`, `pin`, `both`, `none` |
| `pinned-divider` | `true` | a line between the pinned tabs and the others |

## `<tab-icons>`

A tab's icon is a symbol and a colour by language. An `<icon>` changes it for a
`language`, an `extension` or a file `name`; the name wins over the extension,
and the extension over the language.

```xml
<tab-icons>
  <icon language="Rust" symbol="code" color="orange"/>
  <icon extension="log" symbol="history" color="grey"/>
  <icon name="Cargo.lock" symbol="lock" color="#8A8A8A"/>
</tab-icons>
```

Symbols: `code`, `document`, `settings`, `globe`, `terminal`, `palette`,
`database`, `history`, `lock`, `star`, `heart`, `home`, `work`, `music`,
`photo`, `video`, `game`, `book`, `mail`, `calendar`, `camera`, `cloud`, `shop`,
`flag`, `tag`, `package`, `download`, `app`.

Colours: `red`, `orange`, `yellow`, `green`, `teal`, `blue`, `purple`, `pink`,
`grey`, or `#RRGGBB`.

## `<markdown>`

| Attribute | Default | Values |
| --- | --- | --- |
| `toolbar` | `top` | `top`, `bottom`, `false` |
| `continue-lists` | `true` | `Enter` continues lists and quotes |
| `paste-link` | `true` | an address pasted over words makes a link |

## `<preview>`

| Attribute | Default | Values |
| --- | --- | --- |
| `renderer` | `auto` | `auto` (GDI, DirectWrite for emoji), `gdi`, `directwrite` |
| `sync-scroll` | `true` | the preview follows the text |

## `<recent>`

| Attribute | Default | Values |
| --- | --- | --- |
| `files` | `20` | how many recent files are kept, 0 to 100; `0` keeps none and removes the list |

## `<clipboard>`

| Attribute | Default | Values |
| --- | --- | --- |
| `internal` | `false` | Y-Dit starts with its own clipboard on |
| `keep` | `false` | the list is written to disk and back at the next start. It may hold passwords |
| `entries` | `50` | 1 to 500 |
| `max-size` | `16MB` | the most all entries take together |
| `system` | `separate` | for text copied in another program: `separate` (`Ctrl+Alt+V` pastes it), `import` (it becomes the newest entry), `panel` (only the panel's own entry) |

## `<session>` and `<window>`

| Setting | Default | Values |
| --- | --- | --- |
| `<session restore>` | `true` | the tabs come back at the next start, unsaved text included; `false` asks to save at closing |
| `<session compress>` | `true` | the backups of unsaved text are compressed; `false` writes them as they are. Both are read back |
| `<window open-in>` | `tab` | where a second start opens its file: `tab`, or `window` (a window of its own, which keeps no session) |

## `<keys>`

A `<key>` replaces the command's own keys; `keys=""` takes them away. Several
keys are separated by commas. A key needs `Ctrl` or `Alt`, or is `F1` to `F24`.
`AltGr` always types, it is never a shortcut.

```xml
<keys>
  <key action="preview-only" keys="Ctrl+Shift+O"/>
  <key action="duplicate" keys=""/>
</keys>
```

### Commands with a key

| Command | Keys |
| --- | --- |
| `new` | `Ctrl+N`, `Ctrl+T` |
| `open` | `Ctrl+O` |
| `recent-files` | `Ctrl+R` |
| `save`, `save-as` | `Ctrl+S`, `Ctrl+Shift+S` |
| `reload` | `F5` |
| `close-tab`, `reopen-tab` | `Ctrl+W`, `Ctrl+Shift+T` |
| `next-tab`, `previous-tab` | `Ctrl+Tab`, `Ctrl+Shift+Tab` |
| `find`, `replace` | `Ctrl+F`, `Ctrl+H` |
| `find-next`, `find-previous` | `F3`, `Shift+F3` |
| `go-to-line` | `Ctrl+G` |
| `bookmark-toggle`, `-next`, `-previous` | `Ctrl+F2`, `F2`, `Shift+F2` |
| `preview` | `Ctrl+Shift+M` |
| `next-view` | `Ctrl+Shift+H` |
| `clipboard-panel`, `paste-system` | `Ctrl+Shift+V`, `Ctrl+Alt+V` |
| `command-palette`, `menu` | `Ctrl+Shift+P`, `F10` |
| `settings` (the settings app, else the file) | `Ctrl+,` |
| `word-wrap` | `Alt+Z` |
| `zoom-in`, `zoom-out`, `zoom-reset` | `Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0` |
| `undo`, `redo` | `Ctrl+Z`; `Ctrl+Y`, `Ctrl+Shift+Z` |
| `cut`, `copy`, `paste`, `select-all` | `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Ctrl+A` |
| `duplicate`, `select-next` | `Ctrl+D`, `Ctrl+Shift+D` |
| `move-lines-up`, `move-lines-down` | `Alt+Up`, `Alt+Down` |
| `delete-lines`, `join-lines` | `Ctrl+Shift+K`, `Ctrl+J` |
| `upper-case`, `lower-case` | `Ctrl+Shift+U`, `Ctrl+U` |
| `toggle-comment` | `Ctrl+/` (the `:` key on a French keyboard) |
| `bold`, `italic`, `link` | `Ctrl+B`, `Ctrl+I`, `Ctrl+K` |

### Commands without a key

- Files and tabs: `read-only`, `follow`, `close-others`, `close-right`,
  `close-all`, `pin-tab`, `copy-path`, `copy-name`, `show-in-explorer`,
  `move-to-window`,
  `clear-recent`, `exit`.
- Sessions: `session-save`, `session-load`, `session-rename`, `session-delete`.
- Bookmarks: `bookmark-list`, `bookmark-clear`.
- View: `preview-only`, `hex-view`, `binary-view`, `plain-view`,
  `line-numbers`, `special-characters`, `zoom-50`, `-75`, `-125`, `-150`,
  `-200`.
- Lines: `sort-lines`, `remove-duplicate-lines`, `trim-spaces`,
  `tabs-to-spaces`, `spaces-to-tabs`.
- Encoding: `reopen-utf-8`, `-utf-16-le`, `-utf-16-be`, `-ansi`;
  `encoding-utf-8`, `-utf-8-bom`, `-utf-16-le`, `-utf-16-be`, `-ansi`;
  `line-ending-crlf`, `-lf`, `-cr`.
- Indentation: `indent-tabs`, `indent-spaces`, `tab-width-2`, `-4`, `-8`.
- Language: `language-plain`, `-markdown`, `-c`, `-csharp`, `-cpp`, `-go`,
  `-java`, `-javascript`, `-json`, `-kotlin`, `-php`, `-python`, `-rust`,
  `-swift`, `-toml`, `-typescript`, `-xml`, `-html`, `-css`, `-powershell`,
  `-shell`, `-batch`, `-sql`, `-yaml`, `-ini`.
- Markdown: `strikethrough`, `code`, `image`, `heading-1` to `heading-6`,
  `paragraph`, `bullet-list`, `numbered-list`, `task-list`, `quote`, `table`,
  `align-table`, `table-row-above`, `-below`, `-delete`, `-up`, `-down`,
  `table-column-left`, `-right`, `-delete`, `-move-left`, `-move-right`.
