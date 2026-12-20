# Favourites and shelf, shared by Y-Plore and Y-View

Noted 2026-12-20. **Idea**: nothing is specified or decided.

## Asked

1. **Y-View has favourites and a shelf**, as Y-Plore.
2. **Groups**: favourites organized in named groups. Needs a component shared by
   the two applications.
3. **A toolbar of favourites** (asked by a user).

## Where it stands

- The sidebar is shared (`y-explorer`). Y-View shows no shelf in it.
- Y-Plore keeps favourites in `y-plore-folders.xml` (edited by
  `y-plore-config`); the shelf belongs to its session
  ([`sidebar-and-state.md`](../../apps/y-plore/docs/design/sidebar-and-state.md),
  D5).

## To think about

- One list of favourites for the suite, or one per application? And the shelf,
  which is kept with a session: whose, in Y-View?
- Where a shared list is stored, who writes it, and how the other application
  learns of a change.
- Groups: one level or nested; collapsed in the sidebar; keys of favourites;
  what the start page and quick jump show.
- The toolbar: which application, which favourites (all, a group), icons or
  names, and what it costs in height and memory.
