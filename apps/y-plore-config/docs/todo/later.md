# y-plore-config: later

## Real previews (was Phase 10, optional)

The marks and the git badges are previewed with WinUI shapes, an approximation. The exact picture would come from y-plore's own painter, as `y_coustic::paint::render_png` does for y-coustic-config.

- **A row's painter in the library**: the mark and the git badge drawn by y-plore's own code into a PNG. Needs the painter moved out of the window code into `y_plore` (library), and the marks screen and the Git screen using it.

## Other

- Editing comments (kept today, not editable), as in the other config apps.
- The rest of the state file (recent folders, columns, each tab's display) is y-plore's; to be reviewed now that the folders' looks have left it.
- Tiles' settings, and the list's own keys in `<keys>`, once y-plore builds them ([tiles](../../../y-plore/docs/todo/tiles.md)).

## Risks still worth knowing

* **Two writers on the folders file**: `update`'s compare-and-retry is the guard, tested with two writers; the live pass tries it on purpose.
* **The first Save changes the layout** of a hand-formatted `y-plore.xml` (D1). Said in the user manual and in the first Save's status line.
* **Git trust edited by mistake** (D8): the confirming sentence, and Undo.
* **The schema still moves** (tiles, the list's keys): each new setting goes into the shipped file (a test demands it) and into `architecture.md`'s table in the same change.
