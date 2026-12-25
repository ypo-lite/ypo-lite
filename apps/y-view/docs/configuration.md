# Y-View — configuration reference

`y-view.xml` sits next to `y-view.exe` (portable) or in `%APPDATA%\Ypo-Lite\`.
Without it, everything is at its default. The
[shipped file](../rsc/y-view.xml) has every setting, commented.

It is read when Y-View starts, and again when the
[settings app](../../y-view-config/docs/user-manual.md) saves. A choice made in
Y-View's menus is written back; only the value changed is rewritten.

A file that is not well formed is not read, and the line is given. An unknown
element, attribute or value is a warning: the rest is read.

```xml
<y-view>
  <window .../>
  <picture .../>
  <folder .../>
  <mouse .../>
  <keys> <key action="..." keys="..."/> </keys>
</y-view>
```

The first value listed is the default unless said otherwise.

## `<window>`

| Attribute | Values | Meaning |
| --- | --- | --- |
| `background` | `system`, `dark`, `light` | behind the picture; `system` follows Windows |
| `status-bar` | `yes`, `no` | the status bar |
| `strip` | `no`, `yes` | the thumbnails beside the picture |
| `strip-side` | `bottom`, `left`, `right` | where they are |
| `tabs` | `browsers`, `one-browser` | any tab shows the grid of its folder, or one tab is the browser |
| `open` | `window`, `tab` | where a file opened from Explorer goes |
| `restore-session` | `yes`, `no` | the tabs come back when Y-View is next started on its own, pasted pictures that are not saved with them. Default `yes` |
| `with-file` | `file`, `unsaved`, `session` | what comes back when started with a file: the file alone, the unsaved pictures too, or every tab. Default `file` |
| `sidebar` | `yes`, `no` | the sidebar beside the grid |
| `sidebar-view` | `places`, `folders` | what it shows |
| `sidebar-width` | `220` | pixels at 100 % scaling |

## `<picture>`

| Attribute | Values | Meaning |
| --- | --- | --- |
| `transparency` | `checkerboard`, `plain` | what is seen through a transparent picture |
| `bits` | `24`, `32` | held for each pixel; 24 takes a quarter less memory. A picture with transparency is copied and saved at 32 |
| `zoom` | `reset`, `keep` | the zoom from one picture to the next |
| `zoom-stops` | percents, separated by spaces | the sizes a wheel notch or a key goes through, beside those that fit the window |
| `enlarge` | `pixels`, `smooth` | an enlarged picture |
| `underlay` | `none`, `soft`, `full` | a copy of the whole picture kept while zoomed, seen where a drag outruns the reading |

Default stops: `2 5 10 15 25 33.33 50 66.67 75 100 125 150 200 300 400 600 800
1200 1600 2000 2400 3200`.

## `<folder>`

| Attribute | Values | Meaning |
| --- | --- | --- |
| `sort` | `name`, `date`, `size`, `type` | order of the pictures |
| `order` | `ascending`, `descending` | |
| `ahead` | `none`, `next`, `both` | neighbours read in advance, each held in memory |
| `show` | `pictures`, `folders`, `all` | what the grid lists: pictures, pictures and folders, or everything |
| `hidden` | `no`, `yes` | hidden and system entries |
| `names` | `yes`, `no` | names under the grid's pictures. Left out: only when more than pictures are listed |
| `confirm-delete` | `yes`, `no` | ask before a delete to the recycle bin; a permanent one always asks |
| `confirm-unsaved` | `yes`, `no` | ask before a pasted picture that is not saved is closed; the window that keeps the tabs for the next start closes without asking |

## `<mouse>`

| Attribute | Values | Default |
| --- | --- | --- |
| `wheel` | `zoom`, `rotate`, `picture`, `none` | `zoom` |
| `ctrl-wheel` | the same | `picture` |
| `shift-wheel` | the same | `rotate` |
| `double-click` | `same-tab`, `new-tab` | `same-tab` |
| `middle-click` | `same-tab`, `new-tab` | `new-tab` |

The wheel values are about the wheel over the picture (`picture` is the next or
previous one); over the thumbnails it scrolls them. The clicks are those on a
picture of the grid.

## `<keys>`

```xml
<keys>
  <key action="sidebar" keys="Ctrl+Shift+B"/>
  <key action="next" keys="Space, PageDown"/>
  <key action="delete" keys=""/>
</keys>
```

A `<key>` replaces all the keys of its action. Several are separated by commas,
`keys=""` gives none, and the `+` key is written `Plus`. A key given to an
action is taken from the one that had it by default; two entries with the same
key are a warning.

| Group | Action | Keys | Does |
| --- | --- | --- | --- |
| Go | `start` | `Ctrl+O` | the start page |
| | `previous`, `next` | `Backspace`, `Space` | previous / next picture |
| | `first`, `last` | `Home`, `End` | |
| | `page-back`, `page-forward` | `PageUp`, `PageDown` | a screen of the grid, or a picture |
| | `left`, `right`, `up`, `down` | arrows | move the selection or the picture |
| | `go-back`, `go-forward`, `go-up` | `Alt+Left`, `Alt+Right`, `Alt+Up` | through the folders |
| | `go-box` | `Ctrl+L`, `Alt+D`, `F4` | type a path |
| Zoom | `zoom-in`, `zoom-out` | `Plus`, `Minus` | |
| | `fit`, `actual-size`, `fit-width`, `fill` | `0`, `1`, `2`, `3` | |
| | `view-menu` | `Alt+V` | the zoom slider, or the View popup on the grid |
| | `keep-zoom`, `smooth` | | switch the setting |
| Turn | `turn-right`, `turn-left` | `R`, `L` | |
| | `flip-horizontal`, `flip-vertical` | `H`, `V` | |
| View | `full-screen` | `F11` | |
| | `browse` | `Tab` | between the picture and the grid |
| | `strip` | `T` | the thumbnail strip |
| | `strip-bottom`, `strip-left`, `strip-right` | | its side |
| | `sidebar` | `S` | |
| | `status-bar` | `Ctrl+B` | |
| Grid | `open` | `Enter` | open what is chosen; from a picture, to the grid |
| | `open-in-new-tab` | `Ctrl+Enter` | |
| | `filter` | `Ctrl+F` | |
| | `show-pictures`, `show-folders`, `show-all` | | what is listed |
| | `hidden-files` | `Ctrl+H` | |
| | `file-names` | | |
| | `sort-name`, `sort-date`, `sort-size`, `sort-type`, `sort-descending` | | |
| Files | `delete`, `delete-permanently` | `Del`, `Shift+Del` | |
| | `rename` | `F2` | |
| | `copy`, `copy-picture`, `copy-path` | `Ctrl+C`, `Ctrl+Shift+C`, `Ctrl+Alt+C` | |
| | `paste-picture` | `Ctrl+Shift+V` | the clipboard's picture, in a new tab |
| | `save-picture` | `Ctrl+S` | a pasted picture, as PNG |
| | `open-with` | `Ctrl+Shift+O` | |
| | `show-in-explorer`, `show-in-y-plore` | `Ctrl+E`, `Ctrl+Shift+E` | |
| | `properties` | `Alt+Enter` | |
| Tabs | `new-tab`, `close-tab` | `Ctrl+T`, `Ctrl+W` | |
| | `next-tab`, `previous-tab` | `Ctrl+Tab`, `Ctrl+Shift+Tab` (and `Ctrl+PageDown`, `Ctrl+PageUp`) | |
| | `pin-tab`, `one-browser`, `open-in-tab` | | |
| Memory | `read-ahead-none`, `read-ahead-next`, `read-ahead-both` | | |
| | `bits-24`, `bits-32` | | |
| | `underlay-none`, `underlay-soft`, `underlay-full` | | |
| Window | `settings` | | the settings app |
| | `back` | `Esc` | leave the grid or full screen, else close the tab |
| | `close-window` | | |
