# Icons

`y_core::icon` gets the icon of a file, a file type, a folder, a stock icon or
an app, loading as few DLLs as possible.

## Which function

For a menu or a list on the UI thread, use `IconCache`:

```rust
use y_core::icon::{IconCache, StockIcon};

let mut icons = IconCache::new(); // small; `with_size(32)` for another size
let program = icons.for_file(r"C:\Windows\notepad.exe", None);
let folder = icons.for_directory();
let info = icons.for_stock(StockIcon::Info);
let app = icons.for_store_app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App");
```

It is synchronous: reading a program or a shortcut can block on a share or a
removable disk. A loader on its own thread calls the functions below. Each
gives the icon or `None`, never a default in its place.

| Function | Gives | Reads the file |
| --- | --- | --- |
| `Icon::extract(path, index, size)` | the icon inside an `.exe`, `.dll` or `.ico` | yes |
| `link::of_link(path, size)` | what a `.lnk` shows: its own icon, or its target | yes |
| `link::link_arrow(base, size)` | `base` with the shortcut arrow | no |
| `load::of_type(name, size)` | the icon of a file type, from the extension | no |
| `load::of_type_by_shell(name, size)` | the same, for types `of_type` cannot give | no |
| `load::folder(size)`, `load::stock(icon, size)` | folder and stock icons | no |
| `load::fallback(size)` | the plain document | no |
| `Icon::of_window(window)` | a window's icon | no |

`icon::locate` says where an icon is without loading it, and `icon::system`
gives indexes into the system image list, for a file list.

## Rules

- **Before reading a file from an arbitrary folder**, ask `guard::is_remote`
  and `guard::is_here`: a share can block for seconds, and reading an
  online-only file downloads it. A path written by the user in a configuration
  is read as asked.
- A negative `index` is a resource id (`shell32.dll,-41`).
- An `Icon` stays on its thread. `into_raw` and `from_raw` (which is `unsafe`) move it to
  another.
- Functions that use COM need an apartment on the calling thread
  (`com::ensure_apartment`).
- Do not use `SHGetFileInfoW(SHGFI_ICON)` to make an icon.

## Costs

Measured on one machine (spike S21 in `apps/y-plore/docs/spikes.md`). A *slot*
is an entry of the system image list, which is never given back.

| Icon of | DLLs loaded | Memory | Slot |
| --- | --- | --- | --- |
| a program, folder, stock icon, plain document | 0 | 0 | no |
| a shortcut | 4 | 0.28 MB | no |
| a type with its own icon file | 2 | 0.1 MB | no |
| a type without (20 of 68 common ones: `.txt`, `.mp3`, `.bmp`…) | 9 | about 1 MB, once | one per type |
| a Store logo only the shell can give | about 45 | about 6 MB | yes |

A Store logo is first read from the app's own package, which loads no DLL.

## Known issue

`StockIcon::Settings` draws nothing through `Icon::to_pixels`.

How these choices were made: [design notes](design/icons.md).
