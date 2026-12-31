# Dependencies

Everything in Ypo-Lite that is not written here. The list is short on purpose:
the applications are meant to be small and to use little memory.

Versions are not repeated here: see the `Cargo.toml` files, and `Cargo.lock`
for the exact ones.

## Whole project

Declared in the root `Cargo.toml` (`[workspace.dependencies]`).

| Crate | Used by | What for |
| --- | --- | --- |
| `windows` | every crate but `y-build` | Win32 and WinRT bindings |
| `windows-core` | `y-core`, `y-explorer`, `y-plore`, `y-view`, `y-coustic` | the macros that declare or implement COM interfaces emit `::windows_core::` paths |
| `windows-reactor` | `ui-kit`, the `*-config` apps | WinUI 3 (see `windows-reactor.md`) |
| `regex` | `y-text`, feature `regex` | regular expressions in find and replace |
| `embed-resource` | `y-build` (build time only) | icon, manifest and version info in the `.exe` |

`windows`, `windows-core` and `windows-reactor` are one family: update them
together. `windows-core` must be the version `windows` itself depends on,
otherwise its `Interface` and `GUID` are different types.

The `windows` features are one list for the whole workspace, in the root
`Cargo.toml`: a new Win32 API is added there, not in a crate.

## Y-Git

Declared in `crates/y-git/Cargo.toml`.

| Crate | What for |
| --- | --- |
| `git2` (libgit2), *optional*: feature `libgit2` | git status on a machine without git |

## Y-Markdown

Declared in `crates/y-markdown/Cargo.toml`.

| Crate | What for |
| --- | --- |
| `pulldown-cmark` | Markdown parser, without its HTML output |

## Optional features

| Feature | On by default | Adds |
| --- | --- | --- |
| `regex` of `y-dit` and `y-editor` | yes | `regex` |
| `preview` of `y-dit` and `y-editor` | yes | `y-markdown`, so `pulldown-cmark` |
| `libgit2` of `y-plore` | no | `git2`; it doubles the program's size |

## Needed on the user's machine

| What | Needed by | Without it |
| --- | --- | --- |
| [Windows App Runtime](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) | the `*-config` apps only | the settings apps do not run; the installer downloads it |
| git | `y-plore`, for git status | no git status (`y-plore` built with `libgit2` still has it) |

## Adding a dependency

* Prefer what Windows already provides, then `std`, then our own code. The XML
  reader (`crates/core/src/xml.rs`) is an example.
* Turn off the default features and ask for the ones used.
* Put it behind a feature if an application can do without it, and say what it
  costs in size and memory.
* Add it to this page.
