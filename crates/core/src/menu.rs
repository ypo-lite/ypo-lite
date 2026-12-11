//! RAII wrapper around a Win32 popup menu, plain or owner-drawn (themed).
//!
//! # Owner-draw theming
//!
//! [`PopupMenu::new`] behaves exactly as before: plain `MF_STRING` items,
//! native colours, `hbmpItem` for icons — the shape every tray/context menu
//! in the workspace still wants. [`PopupMenu::themed`] instead builds every
//! item `MFT_OWNERDRAW`, which hands *all* painting to this process via
//! `WM_MEASUREITEM`/`WM_DRAWITEM` — [`paint::handle_measure_item`]/
//! [`paint::handle_draw_item`], which the owner window's message loop must
//! forward both messages to (see their own doc comments for the exact call
//! shape, and [`paint`]'s own module doc for how the two nested rects it
//! draws relate to [`MenuDesign`]'s fields). `y-pop`'s themed native backend
//! (`docs/design/menu.md`'s roadmap step 5) is the motivating, and so far
//! only, caller.
//!
//! Once `MFT_OWNERDRAW` is set on an item, two things Windows otherwise does
//! for free stop happening, which is why this module (and its [`paint`]
//! submodule) look the way they do:
//!
//! - **`dwTypeData` (the item's text) is no longer text at all** — per
//!   `AppendMenuW`'s own documented behaviour, `lpNewItem`/`dwItemData`
//!   becomes an application-defined value instead, read back in
//!   `MEASUREITEMSTRUCT`/`DRAWITEMSTRUCT::itemData`. So a themed item's text
//!   (and everything else it needs to paint itself: separator/submenu kind,
//!   its slice of the palette) is boxed into an `ItemData` up front and
//!   that value used *as* `dwItemData` — one `AppendMenuW` call still
//!   creates the item, same as the unthemed path, just with different
//!   flags and a pointer instead of a string in the same argument slot.
//! - **`hbmpItem` (`MIIM_BITMAP`) is no longer auto-painted** — an
//!   owner-drawn item's entire `rcItem`, icon included, is this process's
//!   job to fill in `WM_DRAWITEM`. Rather than plumb a second, themed-only
//!   icon-attachment API through every caller, [`set_item_icon`]/
//!   [`set_item_icon_by_position`] (and the `PopupMenu` methods wrapping
//!   them) stay exactly as they were and detect the difference themselves:
//!   check the item's own `fType` for `MFT_OWNERDRAW` and, if set, write the
//!   bitmap into that item's already-boxed `ItemData` instead of
//!   `hbmpItem`. Every existing call site (`apps/y-pop/src/menu.rs`'s
//!   `resolve_icon`/`attach_icon`) needed no change at all for this.
//!
//! `ItemData` is never freed by hand — [`PopupMenu::drop`] walks the whole
//! menu tree (recursing through every submenu `DestroyMenu` would also
//! reach) reclaiming each item's `dwItemData` right before destroying the
//! `HMENU`s themselves. Walking the live tree at drop time, rather than
//! tracking `Box<ItemData>` ownership through `add_submenu`'s handle move,
//! is what keeps this correct regardless of how a submenu was populated —
//! including a `browse` folder's items, appended straight to a raw `HMENU`
//! from `WM_INITMENUPOPUP` (see [`append_item`]/[`append_submenu`]) with no
//! `PopupMenu` wrapper in the loop to have tracked them otherwise.
//!
//! # Module layout
//!
//! This file owns the `PopupMenu` RAII wrapper, its `ItemData` shape
//! (the look itself, [`MenuDesign`], is in `design.rs`), and everything that constructs or tears down an `HMENU`/
//! `ItemData` pair. Actually *painting* one — the `WM_MEASUREITEM`/
//! `WM_DRAWITEM` handlers and the GDI calls under them — lives in
//! [`paint`], a separate file: building a menu and rendering one are
//! different enough concerns (construction/lifetime vs. per-pixel drawing)
//! that keeping them apart is worth the small cost of `ItemData`/
//! `ItemKind` needing to be visible to both — plain private items still
//! reach `paint` for free, since it's a child module of this one.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, HBITMAP};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetMenuInfo, GetMenuItemCount, GetMenuItemID,
    GetMenuItemInfoW, GetMenuItemRect, HMENU, MENU_ITEM_FLAGS, MENUINFO, MENUITEMINFOW, MF_CHECKED,
    MF_DISABLED, MF_GRAYED, MF_MENUBREAK, MF_OWNERDRAW, MF_POPUP, MF_SEPARATOR, MF_STRING,
    MFS_DISABLED, MFS_HILITE, MFT_OWNERDRAW, MIIM_BITMAP, MIIM_DATA, MIIM_FTYPE, MIIM_STATE,
    MIIM_SUBMENU, MIM_BACKGROUND, PostMessageW, SetForegroundWindow, SetMenuInfo, SetMenuItemInfoW,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TPM_TOPALIGN,
    TRACK_POPUP_MENU_FLAGS, TrackPopupMenu, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR, Result};

use std::cell::Cell;

use crate::color::Color;

mod design;
pub mod paint;
pub use design::{
    Border, ColorPair, EdgeRule, Fill, Gradient, GradientDirection, MenuDesign, SeparatorSpan,
};
pub use paint::{ICON_SIZE, handle_draw_item, handle_measure_item};
pub mod preview;

/// The mnemonic of a label — `P&ageant` is `a`, `&&` is a literal ampersand
/// and not one — lowercased for comparison.
fn mnemonic(text: &[u16]) -> Option<char> {
    let mut units = text.iter().copied();
    while let Some(unit) = units.next() {
        if unit == b'&' as u16 {
            let next = units.next()?;
            if next != b'&' as u16 {
                return char::from_u32(next as u32)?.to_lowercase().next();
            }
        }
    }
    None
}

/// `text` as it reads once the mnemonic markers are taken out (`P&ageant` →
/// `Pageant`, `R&&D` → `R&D`) — what [`paint::handle_measure_item`] must
/// measure, since `DrawText` will not draw the markers either.
fn without_mnemonic_markers(text: &[u16]) -> Vec<u16> {
    let mut plain = Vec::with_capacity(text.len());
    let mut units = text.iter().copied();
    while let Some(unit) = units.next() {
        if unit == b'&' as u16 {
            match units.next() {
                Some(next) => plain.push(next),
                None => break,
            }
        } else {
            plain.push(unit);
        }
    }
    plain
}

/// Handles `WM_MENUCHAR` — a key typed while a menu is open that matched no
/// mnemonic as far as Windows can tell. For an owner-drawn (themed) item
/// that is *every* mnemonic: Windows never sees the label (see the module
/// doc), so choosing `P&ageant` by pressing `A` is this function's job.
/// Returns the `LRESULT` to give back, or `None` for a key no item claims
/// (let `DefWindowProc` beep).
///
/// One match is executed straight away; several are cycled through, one per
/// key press, starting after the highlighted item — Windows' own behaviour
/// for duplicate mnemonics. When no item has the key as its `&` mnemonic, the
/// first letter of the labels is matched the same way (PortAL's type-to-select).
pub fn handle_menu_char(wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    const MNC_EXECUTE: isize = 2;
    const MNC_SELECT: isize = 3;

    let typed = char::from_u32((wparam.0 & 0xFFFF) as u32)?
        .to_lowercase()
        .next()?;
    let menu = HMENU(lparam.0 as *mut _);

    // Two tiers, as in PortAL: an item whose mnemonic is the typed key wins
    // outright; only when none has it does the key fall back to the first
    // letter of the labels.
    let mut matches = Vec::new();
    let mut by_initial = Vec::new();
    let mut highlighted = None;
    for index in 0..item_count(menu) {
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_FTYPE | MIIM_DATA | MIIM_STATE;
        if unsafe { GetMenuItemInfoW(menu, index, true, &mut info) }.is_err() {
            continue;
        }
        if info.fState.contains(MFS_HILITE) {
            highlighted = Some(index);
        }
        if !info.fType.contains(MFT_OWNERDRAW)
            || info.dwItemData == 0
            || info.fState.contains(MFS_DISABLED)
        {
            continue;
        }
        // SAFETY: owner-drawn items carry the `ItemData` `append_owner_draw` leaked.
        let data = unsafe { &*(info.dwItemData as *const ItemData) };
        if !matches!(data.kind, ItemKind::Normal) {
            continue;
        }
        if mnemonic(&data.text) == Some(typed) {
            matches.push(index);
        }
        let initial = without_mnemonic_markers(&data.text)
            .first()
            .and_then(|&unit| char::from_u32(unit as u32))
            .and_then(|c| c.to_lowercase().next());
        if initial == Some(typed) {
            by_initial.push(index);
        }
    }

    // A mnemonic executes (one) or cycles (several) like before; an initial
    // letter does the same, so a single match launches and several select.
    if matches.is_empty() {
        matches = by_initial;
    }
    let first = *matches.first()?;
    let (index, action) = match matches.as_slice() {
        [only] => (*only, MNC_EXECUTE),
        several => {
            let after = highlighted.and_then(|h| several.iter().copied().find(|&i| i > h));
            (after.unwrap_or(first), MNC_SELECT)
        }
    };
    Some(LRESULT((action << 16) | index as isize))
}

pub struct PopupMenu {
    handle: HMENU,
    /// Submenus attached with [`PopupMenu::add_submenu`]. Windows destroys
    /// them with the parent, so they must not be destroyed twice — keeping
    /// them here (rather than as live `PopupMenu`s) is what prevents that.
    owned: Vec<HMENU>,
    /// `Some` for a menu built with [`PopupMenu::themed`] — every item this
    /// menu (and any submenu it attaches) appends from here on is
    /// owner-drawn with this design. `None` is the plain, native-rendered
    /// path every other caller in the workspace still uses.
    design: Option<MenuDesign>,
    /// Armed by [`PopupMenu::add_break`], consumed by whichever `add_*` call
    /// appends the next item — see that method's own doc comment. A `Cell`,
    /// not a plain `bool`, so `add_break` (and every `add_*` method that
    /// reads it) can stay `&self` rather than `&mut self`, matching every
    /// other method here except [`PopupMenu::add_submenu`] itself.
    pending_break: Cell<bool>,
}

/// What one owner-drawn item paints itself as — boxed and handed to Windows
/// as `dwItemData` (see the module doc's "Owner-draw theming" section for
/// why that, and not `dwTypeData`, is where an owner-drawn item's text has
/// to live). Private to `menu` (this file and [`paint`] both reach it for
/// free, since `paint` is a child module).
struct ItemData {
    text: Vec<u16>,
    kind: ItemKind,
    design: MenuDesign,
    /// Set later, once an icon is resolved — see [`set_item_icon`]'s doc
    /// comment for why this, and not `hbmpItem`, is where a themed item's
    /// icon ends up.
    bitmap: Option<HBITMAP>,
    /// Whether this item opens a submenu — see [`ItemKind::Normal`]'s doc
    /// comment for why [`paint::draw_normal_item`] needs to know this even
    /// though `kind` itself doesn't distinguish the two.
    submenu: bool,
    /// The right-aligned hint text drawn in [`MenuDesign::disabled_text`]
    /// after the label — PortAL's `sctext` (`menu.cpp`), a formatted hotkey
    /// combination such as `"Win+Y"`, never anything else. `None` for every
    /// item with nothing to show (no hotkey, or `show-shortcuts="false"`),
    /// which is also what an empty string would mean, so callers filter one
    /// out before it gets here rather than this module treating the two
    /// differently.
    shortcut: Option<Vec<u16>>,
}

enum ItemKind {
    /// A leaf command, or a submenu (`MF_POPUP`) — see [`ItemData::
    /// submenu`] for how a submenu item is told apart at draw time.
    /// Windows still draws its own arrow glyph for *any* `MF_POPUP` item
    /// after `WM_DRAWITEM` returns, even one that is `MFT_OWNERDRAW`, in a
    /// fixed system colour — confirmed by reading PortAL's own
    /// `menu.cpp::OnDrawItem`, which paints its own themed arrow and then
    /// calls `ExcludeClipRect` over that same rectangle specifically "in
    /// order to not redraw the system arrow" (their own comment). Skipping
    /// that step (an earlier version of this module did) does *not* avoid
    /// a double arrow, whatever it looks like against a light background —
    /// it just leaves Windows' own fixed-colour arrow as the only one,
    /// which goes invisible against a dark theme's background until the
    /// row is hovered into a lighter highlight. [`paint::draw_normal_item`]
    /// does the same clip-exclusion PortAL does, for the same reason.
    Normal,
    /// An untitled `<separator/>` draws as a thin etched rule, same
    /// `EDGE_ETCHED` groove a plain (non-owner-draw) `MF_SEPARATOR` gets for
    /// free — a titled one draws its `text` centred with the same rule
    /// flanking it on both sides. Both are PortAL's own look
    /// (`menu.cpp::OnDrawItem`'s `MENU_SEP`/`MENU_TITLE` branches, confirmed
    /// by reading them), not a `y-pop` invention — a themed separator still
    /// needs owner-draw only so the row's *background* matches the rest of
    /// a dark-themed popup instead of showing through in whatever colour
    /// Windows would otherwise fill a native separator with.
    Separator,
}

impl PopupMenu {
    pub fn new() -> Result<Self> {
        let handle = unsafe { CreatePopupMenu()? };
        Ok(Self {
            handle,
            owned: Vec::new(),
            design: None,
            pending_break: Cell::new(false),
        })
    }

    /// Like [`PopupMenu::new`], but every item this menu (and every submenu
    /// it goes on to attach) appends is owner-drawn with `colors` — see the
    /// module doc's "Owner-draw theming" section. Also paints the whole
    /// popup's own background with `design.base.back` (see
    /// `set_menu_background`'s doc comment) — required, not cosmetic,
    /// once [`MenuDesign::margin`] leaves a gap around every row that this
    /// row-level painting alone never covers.
    pub fn themed(design: MenuDesign) -> Result<Self> {
        let handle = unsafe { CreatePopupMenu()? };
        set_menu_background(handle, design.base.back);
        Ok(Self {
            handle,
            owned: Vec::new(),
            design: Some(design),
            pending_break: Cell::new(false),
        })
    }

    /// Marks a menu break just before whatever this menu appends next —
    /// Win32's `MF_MENUBREAK`, which starts a new column at that item.
    /// PortAL's own `break="true"` sat on the item *after* which the break
    /// happens; `y-pop.xml`'s `<break/>` instead names the point itself, as
    /// a sibling between two other children (see `y-pop::menu::
    /// append_children`) — so this doesn't append an item of its own, it
    /// only arms the very next `add_*` call, which consumes the flag whether
    /// or not it actually uses it (a `<break/>` with nothing after it — the
    /// last child of its parent — arms a flag nothing ever reads, which is
    /// harmless, same as PortAL's own `break="true"` on a group's last item
    /// having nothing to visibly do).
    pub fn add_break(&self) {
        self.pending_break.set(true);
    }

    /// Whether [`PopupMenu::add_break`] was called since the last item —
    /// consumed (not just read), so a break only ever applies to the one
    /// item right after it.
    fn take_break(&self) -> bool {
        self.pending_break.take()
    }

    /// [`PopupMenu::new`] or [`PopupMenu::themed`] depending on whether a
    /// palette is in play — the shape every submenu-constructing call site
    /// in `apps/y-pop/src/menu.rs` actually wants: build every level of the tree
    /// the same way, themed or not, without an `if` at each one.
    pub fn new_maybe_themed(design: Option<MenuDesign>) -> Result<Self> {
        match design {
            Some(design) => Self::themed(design),
            None => Self::new(),
        }
    }

    pub fn add_item(&self, id: u32, text: &str) -> Result<()> {
        self.add_item_with_shortcut(id, text, None)
    }

    /// Like [`PopupMenu::add_item`], with a right-aligned shortcut hint
    /// (`"Win+Y"`, already formatted — see [`Hotkey`](crate::hotkey::Hotkey)'s own
    /// `Display` impl, which already matches PortAL's `getHotkeyText`
    /// formatting) drawn after the label. `None` (or an empty string) draws
    /// exactly as [`PopupMenu::add_item`] does — a separate method rather
    /// than a plain extra parameter on it, so the many callers with no
    /// shortcut to show (`y-term`, `y-snap`, `skeleton`, this module's own
    /// tests) needed no change. On the native (unthemed) path this is a
    /// `"{text}\t{shortcut}"` composed once, up front — Win32 already
    /// right-aligns anything after a menu item's `\t` as an accelerator
    /// hint for free; only the owner-draw path needs [`paint`] to draw one
    /// itself.
    pub fn add_item_with_shortcut(
        &self,
        id: u32,
        text: &str,
        shortcut: Option<&str>,
    ) -> Result<()> {
        match self.design {
            Some(design) => append_owner_draw(
                self.handle,
                NewItem {
                    id: id as usize,
                    disabled: false,
                    submenu: false,
                    text,
                    shortcut,
                    kind: ItemKind::Normal,
                    menu_break: self.take_break(),
                },
                design,
            ),
            None => self.append(
                MF_STRING,
                id as usize,
                &with_native_shortcut(text, shortcut),
            ),
        }
    }

    /// Sets `id`'s icon — call after [`PopupMenu::add_item`] (or
    /// equivalent) has already given it that id. `bitmap` must outlive this
    /// menu: Windows does not free a custom `hbmpItem` when the item or
    /// menu holding it is destroyed, unlike the icons `hbmpChecked`/
    /// `hbmpUnchecked` conventionally point at, so the caller keeps owning
    /// it — typically for exactly as long as the popup stays open. On a
    /// themed menu this ends up on the item's own `ItemData` instead of
    /// `hbmpItem` — see the module doc.
    pub fn set_item_icon(&self, id: u32, bitmap: HBITMAP) -> Result<()> {
        set_item_icon(self.handle, id, bitmap)
    }

    /// Sets the icon of the item at `position` (0-based, in the order it
    /// was added) rather than by command id — the only way to address a
    /// submenu (`MF_POPUP`) item: the value doubling as an id in
    /// [`PopupMenu::add_submenu`]'s `AppendMenuW` call is that submenu's own
    /// handle, not a command id, so there is no id to address it by. Call
    /// with `self.item_count() - 1` right after adding the item this icon
    /// belongs to.
    pub fn set_item_icon_by_position(&self, position: u32, bitmap: HBITMAP) -> Result<()> {
        set_item_icon_by_position(self.handle, position, bitmap)
    }

    /// How many items this menu holds — for computing the position an item
    /// was just added at (`item_count() - 1`), to feed
    /// [`PopupMenu::set_item_icon_by_position`].
    pub fn item_count(&self) -> u32 {
        item_count(self.handle)
    }

    /// An item with a check mark, for settings toggled from the tray menu.
    /// On a native menu it is the system's check mark. A themed menu has no
    /// check glyph in [`paint::handle_draw_item`], so it says the state in
    /// the shortcut column instead — a trailing "On" or "Off", as the search
    /// window shows the same setting.
    pub fn add_check_item(&self, id: u32, text: &str, checked: bool) -> Result<()> {
        if self.design.is_some() {
            let state = if checked { "On" } else { "Off" };
            return self.add_item_with_shortcut(id, text, Some(state));
        }
        let flags = if checked {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        self.append(flags, id as usize, text)
    }

    /// A greyed-out item: shown, not selectable. Handy as a status line
    /// ("No device found") at the top of a tray menu.
    pub fn add_disabled_item(&self, text: &str) -> Result<()> {
        match self.design {
            Some(design) => append_owner_draw(
                self.handle,
                NewItem {
                    id: 0,
                    disabled: true,
                    submenu: false,
                    text,
                    shortcut: None,
                    kind: ItemKind::Normal,
                    menu_break: self.take_break(),
                },
                design,
            ),
            None => self.append(MF_STRING | MF_DISABLED | MF_GRAYED, 0, text),
        }
    }

    pub fn add_separator(&self) -> Result<()> {
        self.add_titled_separator("")
    }

    /// An optionally titled separator — on the themed path, an untitled one
    /// draws as a thin rule and a titled one draws its text centred, no
    /// rule (see `ItemKind::Separator`). Native `HMENU` has no
    /// titled-separator rendering of its own, so an untitled one stays a
    /// plain `MF_SEPARATOR` there and a titled one falls back to the
    /// closest native analogue, a disabled row showing the title — the same
    /// placeholder `y-pop` used before this module could draw a themed
    /// separator at all.
    pub fn add_titled_separator(&self, title: &str) -> Result<()> {
        match self.design {
            Some(design) => append_owner_draw(
                self.handle,
                NewItem {
                    id: 0,
                    disabled: false,
                    submenu: false,
                    text: title,
                    shortcut: None,
                    kind: ItemKind::Separator,
                    menu_break: self.take_break(),
                },
                design,
            ),
            None if title.is_empty() => self.append(MF_SEPARATOR, 0, ""),
            None => self.append(MF_STRING | MF_DISABLED | MF_GRAYED, 0, title),
        }
    }

    /// Attaches `submenu` under `text`. The submenu's handle is taken over by
    /// this menu and destroyed with it.
    pub fn add_submenu(&mut self, text: &str, submenu: PopupMenu) -> Result<()> {
        self.add_submenu_with_shortcut(text, submenu, None)
    }

    /// Like [`PopupMenu::add_submenu`], with a shortcut hint — for a
    /// `<group>` (or `browse` folder) opened by its own `<hotkey>`, same as
    /// a leaf item's: see [`PopupMenu::add_item_with_shortcut`].
    pub fn add_submenu_with_shortcut(
        &mut self,
        text: &str,
        submenu: PopupMenu,
        shortcut: Option<&str>,
    ) -> Result<()> {
        let handle = submenu.into_raw();
        self.owned.push(handle);
        match self.design {
            Some(design) => append_owner_draw(
                self.handle,
                NewItem {
                    id: handle.0 as usize,
                    disabled: false,
                    submenu: true,
                    text,
                    shortcut,
                    kind: ItemKind::Normal,
                    menu_break: self.take_break(),
                },
                design,
            ),
            None => self.append(
                MF_POPUP,
                handle.0 as usize,
                &with_native_shortcut(text, shortcut),
            ),
        }
    }

    /// The raw handle — for matching against `WM_INITMENUPOPUP`'s `wParam`,
    /// which is how a caller populates a submenu lazily, the moment it is
    /// about to be shown rather than up front when the whole popup is built
    /// (see `y-pop`'s folder-browsing menu, the motivating case: listing a
    /// folder only once the user actually opens that particular submenu).
    pub fn handle(&self) -> HMENU {
        self.handle
    }

    fn append(&self, flags: MENU_ITEM_FLAGS, id: usize, text: &str) -> Result<()> {
        let flags = if self.take_break() {
            flags | MF_MENUBREAK
        } else {
            flags
        };
        let text = HSTRING::from(text);
        unsafe { AppendMenuW(self.handle, flags, id, PCWSTR(text.as_ptr())) }
    }

    /// Gives up ownership of the handle: the caller becomes responsible for
    /// destroying it (or for attaching it to a menu that will).
    fn into_raw(mut self) -> HMENU {
        let handle = self.handle;
        self.handle = HMENU::default();
        handle
    }

    /// Shows the menu above the given screen coordinates, the way a tray menu
    /// opens, and returns the command id that was chosen, or `None` if the
    /// user dismissed the menu.
    pub fn track(&self, owner: HWND, position: POINT) -> Option<u32> {
        self.track_aligned(owner, position, TPM_BOTTOMALIGN)
    }

    /// [`PopupMenu::track`], but below the given screen coordinates: for a
    /// menu opened at the mouse pointer rather than at the taskbar. Windows
    /// still flips it upwards if it would not fit under the point.
    pub fn track_below(&self, owner: HWND, position: POINT) -> Option<u32> {
        self.track_aligned(owner, position, TPM_TOPALIGN)
    }

    /// The `SetForegroundWindow` / `WM_NULL` dance is required for tray menus:
    /// without it the menu would not close when the user clicks elsewhere
    /// (see Microsoft KB135788).
    fn track_aligned(
        &self,
        owner: HWND,
        position: POINT,
        vertical: TRACK_POPUP_MENU_FLAGS,
    ) -> Option<u32> {
        unsafe {
            let _ = SetForegroundWindow(owner);

            let selection = TrackPopupMenu(
                self.handle,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | vertical,
                position.x,
                position.y,
                None,
                owner,
                None,
            );

            // Let the menu dismiss properly once we return.
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));

            match selection.0 {
                0 => None,
                id => Some(id as u32),
            }
        }
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            // Reclaim every owner-drawn item's boxed `ItemData` before
            // `DestroyMenu` frees the `HMENU`s themselves — see the module
            // doc's closing paragraph for why this walks the live tree
            // instead of tracking Rust-side ownership through
            // `add_submenu`.
            unsafe { free_owner_draw_data(self.handle) };
            let _ = unsafe { DestroyMenu(self.handle) };
        }
    }
}

/// `text`, or `"{text}\t{shortcut}"` if `shortcut` is non-empty — a native
/// (unthemed) menu right-aligns anything after a `\t` in its item text as an
/// accelerator hint on its own, so this is the entire native-path
/// implementation of the shortcut column; see [`PopupMenu::
/// add_item_with_shortcut`].
fn with_native_shortcut(text: &str, shortcut: Option<&str>) -> String {
    match shortcut {
        Some(shortcut) if !shortcut.is_empty() => format!("{text}\t{shortcut}"),
        _ => text.to_owned(),
    }
}

/// Everything [`append_owner_draw`] needs about the item itself, grouped so
/// the function stays under `clippy::too_many_arguments` now that a
/// shortcut hint is one more thing every caller can supply — `menu` and
/// `design` stay their own parameters since every call site already has
/// them lying around separately (a `PopupMenu`'s own handle/design fields,
/// or the raw-`HMENU` free functions' own arguments) rather than a value
/// worth constructing this struct just to carry.
struct NewItem<'a> {
    /// A command id for a leaf item, or the submenu's own `HMENU` (as
    /// `usize`) for one created with `submenu` set — `submenu` only changes
    /// the `AppendMenuW` flags (`MF_POPUP`, and that handle-as-id
    /// convention); it plays no part in how the item paints itself (see
    /// [`ItemKind::Normal`]'s doc comment for why).
    id: usize,
    disabled: bool,
    submenu: bool,
    text: &'a str,
    shortcut: Option<&'a str>,
    kind: ItemKind,
    /// `MF_MENUBREAK` — see [`PopupMenu::add_break`]. Always `false` from
    /// the raw-`HMENU` free functions (`append_item` and friends): those
    /// exist for `y-pop`'s browse-lazy listing, which is filesystem content
    /// with no `<break/>` of its own to carry.
    menu_break: bool,
}

/// Appends one owner-drawn item to a raw `HMENU` — the free-function form
/// [`PopupMenu`]'s own themed methods build on, and the one a caller with no
/// `&mut PopupMenu` in hand can use directly (`y-pop`'s
/// `on_init_menu_popup`, populating a submenu from its raw handle — see
/// `core::menu`'s module doc).
fn append_owner_draw(menu: HMENU, item: NewItem, design: MenuDesign) -> Result<()> {
    let NewItem {
        id,
        disabled,
        submenu,
        text,
        shortcut,
        kind,
        menu_break,
    } = item;
    let separator = matches!(kind, ItemKind::Separator);

    let data = Box::new(ItemData {
        text: text.encode_utf16().collect(),
        kind,
        design,
        bitmap: None,
        submenu,
        shortcut: shortcut
            .filter(|s| !s.is_empty())
            .map(|s| s.encode_utf16().collect()),
    });
    // Windows owns this pointer from here on, via `dwItemData` — reclaimed
    // by `free_owner_draw_data`, never dropped directly.
    let data = Box::into_raw(data);

    let mut flags = MF_OWNERDRAW;
    if submenu {
        flags |= MF_POPUP;
    }
    if separator {
        flags |= MF_SEPARATOR;
    }
    if disabled {
        flags |= MF_DISABLED | MF_GRAYED;
    }
    if menu_break {
        flags |= MF_MENUBREAK;
    }

    // SAFETY: with `MF_OWNERDRAW` the "text" is not read: Windows only keeps
    // the value, as `itemData`.
    let result = unsafe { AppendMenuW(menu, flags, id, PCWSTR(data as *const u16)) };
    if result.is_err() {
        // Never appended — Windows will never hand this pointer back, so
        // nothing else will ever reclaim it.
        drop(unsafe { Box::from_raw(data) });
    }
    result
}

/// Appends a themed *or* plain leaf item to a raw `HMENU`, depending on
/// `colors` — for `y-pop`'s `on_init_menu_popup`, populating a `browse`
/// submenu discovered at menu-open time (see `core::menu`'s module doc).
pub fn append_item(menu: HMENU, id: u32, text: &str, design: Option<MenuDesign>) -> Result<()> {
    match design {
        Some(design) => append_owner_draw(
            menu,
            NewItem {
                id: id as usize,
                disabled: false,
                submenu: false,
                text,
                shortcut: None,
                kind: ItemKind::Normal,
                menu_break: false,
            },
            design,
        ),
        None => {
            let text = HSTRING::from(text);
            unsafe { AppendMenuW(menu, MF_STRING, id as usize, PCWSTR(text.as_ptr())) }
        }
    }
}

/// The disabled-placeholder counterpart to [`append_item`] — an empty
/// browsed folder's `"(empty)"` row.
pub fn append_disabled_item(menu: HMENU, text: &str, design: Option<MenuDesign>) -> Result<()> {
    match design {
        Some(design) => append_owner_draw(
            menu,
            NewItem {
                id: 0,
                disabled: true,
                submenu: false,
                text,
                shortcut: None,
                kind: ItemKind::Normal,
                menu_break: false,
            },
            design,
        ),
        None => {
            let text = HSTRING::from(text);
            unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING | MF_DISABLED | MF_GRAYED,
                    0,
                    PCWSTR(text.as_ptr()),
                )
            }
        }
    }
}

/// A plain separator on a raw `HMENU` — the [`append_item`] counterpart for
/// setting a browsed submenu's extra "open folder" entry apart from the
/// folder's own listing (`y-pop`'s `open-folder="all"`).
pub fn append_separator(menu: HMENU, design: Option<MenuDesign>) -> Result<()> {
    match design {
        Some(design) => append_owner_draw(
            menu,
            NewItem {
                id: 0,
                disabled: false,
                submenu: false,
                text: "",
                shortcut: None,
                kind: ItemKind::Separator,
                menu_break: false,
            },
            design,
        ),
        None => unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) },
    }
}

/// A themed or plain submenu, attached to a raw `HMENU` — the
/// [`append_item`] counterpart for a discovered subfolder.
pub fn append_submenu(menu: HMENU, text: &str, design: Option<MenuDesign>) -> Result<HMENU> {
    let submenu = unsafe { CreatePopupMenu()? };
    match design {
        Some(design) => {
            // A submenu populated lazily (a `browse` folder's own contents,
            // via `WM_INITMENUPOPUP`) never goes through `PopupMenu::themed`
            // — this is the only place it's created, so the background
            // paint has to happen here too, not just there.
            set_menu_background(submenu, design.base.back);
            append_owner_draw(
                menu,
                NewItem {
                    id: submenu.0 as usize,
                    disabled: false,
                    submenu: true,
                    text,
                    shortcut: None,
                    kind: ItemKind::Normal,
                    menu_break: false,
                },
                design,
            )?
        }
        None => {
            let text = HSTRING::from(text);
            unsafe { AppendMenuW(menu, MF_POPUP, submenu.0 as usize, PCWSTR(text.as_ptr()))? };
        }
    }
    Ok(submenu)
}

/// Paints `menu`'s *whole* client background with `color`, via `SetMenuInfo`
/// (`MIIM_BACKGROUND`) — PortAL's own `OnInitMenuPopup` does the same
/// (confirmed by reading it), and it turns out not to have been optional:
/// [`MenuDesign::margin`] leaves a gap around every row that no single
/// row's own `WM_DRAWITEM` fill ever paints, so without this the gap shows
/// through to the OS's raw default menu background instead of the theme.
/// Every themed `HMENU` this module creates calls this itself
/// ([`PopupMenu::themed`], and [`append_submenu`]'s themed branch — the
/// only two places a themed `HMENU` is ever `CreatePopupMenu`'d) — no
/// caller needs to remember to. The brush this allocates is *not* freed by
/// Windows when the menu is (documented `SetMenuInfo` behaviour, and
/// confirmed by PortAL never freeing its own either) — reclaimed instead by
/// [`free_owner_draw_data`], the same recursive live-tree walk that already
/// reclaims every item's [`ItemData`] right before `DestroyMenu`.
fn set_menu_background(menu: HMENU, color: Color) {
    let brush = unsafe { CreateSolidBrush(color.colorref()) };
    let mut info: MENUINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUINFO>() as u32;
    info.fMask = MIM_BACKGROUND;
    info.hbrBack = brush;
    let _ = unsafe { SetMenuInfo(menu, &info) };
}

/// Reclaims every owner-drawn item's boxed [`ItemData`], recursing through
/// submenus — `DestroyMenu` frees the `HMENU`s themselves but knows nothing
/// about the heap data `dwItemData` points at, entirely this process's own
/// responsibility (see the module doc). Walking the live tree right before
/// destroying it is what stays correct regardless of how deep or how it got
/// built (`PopupMenu::add_submenu`, or a raw `HMENU` from
/// [`append_submenu`] populated later by `WM_INITMENUPOPUP`). Also reclaims
/// `menu`'s own background brush, if [`set_menu_background`] gave it one —
/// same reasoning, same "not freed by Windows" doc'd behaviour, and the same
/// live-tree-at-drop-time walk is what reaches a lazily-populated `browse`
/// submenu's brush along with everything else it needs to reclaim.
unsafe fn free_owner_draw_data(menu: HMENU) {
    let mut background: MENUINFO = unsafe { std::mem::zeroed() };
    background.cbSize = size_of::<MENUINFO>() as u32;
    background.fMask = MIM_BACKGROUND;
    if unsafe { GetMenuInfo(menu, &mut background) }.is_ok() && !background.hbrBack.is_invalid() {
        let _ = unsafe { DeleteObject(background.hbrBack.into()) };
    }

    let count = item_count(menu);
    for position in 0..count {
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_DATA | MIIM_SUBMENU;
        if unsafe { GetMenuItemInfoW(menu, position, true, &mut info) }.is_err() {
            continue;
        }
        if info.dwItemData != 0 {
            // SAFETY: the `ItemData` `append_owner_draw` leaked, freed once, here, with its menu.
            drop(unsafe { Box::from_raw(info.dwItemData as *mut ItemData) });
        }
        if !info.hSubMenu.is_invalid() {
            unsafe { free_owner_draw_data(info.hSubMenu) };
        }
    }
}

/// Sets `id`'s icon directly on a raw handle — the free-function form of
/// [`PopupMenu::set_item_icon`], for the moment a submenu is populated
/// lazily (see [`PopupMenu::handle`]'s doc comment) and only the raw handle
/// `WM_INITMENUPOPUP` names is available, no `&PopupMenu` to call the
/// method through.
pub fn set_item_icon(menu: HMENU, id: u32, bitmap: HBITMAP) -> Result<()> {
    set_menu_item_bitmap(menu, id, false, bitmap)
}

/// The free-function form of [`PopupMenu::set_item_icon_by_position`], for
/// the same reason [`set_item_icon`] exists: a submenu populated lazily has
/// only a raw `HMENU` to work with, no `&PopupMenu`.
pub fn set_item_icon_by_position(menu: HMENU, position: u32, bitmap: HBITMAP) -> Result<()> {
    set_menu_item_bitmap(menu, position, true, bitmap)
}

fn set_menu_item_bitmap(menu: HMENU, item: u32, by_position: bool, bitmap: HBITMAP) -> Result<()> {
    // Whether this item is owner-drawn decides where the bitmap goes —
    // `MIIM_BITMAP`'s `hbmpItem` is never painted automatically once
    // `MFT_OWNERDRAW` is set (see the module doc), so a themed item keeps
    // its icon on its own `ItemData` instead, read back by
    // [`paint::handle_draw_item`]. One extra `GetMenuItemInfoW` round trip
    // to find out which — negligible next to the icon extraction this
    // always follows, and it keeps every existing caller (native or
    // themed) using the exact same `set_item_icon`/`set_item_icon_by_position`
    // call.
    let mut probe: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    probe.cbSize = size_of::<MENUITEMINFOW>() as u32;
    probe.fMask = MIIM_FTYPE | MIIM_DATA;
    unsafe { GetMenuItemInfoW(menu, item, by_position, &mut probe) }?;

    if probe.fType.contains(MFT_OWNERDRAW) && probe.dwItemData != 0 {
        // SAFETY: owner-drawn items carry the `ItemData` `append_owner_draw` leaked; nothing else
        // borrows it outside a draw or measure message.
        let data = unsafe { &mut *(probe.dwItemData as *mut ItemData) };
        data.bitmap = Some(bitmap);
        return Ok(());
    }

    // No `Default` impl on `MENUITEMINFOW` to build from — zeroing it
    // directly is equivalent and just as valid for a plain-old-data C
    // struct with no field that isn't a plain pointer or integer.
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_BITMAP;
    info.hbmpItem = bitmap;
    unsafe { SetMenuItemInfoW(menu, item, by_position, &info) }
}

/// The free-function form of [`PopupMenu::item_count`], for a submenu
/// populated lazily via its raw `HMENU`.
pub fn item_count(menu: HMENU) -> u32 {
    unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32
}

/// The on-screen rectangle of the item at `position` in `menu` — `None` if
/// the menu isn't being shown (or `position` is out of range). What a
/// tooltip needs to sit next to the row `WM_MENUSELECT` just named.
pub fn item_rect(menu: HMENU, position: u32) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetMenuItemRect(None, menu, position, &mut rect) }
        .ok()
        .map(|()| rect)
}

/// The position of the item with command id `id` in `menu`, if it has one —
/// `WM_MENUSELECT` names a leaf item by id, but [`item_rect`] wants a
/// position.
pub fn position_of(menu: HMENU, id: u32) -> Option<u32> {
    (0..item_count(menu)).find(|&position| unsafe { GetMenuItemID(menu, position as i32) } == id)
}

/// What a `WM_MENUSELECT` message says changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuSelect {
    /// The menu loop ended (`0xFFFF` flags, null menu): nothing is highlighted.
    Closed,
    /// A leaf item, by command id, in `menu`.
    Command { menu: HMENU, id: u32 },
    /// A submenu item, by position, in `menu` (the *parent* — the submenu's
    /// own handle is not what the message carries).
    Submenu { menu: HMENU, position: u32 },
    /// Highlight moved onto something with neither (a separator, a disabled
    /// item with no id) — whatever tooltip was up no longer applies.
    Other,
}

/// Decodes `WM_MENUSELECT`'s parameters.
pub fn decode_menu_select(wparam: WPARAM, lparam: LPARAM) -> MenuSelect {
    let item = (wparam.0 & 0xFFFF) as u32;
    let flags = ((wparam.0 >> 16) & 0xFFFF) as u32;
    let menu = HMENU(lparam.0 as *mut _);

    if flags == 0xFFFF && menu.is_invalid() {
        MenuSelect::Closed
    } else if menu.is_invalid() || flags & MF_SEPARATOR.0 != 0 {
        MenuSelect::Other
    } else if flags & MF_POPUP.0 != 0 {
        MenuSelect::Submenu {
            menu,
            position: item,
        }
    } else {
        MenuSelect::Command { menu, id: item }
    }
}

#[cfg(test)]
mod tests;
