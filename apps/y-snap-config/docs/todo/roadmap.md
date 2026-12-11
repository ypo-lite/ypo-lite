# y-snap-config: left to build

Settings the app does not edit yet; they round-trip through `Settings::save()`
untouched.

| # | Item | Notes |
|---|---|---|
| 1 | Overlay text: `key-font-size`, `label-font-size`, `icon-font`, `icon-font-size` | A "Text" group on the Layout tab; the preview already reads them. `icon-font` as free text with the common choices (Segoe UI Emoji, Segoe Fluent Icons). |
| 2 | Tile `label-on` | In the tile editor, only for actions with a toggle state (maximize, on top, borderless, fade, roll up, hide, pin). |
| 3 | Rename a group | In place, rewriting every tile's `group` reference in the same message. New groups get a `group-N` id that cannot be renamed today. |
| 4 | Conflict warnings | Same combo bound twice; two overlay tiles on one key. Inline on the row (warning icon with a tooltip), not blocking. |
| 5 | A shake sensitivity preset | Mouse finder screen. |
