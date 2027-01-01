# Ypo-Lite

*Graphical User Interface Productivity* ([GUIPro](http://glatigny.github.io/guipro/)) ported/written in Rust.\
Still with low memory footprint and the same goal for the past 20 years, *but now with some cool graphical interfaces to configure them!*

[![release](https://github.com/ypo-lite/ypo-lite/actions/workflows/release.yml/badge.svg)](https://github.com/ypo-lite/ypo-lite/actions/workflows/release.yml)
[![winget](https://img.shields.io/winget/v/Ypo-Lite.Ypo-Lite)](https://winstall.app/apps/Ypo-Lite.Ypo-Lite)

<p align="center">
    <picture>
        <img src="./docs/ypo-lite_logo.png" />
    </picture>
</p>

## The tools

| Tool | What it does | Docs | Settings app |
| --- | --- | --- | --- |
| **[Y-Snap](apps/y-snap/README.md)**<br>rewrite of HulK | Window management by hotkey, mouse gesture and overlay | [manual](apps/y-snap/docs/user-manual.md) | [manual](apps/y-snap-config/docs/user-manual.md) |
| **[Y-Pop](apps/y-pop/README.md)**<br>rewrite of PortAL | A launcher: tray menus, and a search window that finds programs as you type | [manual](apps/y-pop/docs/user-manual.md) | [manual](apps/y-pop-config/docs/user-manual.md) |
| **[Y-Coustic](apps/y-coustic/README.md)**<br>rewrite of VulCan | Volume of the system, the microphone and each application | [manual](apps/y-coustic/docs/user-manual.md) | [manual](apps/y-coustic-config/docs/user-manual.md) |

Each tool is configured through XML files you can edit by hand. The settings apps are WinUI 3 editors for those files.

|  |  |
| --- | --- |
| ![Y-Pop's popup menu](apps/y-pop/docs/images/y-pop_menu_01.png) | ![Y-Pop's search window](apps/y-pop/docs/images/y-pop_search_01.png) |
| **Y-Pop**: menus | **Y-Pop**: search |
| ![Y-Snap's action overlay](apps/y-snap/docs/images/y-snap_overlay_01.png) | ![Y-Coustic's overlay](apps/y-coustic/docs/images/y-coustic_colors_01.png) |
| **Y-Snap**: overlay on *Notepad* | **Y-Coustic**: possible overlays |

### Work in progress tools

| Tool | What it does | Docs | Settings app |
| --- | --- | --- | --- |
| **[Y-Dit](apps/y-dit/README.md)**<br>in development | A small text editor that opens large files without loading them | [manual](apps/y-dit/docs/user-manual.md) | [manual](apps/y-dit-config/docs/user-manual.md) |
| **[Y-Plore](apps/y-plore/README.md)**<br>in development | A light file explorer, with tabs, two panes and git status | [manual](apps/y-plore/docs/user-manual.md) | [manual](apps/y-plore-config/docs/user-manual.md) |
| **[Y-View](apps/y-view/README.md)**<br>in development | A light image viewer, with tabs and a grid of thumbnails | [manual](apps/y-view/docs/user-manual.md) | [manual](apps/y-view-config/docs/user-manual.md) |

The ideas behind the new tools is not to *recreate the wheel* or redo the same existing tools that we already have.\
A tool should not do *too much* and like `GUIPro`, it's also a way to experiment, try to propose new interfaces and also have interesting `crates` to provide the necessary to build good (and small footprint) software.

## Why Ypo-Lite

- **Light.** Each tool is one `.exe`, from half a megabyte to a few.
  The tray tools sit in the notification area and do their job.
  While running, Y-Snap holds about 2.1 MB of private memory, Y-Pop 2.3 MB and Y-Coustic 1.7 MB ([measured](#memory)).
- **Nothing to carry around.** No installer is required: drop the executable and its one XML file on a USB stick and go.
  Settings are plain text you can read, diff and version.
- **Safe by design.** No DLL injection. Low-level keyboard and mouse hooks never allocate, lock or wait on another process, so a hook cannot freeze your input.
  A bad line in a config file costs you that one setting, never the whole file.
- **Open source.** GPL-3.0-or-later, built by a CI workflow, with signed commits and releases carrying SHA-256 checksums and build attestations.

Ypo-Lite is the Rust rewrite of the [GUIPro](http://glatigny.github.io/guipro/) utilities (PortAL, HulK, VulCan, ...), keeping what made them useful and leaving out the DLL plugins and the legacy.

### Our choices

- **Frugal first.** Every resource counts, memory most of all. A resident tool with no window open should stay under 4 MB of private memory.
- **One tool, one job.** A feature has to be worth its cost for those who never use it.
- **Native, not dogmatic.** Rust, Win32 and GDI for the tools; WinUI for the settings apps, which you open only when you need them.
- **Private.** No telemetry and no automatic updates.

The reasons behind these choices are in our [manifesto](MANIFESTO.md).

### Memory

Small memory footprint is one main goal that we have in mind.\
Windows ecosystem is complex and some system calls might load dlls which do some stuff and allocate memory within our program that we don't need after the call.\
For a program which stays in the background, that's something we don't need.

| | |
| --- | --- |
| ![Y-Snap, Y-Pop, Y-Coustic and Y-Plore in Process Explorer](docs/images/ypo-lite_memory.png) | ![PowerToys Command Palette, 190 MB private](docs/images/powertoys-palette_memory.png) |
| **Ypo-Lite**, private bytes / working set:<br>Y-Snap 2.1 / 6.6 MB, Y-Pop 2.3 / 4.8 MB,<br>Y-Coustic 1.7 / 3.4 MB| **PowerToys**: Command Palette (`Microsoft.CmdPal.UI.exe`) 190.3 / 270.6 MB |

These are the private bytes and working set Windows reports on one machine, not a benchmark. It helps us to compare with `GUIPro`.\
Private bytes are what a tool alone costs; the working set also counts Windows' own libraries, mapped once for every program that uses them.
The programs do not do exactly the same things. Command Palette is built on a UI framework and an extension system, which Ypo-Lite leaves out on purpose.

## Install

Ypo-Lite needs Windows 10 or 11 (x64). With [winget](https://learn.microsoft.com/windows/package-manager/winget/):

```powershell
winget install Ypo-Lite.Ypo-Lite
```

This installs all the tools silently, for your user only, and the Windows App Runtime if needed.\
A first install does not start them: open them from the Start menu.\
`winget upgrade Ypo-Lite.Ypo-Lite` updates them, keeping your choice of tools and restarting those that were running.

Or download one of these from the [latest release](https://github.com/ypo-lite/ypo-lite/releases/latest):

- **The installer**, `ypo-lite-setup-<version>.exe`.\
  It installs for your user only, without administrator rights, and lets you pick the tools.
  It adds a default configuration, and downloads the Windows App Runtime (about 125 MB) if the settings apps need it.
- **The portable zip**, `ypo-lite-<version>-x64.zip`.\
  Extract it to a folder of your own and run the apps you want; The configuration files stay next to the executables.

The settings apps need the [Windows App Runtime](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) 2.6.4 or later.\
If you use the zip and it is missing, they offer to open that page. The tools themselves don't need it.

### Trust and verification

The executables and the installer are signed with the project's own self-signed certificate, published as [`installer/ypo-lite-signing.cer`](installer/ypo-lite-signing.cer).

No public authority has vouched for it, so Windows still reports the publisher as unknown and SmartScreen may warn you the first time you run them.
Each release lists SHA-256 checksums, and `gh attestation verify <file> --repo ypo-lite/ypo-lite` confirms a file was built by this repository's release workflow.

### Where the configuration lives

Each tool uses the first of these that exists:

1. the path given with `-config <file>` on the command line (not Y-View);
2. `y-snap.xml`, `y-pop.xml`, `y-coustic.xml`, `y-plore.xml`, `y-dit.xml` or `y-view.xml` next to the executable, which keeps a copy portable;
3. `%APPDATA%\Ypo-Lite\`.

Y-Dit also keeps its tabs, sessions and backups of unsaved text, in `%LOCALAPPDATA%\Ypo-Lite\y-dit\`, or in `y-dit-data\` beside a portable copy.

## Build from source

You need [Rust](https://rustup.rs/) 1.95 or later with the MSVC toolchain, and the Windows SDK for its resource compiler.

```sh
cargo build --release    # executables in target/release
cargo test --workspace
cargo run -p y-snap      # debug run of one tool
```

## Contributing

Bug reports, ideas and pull requests are welcome.
Read [CONTRIBUTING.md](CONTRIBUTING.md) first: it covers the house rules for the code, how to build and test, and what a pull request needs to be merged.

## Repository layout

| Path | Content |
| --- | --- |
| [`apps/`](apps) | one folder per tool and per settings app (`<tool>-config`) |
| [`crates/`](crates) | the shared libraries |
| [`docs/`](docs) | what spans the apps: [coding rules](docs/coding-rules.md), [design notes](docs/design) |
| [`installer/`](installer), [`scripts/`](scripts) | the installer and the release script |

### Libraries

| Library | For |
| --- | --- |
| [`core`](crates/core/README.md) | shared Win32 plumbing: tray icon, hotkeys, overlays, menus, configuration |
| [`ui-kit`](crates/ui-kit/README.md) | the WinUI toolkit of the settings apps ([guide](crates/ui-kit/docs/ui-toolkit.md)) |
| [`y-text`](crates/y-text/README.md), [`y-textedit`](crates/y-textedit/README.md), [`y-editor`](crates/y-editor/README.md) | text of any size, the edit control, the editor application |
| [`y-markdown`](crates/y-markdown/README.md) | Markdown preview |
| [`y-explorer`](crates/y-explorer/README.md), [`y-git`](crates/y-git/README.md) | file list and sidebar, git status |
| [`build`](crates/build/README.md) | resources and version of the executables |

If you want to write a Win32 tray utility in Rust yourself, `core` and its [examples](crates/core/examples) are meant to be read,
and the rationale for each design choice is [written down](crates/core/docs/design/skeleton.md).

## License

[GPL-3.0-or-later](LICENSE).
