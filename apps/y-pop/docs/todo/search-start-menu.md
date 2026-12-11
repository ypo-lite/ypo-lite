# Search: the Start menu section, to build

`<start-menu exclude="…"/>` is a default section of `<search>` and parses today, but nothing reads the Start menu. It is on by default, so it must be cheap and never block. Specification (§2.5.1 of [`../design/search.md`](../design/search.md)):

- **What is read**: `.lnk` files under `FOLDERID_Programs` and
  `FOLDERID_CommonPrograms`, and the items of the virtual
  `FOLDERID_AppsFolder` (Store and packaged apps, launched as
  `shell:AppsFolder\<AUMID>`, which y-pop already supports). Each shortcut
  is resolved with `IShellLinkW` to its target, for de-duplication and for
  "containing folder".
- **Filtered out** by default: uninstallers, "Read me", help and website
  links (by name and target extension, a small list), and duplicates
  between the user and common folders. `exclude="…"` adds name patterns.
- **When**: read on a background thread the first time search opens, cached
  for the life of the process, and refreshed after a change notification
  on the two folders (`SHChangeNotifyRegister`). The apps folder has no
  cheap change signal, so it is re-enumerated in the background at most
  once per opening and results that change appear without moving the
  selection. Opening search never waits for it: until the index is ready,
  the section says "reading the Start menu…".
- **De-duplication**: an app that is both in a tray menu and in the Start
  menu (same target exe or AUMID) appears **once** in results, as the menu
  entry, because that one carries the user's name, keywords and hotkey. The
  Start menu section still lists it when opened.
- **Add to a menu** (`Ctrl+P`, the ＋ button): starts `y-pop-config` with a
  new entry filled from the shortcut (name, exe, arguments, icon, working
  directory), ready to drop into a tray menu. This is what makes the Start
  menu section useful beyond launching: it is where new menu entries come
  from.
- No admin rights, no COM server of our own, no Windows Search index. The
  memory cost is one string set per shortcut, a few hundred entries.

## Tasks

| # | Task |
|---|---|
| 9.1 | `start_menu` worker thread: walk `StartMenuPrograms` and `CommonStartMenuPrograms` for `.lnk`, `read_shell_link` each; `apps_folder::store_apps`. Filter uninstallers, read-me, help and web links; `exclude="…"`. Result posted to the window owner and appended to the index. COM initialised on that thread. |
| 9.2 | Cache for the life of the process; refresh on `SHChangeNotifyRegister` for the two folders; re-enumerate Store apps in the background at most once per opening. "Reading the Start menu…" until the first result. |
| 9.3 | De-duplication against menu apps by target exe or AUMID: the menu entry wins in results; the section still lists everything. |
| 9.4 | Section view: A–Z, Start-menu folder on the second line. |
| 9.5 | **Add to a menu** (Ctrl+P, ＋): `y-pop-config --new-app` with name, target, arguments, icon, working directory. `--new-app` exists in `y-pop-config` (`--name`, `--target`, `--args`, `--icon`, `--dir`; it adds the app to the open tray menu, else the first, else a new one, and selects it); only the y-pop side is missing. Until then the action copies the target. |
| 9.6 | Measure: working set before and after the first opening with a typical Start menu, and record the number. |

**Done when:** the search finds installed apps and Store apps, with no duplicate of a menu entry, and opening search is no slower than now.

Already in place: `y_core::known_folders` (`StartMenuPrograms`, `CommonStartMenuPrograms`), `y_core::file_info::read_shell_link`, `y_core::apps_folder::store_apps`, the history keys (`start:<target>` was reserved), the action `add-to-menu` (it applies to Start-menu items, of which there are none yet), and the `>` command *Refresh the Start menu* (to add with this section). The index is built for each opening and dropped with the window: revisit that once the Start menu makes it large.
