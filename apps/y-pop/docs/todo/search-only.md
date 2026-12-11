# Search: search-only groups and folders, to build

A `<group>` or a browsed `<app browse="true">` directly inside `<search>` appears in no tray menu and under no hotkey. The reader already puts them in the same `ConfigTree` arena as everything else, under `ConfigTree::search` (not in `roots`, which keeps meaning "tray icons"), so `NodeId`, launch, icons and browse work on them unchanged; `all_nodes` reaches them, so `start`/`exit` events fire; `<hotkey>` inside a search-only group warns; `keywords` is read. `y_pop::settings` round-trips them. What is missing is the runtime. Specification (§2.5.2 and §2.5.3 of [`../design/search.md`](../design/search.md)):

#### 2.5.2 Search-only groups

A `<group>` directly inside `<search>` is an ordinary group (same children,
same attributes, nested groups allowed) that **has no tray icon and no
hotkey**. Its items only appear in search: in results, labelled "only in
search" on their second line, and as a section that opens to their list.

What it is for: things you want to reach by name but never want to see in a
menu: admin consoles (`regedit`, `services.msc`, `eventvwr.msc`), rarely used
tools, long tails of scripts. Several are allowed; each is its own section.

- A `<hotkey>` child inside such a group warns and is ignored: it would
  make it a tray menu in all but name.
- `Reveal` does not apply (there is no menu to reveal it in); `Edit` does.
- `y-pop-config` shows these groups under a "Search" node, next to the tray
  menus.

#### 2.5.3 Search-only folders

A browsed folder (`<app … browse="true">`) placed directly inside
`<search>`, or inside a search-only group, is the folder counterpart of
§2.5.2: it appears in no tray menu and under no hotkey, only in this box.
Typical use: a folder of scripts, notes or project checkouts you want to
find by name, without a menu entry that would list them all.

- **A section of its own** when it sits directly in `<search>`: opened, it
  lists its files, listed at that moment, never in advance; sub-folders can
  be entered with `→`.
- **Its files are searched through `/`** (§2.7), together with the menus'
  browsed folders. That is the point of keeping `/`: it is the one place
  where the files of every browsed folder, in a menu or search-only, are
  searched at once. The folder itself is a plain result like any folder.
- Same attributes as a browsed folder in a menu (including `index="true"`
  for a network folder), same lazy listing on first use of `/` per opening.
- `Reveal` does not apply; `Edit` does. In `y-pop-config` they sit under the
  same "Search" node as the search-only groups.

## Tasks

| # | Task |
|---|---|
| 10.1 | Index them (second line "only in search"); each top-level one is a section (the sections list already shows a search-only *group* with an app, but a folder has nothing to open); Reveal hidden for them, Edit kept. |
| 10.2 | A search-only folder's section lists its files when opened, → enters sub-folders; `/` includes its files. |

**Done when:** the example of the search configuration (Admin tools and Scripts) works end to end.

The editor in `y-pop-config` for these items is its Search screen (`apps/y-pop-config/docs/`).
