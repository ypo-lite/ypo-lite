# Search plugins (WebAssembly), to build

From the search specification, §2.11 ([`../design/search.md`](../design/search.md)). Built after the boards, once search has been used for a while: the worker thread and `wasmi` host, the ABI and the `y-pop-plugin` crate, then the three example plugins. `<plugin>` already parses (`name`, `src`, `prefix`; `allow` and `section` are known attributes) and warns "not implemented yet".

**Later, not in search's first version** (§4, step 9). The built-in
sections don't depend on plugins; this section fixes the design so that
nothing built before rules it out.

PowerToys' Command Palette shows the value: the box stays the same, and
extensions add commands (a calculator, a window switcher, a clipboard
history, a project list…) without the host knowing about them. Its
extensions are separate processes talking COM/WinRT, installed as packages.
That is the wrong weight for y-pop. The proposal here: **plugins are
WebAssembly modules**, one `.wasm` file each, loaded in-process in a
sandbox, declared in `y-pop.xml`.

```xml
<plugin name="Windows" src="plugins\windows.wasm"
        prefix="!" section="Open windows" global="false"
        allow="windows"/>
```

| Attribute | Meaning |
|---|---|
| `src` | Path to the module, relative to the config folder; `%vars%` allowed. |
| `name` | Display name: group header, section name default, history key. |
| `prefix` | Optional one-character prefix (§2.7). |
| `section` | If present, the plugin is also a section with this name, opened like the others. |
| `global` | `true` (default): its results join plain queries. `false`: only through its prefix or section. |
| `allow` | The host capabilities it gets (below). Nothing by default. |
| any other attribute | Passed to the plugin as a setting, as a string (`units="metric"`). |

#### What a plugin can do

The interface is deliberately small. A plugin is a set of exported
functions:

- `describe() -> manifest`: name, version, the prefix it would like, whether
  it can claim a whole query, the settings it understands.
- `query(text, generation) -> items`: called after each keystroke that
  reaches it (debounced, see below), and with an empty text to fill its
  section.
- `invoke(item_id, action_id)`: the user picked a result or one of its
  actions.

An **item** is: id, title, subtitle, icon (a built-in icon name, a file path
whose icon the host extracts, or a small PNG), score (0–1), whether it
**claims** the query (Top hit), whether it is **stable** (worth a history
entry), and a list of actions. An **action** is one of a few host verbs, so
the host draws and runs them and the plugin never touches a window:

| Action | Host does |
|---|---|
| `launch(path, args)` | Starts it, through the same code as a menu item. Needs `allow="launch"`. |
| `open-url(url)` | Default browser. Needs `allow="launch"`. |
| `copy(text)` | Clipboard. Always allowed (the user asked for it). |
| `activate-window(token)` | Brings a window forward. Needs `allow="windows"`. |
| `call(action_id)` | Calls `invoke`, for the plugin's own logic. |
| `set-query(text)` | Replaces the box's text: drill-down, like a sub-page. |

Capabilities in `allow`, each a host function the module can import, and
the only way it reaches the outside: `launch`, `windows` (list top-level
windows: title, exe, icon; activate one), `clipboard-read`, `fs-read`
(only under the folders listed in `fs-read-paths`), `http` (GET only, with
`http-hosts` listing the hosts), `env` (read environment variables). A
module that imports something it isn't allowed fails to instantiate, with a
warning balloon naming the missing capability: the configuration's usual
non-fatal severity (CLAUDE.md, "XML config parsing").

#### Runtime

- **`wasmi`** (a WebAssembly interpreter in pure Rust), decided over
  `wasmtime` for its memory footprint. The plugins expected are small (a few keystrokes' worth of
  string work), so interpreter speed is enough, and it keeps y-pop's
  binary and working set in its "low memory" budget: no JIT, no code cache,
  no extra threads. Both use the same module format, so the choice can be
  revisited without changing plugins.
- **Off the UI thread.** One worker thread runs every plugin. A keystroke
  posts the query with a **generation number**; the worker drops queries
  overtaken by a newer one, and posts results back with `PostMessageW`
  (the `WM_APP` pattern from CLAUDE.md). Results from an old generation are
  thrown away. Built-in results never wait for plugins; plugin rows join
  when they arrive, below the rows already shown, so the selection doesn't
  jump.
- **Budgets.** Each call runs with a fuel limit (`wasmi`'s instruction
  metering, about 20 ms of work) and a memory cap (default 16 MB per
  instance). A plugin that exceeds either is stopped for this call; three
  times in a row and it is disabled until `>Reload plugins`, with a balloon.
- **Lazy.** A module is compiled and instantiated the first time search
  opens, not at y-pop start, and dropped after search has been closed for a
  few minutes (then the working set is trimmed, like the rest of y-pop).
- **The ABI.** The component model (WIT interfaces) would be the clean way
  to describe items, but `wasmi` doesn't support it. So v1 is a core-module
  ABI: `alloc`/`free` exports, and each call passes one UTF-8 buffer in and
  gets one back, in a small line-based format the host parses by hand (no
  JSON dependency, same spirit as `crates/core/src/xml.rs`). A `y-pop-plugin`
  crate wraps it for Rust authors (`#[plugin] fn query(…)`); any language
  that compiles to `wasm32-unknown-unknown` can follow the format.

#### Examples to ship with the feature

Each one tests a different part of the interface:

- **Calculator** (`=`, `global="true"`): claims the query when the whole
  text is an expression (`12*7+3`), so it is Top hit; Enter copies the
  result. No capabilities.
- **Windows** (`!`, section "Open windows", `global="false"`): lists
  top-level windows, Enter activates one. `allow="windows"`.
- **Projects** (section, `fs-read`): one row per sub-folder of a code
  folder, actions "open in VS Code" and "open terminal here". Shows
  settings (`root="%mydocs%\Github"`) and multi-action items.

Not proposed: installing plugins from a catalog, auto-update, or plugins
drawing their own UI. A plugin is a file the user copies and declares.
