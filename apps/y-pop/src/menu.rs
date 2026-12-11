//! The native `HMENU` popup, built straight from the `ConfigTree` — icons
//! (`MIIM_BITMAP`/owner-drawn, depending on theme) and, per `<y-pop
//! theme="...">`, owner-draw colour/background theming via
//! `y_core::menu::PopupMenu::themed`. No `MenuLayout` indirection yet. See
//! `docs/design/menu.md`'s phased roadmap: this exists to prove the tree,
//! tray icons, hotkeys and launcher work end to end before the overlay
//! renderer is built on top of a shared `MenuLayout` step.
//!
//! # Dropped results
//!
//! Adding an item to a menu fails only when Windows has run out of menu
//! handles. The menu is then shorter, which is better than none, so the
//! results of `add_*` and `append_*` are dropped in this file; likewise an
//! icon that cannot be attached leaves its item without one.
//!
//! # Theme
//!
//! [`y_pop::skins::resolve_design`] turns the config's `Theme` into
//! `Option<MenuDesign>` — `None` for `Theme::Native` (plain OS chrome,
//! `PopupMenu::new()`), `Some` for `Default`/`Flat`/`Dark`/`Auto`
//! (owner-drawn, `PopupMenu::themed`). Resolved once per popup open, in
//! [`build`], and carried on [`Session`] from there so every submenu —
//! built up front in [`append_children`] or lazily in
//! [`on_init_menu_popup`] — themes consistently with the root. The skin
//! tables and the resolution logic itself live in `crate::skins`, not here
//! — see that module's own doc comment.
//!
//! # Icons
//!
//! A menu wants a bitmap (`hbmpItem`), not an icon — [`y_core::icon::Icon::
//! to_bitmap`] does that conversion, and [`Session`] is what keeps the
//! resulting [`y_core::icon::Bitmap`]s alive: Windows does not free a
//! custom `hbmpItem` when the item or menu holding it is destroyed, so
//! something has to own them for exactly as long as the popup is open, and
//! stop owning them (dropping, and so destroying, every one) the moment it
//! closes — the same lifetime `Session`'s browse bookkeeping already has,
//! which is why they live together. [`resolve_icon`] is `node.icon` if the
//! config gave one, else — for an `App` only — the icon its own `exe`
//! carries; nothing else gets a default. A leaf item's icon is set by
//! command id (it already has one); a submenu's (a `Group`, or a browsed
//! subfolder) has no command id — the value doubling as one in
//! `AppendMenuW`'s `MF_POPUP` call is its submenu's own handle — so that
//! one is set by position instead, immediately after the item is added.
//!
//! # Folder browsing is lazy, per submenu
//!
//! [`build`] does *not* list a `browse="true"` folder — it creates an empty
//! submenu for it and records the mapping in the returned [`Session`].
//! Listing happens in [`on_init_menu_popup`], called from `main`'s
//! `WM_INITMENUPOPUP` handler the moment Windows is about to show that
//! specific submenu — not when the popup containing it first opens, and not
//! for a submenu the user never navigates into at all. This is PortAL's own
//! trick (`menu.cpp`'s `OnInitMenuPopup`/`HandleSubDirectory`, confirmed by
//! reading them), not a guess: a group with several browsable folders would
//! otherwise list every one of them — network share, removable disk,
//! whatever's slow, all of it — just to open the group at all.
//!
//! `WM_INITMENUPOPUP` arrives while `PopupMenu::track` is still blocked on
//! the stack (`TrackPopupMenu` runs its own nested message loop, and that
//! loop dispatches messages for our window like any other — the same fact
//! the async-icon-refresh design in `docs/design/menu.md` already leans on).
//! That reentrant call needs to reach the same [`Session`] the blocked call
//! built, so it lives in `YPop::session`, not a local in `YPop::show_menu` —
//! see that method.
//!
//! # Tooltips
//!
//! A native menu has no per-item window to hang a tooltip control off, so
//! `main` watches `WM_MENUSELECT` instead: [`tooltip_for`] turns what it
//! names into the item's `tooltip=` text and on-screen rectangle (recorded
//! in [`Session`] as items are appended), and `crate::tooltip` shows it after
//! a hover delay. Only tree nodes have tooltips — files `browse` discovers
//! don't, there being no config to write one in.
//!
//! # Two id spaces, one command range each
//!
//! A selection out of the tree (`app`, `about`, `quit`) uses
//! `IDM_FIRST + NodeId`, same as before. A selection out of a *browsed*
//! folder has no `NodeId` — the file was never in `y-pop.xml` — so it gets
//! an id from a separate range starting at [`DISCOVERED_ID_BASE`], far
//! above anything a real config tree will ever have that many nodes to
//! reach. [`Session::discovered`] maps that id straight to a ready-to-launch
//! [`App`], built once, right when the folder is listed, from the *browse*
//! node's own `shell`/`elevate` — a browsed PDF opened via `ShellExecuteExW`
//! needs that inherited, not defaulted, the same as PortAL's
//! `prog->options = p_menu->options` on every discovered file.

use std::collections::HashMap;
use std::sync::Arc;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::UI::WindowsAndMessaging::HMENU;
use windows::core::Result;

use y_core::icon::{Bitmap, Icon, IconCache, StockIcon};
use y_core::ids::IDM_FIRST;
use y_core::menu::{self, MenuDesign, MenuSelect, PopupMenu};

use y_pop::{config, ipc};

use y_pop::model::{
    App, Browse, ConfigTree, Defaults, EventMask, NodeData, NodeId, NodeKind, OpenFolder,
    TrayExtras,
};

use y_pop::skins::resolve_design;

/// First id handed to a discovered (browsed) file — see the module doc.
const DISCOVERED_ID_BASE: u32 = 1_000_000;

/// Command ids of the entries a right click adds ([`build_with`]): just
/// below the discovered files', far above any node's `IDM_FIRST + index`.
const EXTRA_SEARCH: u32 = DISCOVERED_ID_BASE - 7;
const EXTRA_SETTINGS: u32 = DISCOVERED_ID_BASE - 6;
const EXTRA_EDIT_CONFIG: u32 = DISCOVERED_ID_BASE - 5;
const EXTRA_RELOAD: u32 = DISCOVERED_ID_BASE - 4;
const EXTRA_STARTUP: u32 = DISCOVERED_ID_BASE - 3;
const EXTRA_ABOUT: u32 = DISCOVERED_ID_BASE - 2;
const EXTRA_QUIT: u32 = DISCOVERED_ID_BASE - 1;

/// One of the built-in entries of a tray icon's right-click menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Extra {
    Search,
    /// In the **Configuration** submenu.
    Settings,
    /// In the **Configuration** submenu.
    EditConfig,
    /// In the **Configuration** submenu.
    Reload,
    /// In the **Configuration** submenu: toggles the `Run` registration.
    Startup,
    About,
    Quit,
}

/// Extra runtime state for one open popup — the parts a `ConfigTree` alone
/// can't answer, because they only exist once a `browse` folder is actually
/// listed, or an icon actually loaded. Built alongside the [`PopupMenu`] in
/// [`build`], consulted (and grown) by [`on_init_menu_popup`] while the
/// popup is open, and dropped once it closes — none of it needs to, or
/// should, outlive one open.
pub struct Session {
    /// Raw submenu handle (as `usize`, since `HMENU` isn't `Hash`) → what to
    /// list in it, once asked.
    pending: HashMap<usize, PendingFolder>,
    discovered: HashMap<u32, App>,
    next_discovered_id: u32,
    icons: IconCache,
    /// Every bitmap handed to a menu item's `hbmpItem` this open — see the
    /// module doc's "Icons" section for why these live exactly as long as
    /// `Session` does and no longer.
    bitmaps: Vec<Bitmap>,
    /// Resolved once in [`build`] — see the module doc's "Theme" section.
    /// Every submenu, whether built up front by [`append_children`] or
    /// lazily by [`on_init_menu_popup`], reads this rather than re-resolving
    /// [`Theme`] itself, so a whole popup always themes consistently.
    design: Option<MenuDesign>,
    /// Every item that has a `tooltip=` — see the module doc's "Tooltips"
    /// section. Only items that have one are recorded, so a config without
    /// tooltips costs nothing here.
    tips: HashMap<TipKey, Arc<str>>,
}

/// How `WM_MENUSELECT` names an item: a leaf by command id, a submenu item
/// by its position in its parent (it has no command id).
#[derive(PartialEq, Eq, Hash)]
enum TipKey {
    Command(u32),
    Submenu(usize, u32),
}

/// A tooltip to show: its text and the on-screen rectangle of the row it
/// belongs to.
pub struct Tip {
    pub text: Arc<str>,
    pub row: RECT,
}

struct PendingFolder {
    dir: String,
    browse: Browse,
    /// Inherited by every file (and, recursively, every subfolder) this
    /// folder turns out to contain — see the module doc's second section.
    shell: Option<bool>,
    elevate: bool,
    /// This folder's own distance from the browse app's root — `0` for the
    /// root itself. Threaded through to [`y_pop::browse::list`] so it can
    /// tell whether *its* children have room left under `browse.depth` to
    /// become their own submenus, or have reached the deepest allowed level
    /// and should be flattened instead — see `Browse::depth`. `u8`, matching
    /// `Browse::depth` itself: `level` only ever climbs one past a config's
    /// own (already `MAX_DEPTH`-clamped) `depth`, so it never comes close to
    /// wrapping.
    level: u8,
}

impl Session {
    pub(crate) fn new() -> Self {
        Self::with_design(None)
    }

    fn with_design(design: Option<MenuDesign>) -> Self {
        Self {
            pending: HashMap::new(),
            discovered: HashMap::new(),
            next_discovered_id: DISCOVERED_ID_BASE,
            icons: IconCache::new(),
            bitmaps: Vec::new(),
            design,
            tips: HashMap::new(),
        }
    }

    /// The design this popup is painted with — `None` for `theme="native"`.
    /// A tooltip borrows its colours from it.
    pub fn design(&self) -> Option<MenuDesign> {
        self.design
    }

    fn add_tip(&mut self, key: TipKey, node: &NodeData) {
        if let Some(text) = &node.tooltip {
            self.tips.insert(key, Arc::clone(text));
        }
    }

    fn next_discovered_id(&mut self) -> u32 {
        let id = self.next_discovered_id;
        self.next_discovered_id += 1;
        id
    }

    /// Converts `icon` to a bitmap and remembers it (see the module doc's
    /// "Icons" section for why), then hands the raw handle to `set` to
    /// actually attach it — by command id or by position, whichever the
    /// caller's item needs. A no-op, not an error, if `icon` is `None` or
    /// the conversion fails: a menu item with no icon is a normal item, not
    /// a broken one.
    fn attach_icon(&mut self, icon: Option<Icon>, set: impl FnOnce(HBITMAP) -> Result<()>) {
        let Some(icon) = icon else { return };
        let Some(bitmap) = icon.to_bitmap(menu::ICON_SIZE) else {
            return;
        };
        let _ = set(bitmap.handle());
        self.bitmaps.push(bitmap);
    }
}

/// `node.icon` if the config gave one (a file, or a built-in `@name` — see
/// `y_pop::internal_icons`), else a default depending on kind:
/// the generic folder icon for a `Group` (PortAL's own default — confirmed
/// against a screenshot of PortAL's stock menu, not assumed — every
/// submenu shows a folder unless its config gives it something else), the
/// icon its own `exe` carries for an `App`, a shell stock icon for `About`
/// (info), `Quit` (red cross) and `Settings` (cog) — a divergence from
/// PortAL, which left those bare; `icon=` on the node still overrides, and
/// `icon="@app"` on a Store app asks for its own logo. A titled `Separator`
/// gets none.
pub(crate) fn resolve_icon(icons: &mut IconCache, node: &NodeData) -> Option<Icon> {
    if let Some(internal) = node
        .icon
        .as_ref()
        .and_then(|source| y_pop::internal_icons::find(&source.path))
    {
        return internal.load(icons);
    }
    // `@app` is the Store app's own logo; on anything else it is as if no
    // icon had been given.
    let given = node.icon.as_ref().filter(|source| !source.is_app_logo());
    if let Some(source) = given {
        return icons.for_file(&source.path, source.index);
    }
    match &node.kind {
        NodeKind::App(app) if node.icon.is_some() && app.app_id.is_some() => {
            icons.for_store_app(app.app_id.as_deref()?)
        }
        NodeKind::Group => icons.for_directory(),
        // A browse app's own "exe" names a folder, not a file — the
        // generic folder icon, not whatever `for_file` would guess from a
        // directory name that happens to contain a '.'.
        NodeKind::App(app) if app.browse.is_some() => icons.for_directory(),
        NodeKind::App(app) => icons.for_file(app.exe.as_deref()?, None),
        NodeKind::About => icons.for_stock(StockIcon::Info),
        NodeKind::Quit => icons.for_stock(StockIcon::Delete),
        NodeKind::Settings => icons.for_stock(StockIcon::Settings),
        _ => None,
    }
}

/// The right-aligned shortcut hint for `node`'s own menu row — `None` if
/// `show-shortcuts` (this node's own override, else [`Defaults::
/// show_shortcuts`]) is off, or the node has no hotkey to show at all.
/// Applies to any node kind, not just a leaf `App` — a `<group>` (or
/// `browse` folder) opened by its own `<hotkey>` gets a shortcut column too,
/// matching PortAL's own `MENU_SUB | MENU_SHOWSC` measure-time check
/// (`menu.cpp::OnMeasureItem`, confirmed by reading it). Only the first
/// hotkey is shown for a node bound to more than one — `y-pop.xml` in
/// practice never gives one node two (PortAL's own config didn't either),
/// and there is no natural way to show more than one hint in one column
/// anyway.
pub(crate) fn shortcut_text(defaults: &Defaults, node: &NodeData) -> Option<String> {
    if !node.show_shortcut.unwrap_or(defaults.show_shortcuts) {
        return None;
    }
    node.hotkeys
        .first()
        .map(|binding| binding.hotkey.to_string())
}

/// What a native menu's `track()` result turned out to mean.
pub enum Selection {
    /// A real node — walk `ConfigTree` from here, same as before browsing
    /// existed.
    Node(NodeId),
    /// A file discovered while browsing — nothing to look up, launch it.
    Launch(App),
    /// A built-in entry of the right-click menu.
    Extra(Extra),
}

/// Recovers what a native menu's `track()` returned, checking `session`'s
/// discovered files first (their ids are unambiguous — see the module doc —
/// so this never mistakes one for a stale/foreign command id and vice
/// versa). `None` for an id neither space recognises, which should not
/// happen for a selection this popup itself produced, but a stray
/// `WM_COMMAND` from somewhere else is exactly the case worth failing
/// softly on rather than panicking.
pub fn resolve_selection(id: u32, session: &mut Session) -> Option<Selection> {
    match id {
        EXTRA_SEARCH => return Some(Selection::Extra(Extra::Search)),
        EXTRA_SETTINGS => return Some(Selection::Extra(Extra::Settings)),
        EXTRA_EDIT_CONFIG => return Some(Selection::Extra(Extra::EditConfig)),
        EXTRA_RELOAD => return Some(Selection::Extra(Extra::Reload)),
        EXTRA_STARTUP => return Some(Selection::Extra(Extra::Startup)),
        EXTRA_ABOUT => return Some(Selection::Extra(Extra::About)),
        EXTRA_QUIT => return Some(Selection::Extra(Extra::Quit)),
        _ => {}
    }
    if let Some(app) = session.discovered.remove(&id) {
        return Some(Selection::Launch(app));
    }
    id.checked_sub(IDM_FIRST)
        .map(NodeId::from_u32)
        .map(Selection::Node)
}

/// A key press that walks an open tray menu toward an item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// Highlight the next item.
    Down,
    /// Open the highlighted submenu (which highlights its first item).
    Right,
}

/// Where **Reveal in menu** goes: the tray icon whose menu holds `node`, and
/// the keys that walk that menu down to it (task 5.6). `None` for what no tray
/// menu reaches.
///
/// `TrackPopupMenu` cannot preselect a row, but a menu answers the keyboard:
/// the first `Down` highlights the first item, `Right` opens a submenu and
/// highlights its first item. So the steps are, for each level, `Down` once for
/// each item above the target, then `Right` to go in. They are plain counting,
/// so they hold only while the menu is what [`build_with`] makes: separators
/// are skipped by the keyboard (a titled one in a native menu is a greyed item,
/// which is not), and breaks add nothing.
pub fn reveal_steps(tree: &ConfigTree, node: NodeId) -> Option<(NodeId, Vec<Step>)> {
    let path = tree.path_to(node)?;
    let themed = resolve_design(tree.defaults.theme, tree.defaults.theme_overrides).is_some();

    let mut steps = Vec::new();
    for (depth, pair) in path.windows(2).enumerate() {
        let [parent, child] = [pair[0], pair[1]];
        let above = tree
            .children(parent)
            .take_while(|&sibling| sibling != child)
            .filter(|&sibling| match tree.node(sibling).kind {
                NodeKind::Break => false,
                NodeKind::Separator => !themed && !tree.node(sibling).name.is_empty(),
                _ => true,
            })
            .count();
        // Nothing is highlighted yet in the first menu: one more to get on it.
        let downs = above + usize::from(depth == 0);
        steps.extend(std::iter::repeat_n(Step::Down, downs));
        if depth + 2 < path.len() {
            steps.push(Step::Right);
        }
    }
    Some((path[0], steps))
}

/// Builds a popup for `group`'s children, with nothing added — what the
/// tests that are not about the right-click menu build.
#[cfg(test)]
pub fn build(tree: &ConfigTree, group: NodeId) -> (PopupMenu, Session) {
    build_with(tree, Some(group), None)
}

/// [`build`], for a tray icon's right click: `group`'s children (none, for an
/// icon that is not a group) followed by `extras` — **Open Search**, **About**
/// and **Quit**, whichever [`ConfigTree::tray_extras`] says are wanted — set
/// apart by a rule when there is anything above them.
pub fn build_with(
    tree: &ConfigTree,
    group: Option<NodeId>,
    extras: Option<TrayExtras>,
) -> (PopupMenu, Session) {
    let design = resolve_design(tree.defaults.theme, tree.defaults.theme_overrides);
    let mut menu = PopupMenu::new_maybe_themed(design).expect("CreatePopupMenu");
    let mut session = Session::with_design(design);
    if let Some(group) = group {
        append_children(tree, group, &mut menu, &mut session);
    }
    if let Some(extras) = extras {
        append_extras(tree, extras, &mut menu, &mut session);
    }
    (menu, session)
}

fn append_extras(
    tree: &ConfigTree,
    extras: TrayExtras,
    menu: &mut PopupMenu,
    session: &mut Session,
) {
    if !(extras.search || extras.configuration || extras.about || extras.quit) {
        return;
    }
    if menu.item_count() > 0 {
        let _ = menu.add_titled_separator("");
    }

    fn add(
        menu: &mut PopupMenu,
        session: &mut Session,
        id: u32,
        label: &str,
        stock: StockIcon,
        shortcut: Option<&str>,
    ) {
        let icon = session.icons.for_stock(stock);
        let _ = menu.add_item_with_shortcut(id, label, shortcut);
        session.attach_icon(icon, |bitmap| menu.set_item_icon(id, bitmap));
    }
    if extras.search {
        // The hotkey that opens it, as any other entry shows its own.
        let hotkey = tree
            .search_hotkey()
            .filter(|_| tree.defaults.show_shortcuts)
            .map(|(_, binding)| binding.hotkey.to_string());
        add(
            menu,
            session,
            EXTRA_SEARCH,
            "Open Search",
            StockIcon::Find,
            hotkey.as_deref(),
        );
    }
    if extras.configuration {
        append_configuration(menu, session);
    }
    if extras.about {
        add(menu, session, EXTRA_ABOUT, "About", StockIcon::Info, None);
    }
    if extras.quit {
        add(menu, session, EXTRA_QUIT, "Quit", StockIcon::Delete, None);
    }
}

/// The **Configuration** submenu every Ypo-Lite app has in the same place:
/// *Settings…*, *Edit y-pop.xml*, *Reload configuration*, then *Start with
/// Windows*, set apart by a rule.
fn append_configuration(menu: &mut PopupMenu, session: &mut Session) {
    let Ok(submenu) = PopupMenu::new_maybe_themed(session.design) else {
        return;
    };
    let file = config::path().file_name().map_or_else(
        || "y-pop.xml".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let _ = submenu.add_item(EXTRA_SETTINGS, "Settings…");
    let _ = submenu.add_item(EXTRA_EDIT_CONFIG, &format!("Edit {file}"));
    let _ = submenu.add_item(EXTRA_RELOAD, "Reload configuration");
    let _ = submenu.add_separator();
    let startup = y_core::startup::is_enabled(ipc::STARTUP_NAME);
    let _ = submenu.add_check_item(EXTRA_STARTUP, "Start with Windows", startup);

    let icon = session.icons.for_stock(StockIcon::Settings);
    let _ = menu.add_submenu("Configuration", submenu);
    let position = menu.item_count().saturating_sub(1);
    session.attach_icon(icon, |bitmap| {
        menu.set_item_icon_by_position(position, bitmap)
    });
}

fn append_children(tree: &ConfigTree, parent: NodeId, menu: &mut PopupMenu, session: &mut Session) {
    for child in tree.children(parent) {
        let node = tree.node(child);

        match &node.kind {
            NodeKind::Group => {
                let mut submenu =
                    PopupMenu::new_maybe_themed(session.design).expect("CreatePopupMenu");
                append_children(tree, child, &mut submenu, session);

                let icon = resolve_icon(&mut session.icons, node);
                let shortcut = shortcut_text(&tree.defaults, node);
                let _ = menu.add_submenu_with_shortcut(&node.name, submenu, shortcut.as_deref());
                let position = menu.item_count().saturating_sub(1);
                session.add_tip(TipKey::Submenu(menu.handle().0 as usize, position), node);
                session.attach_icon(icon, |bitmap| {
                    menu.set_item_icon_by_position(position, bitmap)
                });
            }
            NodeKind::App(app) if app.browse.is_some() => {
                let submenu = PopupMenu::new_maybe_themed(session.design).expect("CreatePopupMenu");
                session.pending.insert(
                    submenu.handle().0 as usize,
                    PendingFolder {
                        dir: app.exe.as_deref().unwrap_or_default().to_owned(),
                        browse: app.browse.clone().expect("checked by this arm's guard"),
                        shell: app.shell,
                        elevate: app.elevate,
                        level: 0,
                    },
                );

                let icon = resolve_icon(&mut session.icons, node);
                let shortcut = shortcut_text(&tree.defaults, node);
                let _ = menu.add_submenu_with_shortcut(&node.name, submenu, shortcut.as_deref());
                let position = menu.item_count().saturating_sub(1);
                session.add_tip(TipKey::Submenu(menu.handle().0 as usize, position), node);
                session.attach_icon(icon, |bitmap| {
                    menu.set_item_icon_by_position(position, bitmap)
                });
            }
            // Draws as a thin rule when untitled, its own title text when
            // titled — themed or not, `add_titled_separator` picks the
            // right rendering for each (see the module doc's "Theme"
            // section and `y_core::menu::PopupMenu::add_titled_separator`).
            NodeKind::Separator => {
                let _ = menu.add_titled_separator(&node.name);
            }
            // Appends nothing of its own — arms `menu`'s next append (the
            // following sibling, or nothing at all if this was the last
            // child) to start a new column. See `NodeKind::Break`'s own doc
            // comment and `y_core::menu::PopupMenu::add_break`.
            NodeKind::Break => menu.add_break(),
            NodeKind::App(_) | NodeKind::About | NodeKind::Quit | NodeKind::Settings => {
                let id = IDM_FIRST + child.as_u32();
                let icon = resolve_icon(&mut session.icons, node);
                let shortcut = shortcut_text(&tree.defaults, node);
                let _ = menu.add_item_with_shortcut(id, &node.name, shortcut.as_deref());
                session.add_tip(TipKey::Command(id), node);
                session.attach_icon(icon, |bitmap| menu.set_item_icon(id, bitmap));
            }
        }
    }
}

/// The tooltip for what `WM_MENUSELECT` just highlighted, if that item has
/// one and is on screen. Items listed by `browse` never do.
pub fn tooltip_for(session: &Session, select: MenuSelect) -> Option<Tip> {
    let (key, menu, position) = match select {
        MenuSelect::Command { menu, id } => {
            (TipKey::Command(id), menu, menu::position_of(menu, id)?)
        }
        MenuSelect::Submenu { menu, position } => {
            (TipKey::Submenu(menu.0 as usize, position), menu, position)
        }
        MenuSelect::Closed | MenuSelect::Other => return None,
    };
    let text = Arc::clone(session.tips.get(&key)?);
    let row = menu::item_rect(menu, position)?;
    Some(Tip { text, row })
}

/// Populates `hmenu` the moment it is about to be shown — call from `main`'s
/// `WM_INITMENUPOPUP` handler with the message's `wParam` cast to an
/// `HMENU`. A no-op for a handle not in `session`'s pending table: every
/// ordinary submenu already has its items from [`append_children`], and a
/// `browse` submenu already listed once (Windows can send
/// `WM_INITMENUPOPUP` again for a menu the user is merely revisiting with
/// the keyboard) is removed from that table the first time, so a repeat
/// call finds nothing to do and leaves what's already there alone.
pub fn on_init_menu_popup(session: &mut Session, hmenu: HMENU) {
    let Some(pending) = session.pending.remove(&(hmenu.0 as usize)) else {
        return;
    };

    // `open-folder="all"`: every real submenu — this one included — gets an
    // extra entry up front to open the folder it lists directly, set apart
    // from the listing itself by a separator. Every `pending` this function
    // is ever called for is, by construction, a real submenu (a folder shown
    // flattened per `Browse::depth` never gets registered as one — see the
    // branch below), so this check needs no level comparison of its own.
    if pending.browse.open_folder == OpenFolder::All {
        let id = session.next_discovered_id();
        let _ = menu::append_item(hmenu, id, "Open folder", session.design);
        session.discovered.insert(id, open_folder_app(&pending.dir));
        let _ = menu::append_separator(hmenu, session.design);
    }

    let entries = y_pop::browse::list(&pending.dir, &pending.browse, pending.level);
    if entries.is_empty() {
        let _ = menu::append_disabled_item(hmenu, "(empty)", session.design);
        return;
    }

    for entry in entries {
        // A file called "R&D" is not a menu mnemonic.
        let label = entry.name.replace('&', "&&");
        if entry.is_dir {
            let icon = session.icons.for_directory();
            if entry.browsable {
                let Ok(submenu) = menu::append_submenu(hmenu, &label, session.design) else {
                    continue;
                };
                let position = menu::item_count(hmenu).saturating_sub(1);
                session.attach_icon(icon, |bitmap| {
                    menu::set_item_icon_by_position(hmenu, position, bitmap)
                });

                session.pending.insert(
                    submenu.0 as usize,
                    PendingFolder {
                        dir: entry.path,
                        browse: pending.browse.clone(),
                        shell: pending.shell,
                        elevate: pending.elevate,
                        level: pending.level + 1,
                    },
                );
            } else {
                // Reached `Browse::depth` — shown flattened: a plain item,
                // no submenu, that opens the folder itself instead of
                // listing further.
                let id = session.next_discovered_id();
                let _ = menu::append_item(hmenu, id, &label, session.design);
                session.attach_icon(icon, |bitmap| menu::set_item_icon(hmenu, id, bitmap));
                session.discovered.insert(id, open_folder_app(&entry.path));
            }
        } else {
            let icon = session.icons.for_file(&entry.path, None);
            let id = session.next_discovered_id();
            let _ = menu::append_item(hmenu, id, &label, session.design);
            session.attach_icon(icon, |bitmap| menu::set_item_icon(hmenu, id, bitmap));

            session.discovered.insert(
                id,
                App {
                    exe: Some(Arc::from(entry.path.as_str())),
                    app_id: None,
                    param: None,
                    path: None,
                    shell: pending.shell,
                    elevate: pending.elevate,
                    events: EventMask::default(),
                    browse: None,
                },
            );
        }
    }
}

/// An `App` that opens `dir` itself — via `ShellExecuteExW`'s default
/// "open" verb on a directory, which is Explorer, the same way double-
/// clicking a folder there does — for a flattened max-depth folder item or
/// an `open-folder="all"` entry. Always `shell: true`: `CreateProcessW`
/// can't launch a directory at all, so this can't inherit the browse node's
/// own (possibly `false`) `shell` the way a discovered *file* does. Always
/// `elevate: false` too, deliberately not inherited either — opening a
/// folder in Explorer never needs elevation, and eagerly asking for it here
/// would be a UAC prompt for something that doesn't need one.
fn open_folder_app(dir: &str) -> App {
    App::open_folder(dir)
}

// `on_init_menu_popup` above uses `y_core::menu::append_item`/
// `append_disabled_item`/`append_submenu` directly rather than
// `PopupMenu`'s own methods: the submenu being populated there was already
// handed to its parent through `PopupMenu::add_submenu`, which *moves* the
// wrapper in — by the time `WM_INITMENUPOPUP` names that submenu's handle,
// no `&mut PopupMenu` for it exists anywhere to add through, only the raw
// `HMENU` the message carries. Safe to build on regardless: Windows
// destroys a submenu with whatever parent menu owns it, recursively, so
// anything appended here is still cleaned up correctly (owner-drawn items'
// `ItemData` included — see `y_core::menu`'s module doc) when the root
// `PopupMenu` (the one thing that actually owns a `Drop` impl) is dropped.
// `session.design` is threaded through so a browsed folder's own rows theme
// the same as the rest of the popup — see this module's "Theme" section.

/// These exercise the real thing: `CreatePopupMenu`/`AppendMenuW` and the
/// `HMENU` round trip through a `usize`, not a mock of them — nothing here
/// shows a window or touches input, so it's exactly as safe to run
/// unattended as any other unit test. What it can't reach is whether
/// `WM_INITMENUPOPUP` actually arrives at `main`'s handler in a live popup —
/// that's Win32 message delivery, outside what a unit test can drive; this
/// suite exists to rule everything *else* out first.
#[cfg(test)]
mod tests;
